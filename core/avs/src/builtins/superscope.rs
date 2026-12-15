// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS's scripted `Super Scope` component (`e_superscope.cpp`), binary config decoder, and
//! per-point geometry/palette helpers.

use crate::audio::{AvsAudioChannel, AvsAudioFrame, AvsAudioSource};
use crate::draw::{AvsDraw, LineStyle};
use crate::eel::{as_eel, has_code, Eel, EelCode, EelVar};
use crate::frame::{AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

const SCOPE_EPSILON: f64 = 0.00001;
const SCOPE_HALF: f64 = 0.5;
const SCOPE_CHANNEL_FULL: i32 = 255;

/// Decoded configuration for a [`SuperScopeRenderer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuperScopeConfig {
    /// Script executed once before the first rendered frame.
    pub init: String,
    /// Script executed on every rendered frame.
    pub per_frame: String,
    /// Script executed after `per_frame` whenever `state.beat` is `true`.
    pub on_beat: String,
    /// Script executed once per point (`0..n`).
    pub per_point: String,
    /// Audio domain feeding `v`.
    pub source: AvsAudioSource,
    /// Audio channel recorded in the preset.
    pub channel: AvsAudioChannel,
    /// Raw stored `drawmode` integer (`0` = dots, nonzero = lines).
    pub draw_mode: i32,
    /// Opaque `0xFFRRGGBB` palette entries (an empty palette makes the scope completely inert).
    pub colours: Vec<u32>,
}

impl Default for SuperScopeConfig {
    fn default() -> Self {
        Self {
            init: String::new(),
            per_frame: String::new(),
            on_beat: String::new(),
            per_point: String::new(),
            source: AvsAudioSource::Waveform,
            channel: AvsAudioChannel::Center,
            draw_mode: 1,
            colours: vec![0xFFFF_FFFF],
        }
    }
}

/// Decodes current (`version == 1`) and legacy (`4 x 256`-byte) `Super Scope` component bodies.
pub struct SuperScopeReader;

impl SuperScopeReader {
    const VERSION_CURRENT: u8 = 1;
    const LEGACY_CODE_SIZE: usize = 256;
    const SECTIONS: usize = 4;
    const INT_SIZE: usize = 4;
    const MAX_COLOURS: i32 = 16;
    const CENTER_WAVEFORM: i32 = 2;
    const WHITE: u32 = 0x00FF_FFFF;

    /// Decodes `body` into a [`SuperScopeConfig`], returning `None` if a code section runs past
    /// the body.
    pub fn read(body: &[u8]) -> Option<SuperScopeConfig> {
        let mut cursor = BodyReader::new(body);
        let current = cursor.peek_byte() == Self::VERSION_CURRENT;
        if !cursor.ok() {
            return None;
        }
        if current {
            cursor.skip(1);
        }
        let mut code = Vec::with_capacity(Self::SECTIONS);
        for _ in 0..Self::SECTIONS {
            if current {
                code.push(cursor.sized_text());
            } else {
                code.push(cursor.fixed_text(Self::LEGACY_CODE_SIZE));
            }
        }
        if !cursor.ok() {
            return None;
        }

        let flags = if cursor.has(Self::INT_SIZE) {
            cursor.int32()
        } else {
            Self::CENTER_WAVEFORM
        };
        let declared = if cursor.has(Self::INT_SIZE) {
            cursor.int32()
        } else {
            1
        };
        let colours = if (0..=Self::MAX_COLOURS).contains(&declared) {
            let count = declared as usize;
            (0..count)
                .map(|idx| {
                    if cursor.has(Self::INT_SIZE) {
                        AvsFrame::from_config(cursor.int32() as u32)
                    } else if idx == 0 {
                        AvsFrame::from_config(Self::WHITE)
                    } else {
                        OPAQUE
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let draw_mode = if cursor.has(Self::INT_SIZE) {
            cursor.int32()
        } else {
            0
        };
        if !cursor.ok() {
            return None;
        }

        let channel = match flags & 0x03 {
            0 => AvsAudioChannel::Left,
            1 => AvsAudioChannel::Right,
            _ => AvsAudioChannel::Center,
        };
        let source = if (flags & 0x04) != 0 {
            AvsAudioSource::Spectrum
        } else {
            AvsAudioSource::Waveform
        };

        Some(SuperScopeConfig {
            init: code[3].clone(),
            per_frame: code[1].clone(),
            on_beat: code[2].clone(),
            per_point: code[0].clone(),
            source,
            channel,
            draw_mode,
            colours,
        })
    }
}

/// Per-point drawing primitive selected by [`scope_mark`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeMark {
    /// Draw nothing on this point.
    None,
    /// Draw a single pixel at `(px, py)`.
    Dot,
    /// Draw a line from the previous point to `(px, py)`.
    Line,
}

/// Per-point draw decision transcribed from `vis_avs` `e_superscope.cpp:188-210`.
#[inline]
pub fn scope_mark(draw_mode: f64, skip: f64, is_first_point: bool) -> ScopeMark {
    if skip.is_nan() || skip >= SCOPE_EPSILON {
        ScopeMark::None
    } else if draw_mode < SCOPE_EPSILON {
        ScopeMark::Dot
    } else if is_first_point {
        ScopeMark::None
    } else {
        ScopeMark::Line
    }
}

/// Maps normalized scope space (`-1.0..=1.0`) to pixel coordinates (`0..=span`), truncating toward
/// zero like C's `(int)((v + 1.0) * span * 0.5)` (`-1` on `NaN`).
#[inline]
pub fn scope_to_pixel(value: f64, span: usize) -> i32 {
    if value.is_nan() {
        return -1;
    }
    ((value + 1.0) * (span as f64) * SCOPE_HALF) as i32
}

/// Maps a `0.0..=1.0` floating-point color channel to `0..=255`, truncating (`0.5 -> 127`) and
/// sending `NaN` to `0` (`vis_avs` `makeint`).
#[inline]
pub fn scope_channel(value: f64) -> u32 {
    if value <= 0.0 {
        0
    } else if value >= 1.0 {
        SCOPE_CHANNEL_FULL as u32
    } else if value.is_nan() {
        0
    } else {
        (value * f64::from(SCOPE_CHANNEL_FULL)) as u32
    }
}

/// 64-step interpolating palette walk transcribed from `vis_avs` `e_superscope.cpp:139-154`.
///
/// Weights `(63 - mix)` and `mix` over `64` intentionally sum to `63/64`, so a single full-white
/// entry renders at `251` (`0xFFFB_FBFB`).
#[derive(Debug, Clone)]
pub struct ScopeColourWalk {
    colours: Vec<u32>,
    position: usize,
}

impl ScopeColourWalk {
    const STEPS: usize = 64;

    /// Creates a palette walker over `colours`.
    pub fn new(colours: Vec<u32>) -> Self {
        Self {
            colours,
            position: 0,
        }
    }

    /// Advances by one frame and returns the interpolated `0xFFRRGGBB` color.
    ///
    /// # Panics
    /// Panics if `colours` is empty.
    pub fn next_colour(&mut self) -> u32 {
        assert!(
            !self.colours.is_empty(),
            "ScopeColourWalk requires a non-empty palette"
        );
        self.position += 1;
        if self.position >= self.colours.len() * Self::STEPS {
            self.position = 0;
        }
        let at = self.position / Self::STEPS;
        let mix = (self.position % Self::STEPS) as u32;
        let from = self.colours[at];
        let to = if at + 1 < self.colours.len() {
            self.colours[at + 1]
        } else {
            self.colours[0]
        };
        let steps = Self::STEPS as u32;
        let channel = |shift: u32| {
            let a = (from >> shift) & 0xFF;
            let b = (to >> shift) & 0xFF;
            (a * (steps - 1 - mix) + b * mix) / steps
        };
        OPAQUE | (channel(16) << 16) | (channel(8) << 8) | channel(0)
    }
}

struct ScopeVars {
    n: EelVar,
    i: EelVar,
    v: EelVar,
    x: EelVar,
    y: EelVar,
    red: EelVar,
    green: EelVar,
    blue: EelVar,
    beat: EelVar,
    width: EelVar,
    height: EelVar,
    skip: EelVar,
    draw_mode: EelVar,
    line_size: EelVar,
}

/// Runs one scripted `Super Scope` instance (`e_superscope.cpp`).
pub struct SuperScopeRenderer {
    config: SuperScopeConfig,
    eel: Eel,
    vars: ScopeVars,
    init: Option<EelCode>,
    per_frame: Option<EelCode>,
    on_beat: Option<EelCode>,
    per_point: Option<EelCode>,
    errors: Vec<String>,
    cycle: ScopeColourWalk,
    started: bool,
}

impl SuperScopeRenderer {
    const DEFAULT_POINTS: f64 = 100.0;
    const MAX_POINTS: i32 = 128 * 1024;
    const MAX_LINE_SIZE: i32 = 16;
    const FULL: f64 = 255.0;

    /// Compiles `config` into `eel` and prepares all `Super Scope` built-in variables.
    pub fn new(config: SuperScopeConfig, mut eel: Eel) -> Self {
        let n = eel.variable("n");
        eel.set(n, Self::DEFAULT_POINTS);
        let vars = ScopeVars {
            n,
            i: eel.variable("i"),
            v: eel.variable("v"),
            x: eel.variable("x"),
            y: eel.variable("y"),
            red: eel.variable("red"),
            green: eel.variable("green"),
            blue: eel.variable("blue"),
            beat: eel.variable("b"),
            width: eel.variable("w"),
            height: eel.variable("h"),
            skip: eel.variable("skip"),
            draw_mode: eel.variable("drawmode"),
            line_size: eel.variable("linesize"),
        };

        let init = compile_section(&mut eel, &config.init);
        let per_frame = compile_section(&mut eel, &config.per_frame);
        let on_beat = compile_section(&mut eel, &config.on_beat);
        let per_point = compile_section(&mut eel, &config.per_point);

        let mut errors = Vec::new();
        if has_code(&config.init) && init.is_none() {
            errors.push("init".to_string());
        }
        if has_code(&config.per_frame) && per_frame.is_none() {
            errors.push("per frame".to_string());
        }
        if has_code(&config.on_beat) && on_beat.is_none() {
            errors.push("on beat".to_string());
        }
        if has_code(&config.per_point) && per_point.is_none() {
            errors.push("per point".to_string());
        }

        let cycle = ScopeColourWalk::new(config.colours.clone());
        Self {
            config,
            eel,
            vars,
            init,
            per_frame,
            on_beat,
            per_point,
            errors,
            cycle,
            started: false,
        }
    }

    /// Reads the current value of variable `name` inside this scope's [`Eel`] context.
    pub fn debug_variable(&mut self, name: &str) -> f64 {
        let var = self.eel.variable(name);
        self.eel.get(var)
    }

    fn point_colour(&self) -> u32 {
        let r = scope_channel(self.eel.get(self.vars.red));
        let g = scope_channel(self.eel.get(self.vars.green));
        let b = scope_channel(self.eel.get(self.vars.blue));
        OPAQUE | (r << 16) | (g << 8) | b
    }

    fn draw_points(
        &mut self,
        frame: &mut AvsFrame,
        audio: &AvsAudioFrame,
        points: usize,
        per_point: EelCode,
        state: &AvsRenderState,
    ) {
        let mut is_first_point = true;
        let mut last_x = 0;
        let mut last_y = 0;
        let w = frame.width();
        let h = frame.height();
        let blend = state.render_blend();
        let adjust = state.render_adjust();

        for point in 0..points {
            let sample = audio.scope_value_at(self.config.source, point, points);
            let i_val = if points == 1 {
                0.0
            } else {
                (point as f64) / ((points - 1) as f64)
            };
            self.eel.set(self.vars.v, sample);
            self.eel.set(self.vars.i, i_val);
            self.eel.set(self.vars.skip, 0.0);
            self.eel.run(per_point);

            let px = scope_to_pixel(self.eel.get(self.vars.x), w);
            let py = scope_to_pixel(self.eel.get(self.vars.y), h);
            let dm = self.eel.get(self.vars.draw_mode);
            let sk = self.eel.get(self.vars.skip);
            match scope_mark(dm, sk, is_first_point) {
                ScopeMark::Dot => {
                    AvsDraw::dot(frame, px, py, self.point_colour(), blend, adjust);
                }
                ScopeMark::Line => {
                    let ls = ((self.eel.get(self.vars.line_size) + 0.5) as i32)
                        .clamp(1, Self::MAX_LINE_SIZE);
                    AvsDraw::line(
                        frame,
                        (last_x, last_y),
                        (px, py),
                        LineStyle {
                            colour: self.point_colour(),
                            thickness: ls,
                            mode: blend,
                            adjust,
                        },
                    );
                }
                ScopeMark::None => {}
            }
            is_first_point = false;
            last_x = px;
            last_y = py;
        }
    }
}

impl AvsComponentRenderer for SuperScopeRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if self.config.colours.is_empty() {
            return;
        }
        self.eel.set(self.vars.width, frame.width() as f64);
        self.eel.set(self.vars.height, frame.height() as f64);
        self.eel
            .set(self.vars.beat, if state.beat { 1.0 } else { 0.0 });
        self.eel.set(self.vars.skip, 0.0);
        self.eel
            .set(self.vars.draw_mode, f64::from(self.config.draw_mode as u32));
        self.eel
            .set(self.vars.line_size, f64::from(state.line_size()));

        let colour = self.cycle.next_colour();
        self.eel
            .set(self.vars.red, f64::from((colour >> 16) & 0xFF) / Self::FULL);
        self.eel.set(
            self.vars.green,
            f64::from((colour >> 8) & 0xFF) / Self::FULL,
        );
        self.eel
            .set(self.vars.blue, f64::from(colour & 0xFF) / Self::FULL);

        if !self.started {
            self.started = true;
            if let Some(code) = self.init {
                self.eel.run(code);
            }
        }
        if let Some(code) = self.per_frame {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat {
                self.eel.run(code);
            }
        }

        let Some(per_point) = self.per_point else {
            return;
        };
        let points_i32 = (self.eel.get(self.vars.n) as i32).min(Self::MAX_POINTS);
        if points_i32 <= 0 {
            return;
        }
        self.draw_points(frame, audio, points_i32 as usize, per_point, state);
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

fn compile_section(eel: &mut Eel, source: &str) -> Option<EelCode> {
    let clean = as_eel(source);
    if clean.trim().is_empty() {
        None
    } else {
        eel.compile(&clean)
    }
}
