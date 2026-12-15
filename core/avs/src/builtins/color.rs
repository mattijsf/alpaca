// SPDX-License-Identifier: GPL-3.0-or-later

//! Color-transform components: `Color Modifier`, `Grain`, and `Color Map`.
//!
//! Arithmetic transcribed from `vis_avs` `e_colormodifier.cpp`, `e_grain.cpp`, and
//! `e_colormap.cpp` (BSD 3-clause; see `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::eel::{as_eel, has_code, Eel, EelCode, EelVar};
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::{BodyReader, CodeSectionReader};
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Scripted 256-entry per-channel color lookup table (`Color Modifier`, `e_colormodifier.cpp`).
pub struct ColorModifierRenderer {
    eel: Eel,
    red: EelVar,
    green: EelVar,
    blue: EelVar,
    beat: EelVar,
    init_code: Option<EelCode>,
    frame_code: Option<EelCode>,
    beat_code: Option<EelCode>,
    point_code: Option<EelCode>,
    recompute_every_frame: bool,
    errors: Vec<String>,
    red_table: [i32; 256],
    green_table: [i32; 256],
    blue_table: [i32; 256],
    built: bool,
    started: bool,
}

impl ColorModifierRenderer {
    const LEVELS: usize = 256;
    const ROUND: f64 = 0.5;

    /// Compiles `Color Modifier` scripts into `eel`.
    pub fn new(
        init: &str,
        per_frame: &str,
        on_beat: &str,
        per_point: &str,
        recompute_every_frame: bool,
        mut eel: Eel,
    ) -> Self {
        let red = eel.variable("red");
        let green = eel.variable("green");
        let blue = eel.variable("blue");
        let beat = eel.variable("beat");

        let init_code = compile(&mut eel, init);
        let frame_code = compile(&mut eel, per_frame);
        let beat_code = compile(&mut eel, on_beat);
        let point_code = compile(&mut eel, per_point);

        let mut errors = Vec::new();
        if has_code(init) && init_code.is_none() {
            errors.push("init".to_string());
        }
        if has_code(per_frame) && frame_code.is_none() {
            errors.push("per frame".to_string());
        }
        if has_code(on_beat) && beat_code.is_none() {
            errors.push("on beat".to_string());
        }
        if has_code(per_point) && point_code.is_none() {
            errors.push("per point".to_string());
        }

        Self {
            eel,
            red,
            green,
            blue,
            beat,
            init_code,
            frame_code,
            beat_code,
            point_code,
            recompute_every_frame,
            errors,
            red_table: [0; Self::LEVELS],
            green_table: [0; Self::LEVELS],
            blue_table: [0; Self::LEVELS],
            built: false,
            started: false,
        }
    }

    /// Decodes a `Color Modifier` component body (file order: per-point, per-frame, on-beat, init).
    pub fn read(body: &[u8], eel: Eel) -> Option<Self> {
        if body.is_empty() {
            return None;
        }
        let current = body[0] == 1;
        let mut reader = CodeSectionReader::new(body, usize::from(current), current);
        let point = reader.next_section();
        let frame = reader.next_section();
        let beat = reader.next_section();
        let init = reader.next_section();
        if !reader.ok() {
            return None;
        }
        let recompute = reader.rest().int32_or(1) != 0;
        Some(Self::new(&init, &frame, &beat, &point, recompute, eel))
    }

    fn build_tables(&mut self, code: EelCode) {
        for i in 0..Self::LEVELS {
            let value = (i as f64) / ((Self::LEVELS - 1) as f64);
            self.eel.set(self.red, value);
            self.eel.set(self.green, value);
            self.eel.set(self.blue, value);
            self.eel.run(code);
            self.red_table[i] = Self::level(self.eel.get(self.red));
            self.green_table[i] = Self::level(self.eel.get(self.green));
            self.blue_table[i] = Self::level(self.eel.get(self.blue));
        }
    }

    #[inline]
    fn level(value: f64) -> i32 {
        ((value * 255.0 + Self::ROUND) as i32).clamp(0, 255)
    }
}

impl AvsComponentRenderer for ColorModifierRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let Some(point_code) = self.point_code else {
            return;
        };
        self.eel.set(self.beat, if state.beat { 1.0 } else { 0.0 });
        if !self.started {
            self.started = true;
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        if let Some(code) = self.frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.beat_code {
                self.eel.run(code);
            }
        }
        if !self.built || self.recompute_every_frame {
            self.build_tables(point_code);
            self.built = true;
        }
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            *pixel = pixel_of(
                self.red_table[red_of(p) as usize],
                self.green_table[green_of(p) as usize],
                self.blue_table[blue_of(p) as usize],
            );
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

/// Dynamic or static film grain over non-black pixels (`Grain`, `e_grain.cpp`).
#[derive(Debug, Clone)]
pub struct GrainRenderer {
    enabled: bool,
    amount: i32,
    static_grain: bool,
    blend: AvsBlendMode,
    rng: AvsRng,
    table: Vec<u8>,
}

impl GrainRenderer {
    const FULL: i32 = 255;
    const PERCENT: i32 = 100;
    const BYTE_SPAN: i32 = 256;
    const CHANNELS_MASK: u32 = 0x00FF_FFFF;
    const SEED: u64 = 0x6772_616E;
    const DEFAULT_AMOUNT: i32 = 100;

    /// Creates a `Grain` renderer.
    pub fn new(enabled: bool, amount: i32, static_grain: bool, blend: AvsBlendMode) -> Self {
        Self {
            enabled,
            amount,
            static_grain,
            blend,
            rng: AvsRng::new(Self::SEED),
            table: Vec::new(),
        }
    }

    /// Decodes a `Grain` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let additive = reader.int32_or(0) != 0;
        let fifty = reader.int32_or(0) != 0;
        let blend = if additive {
            AvsBlendMode::Additive
        } else if fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let amount = reader.int32_or(Self::DEFAULT_AMOUNT);
        let static_grain = reader.int32_or(0) != 0;
        Self::new(enabled, amount, static_grain, blend)
    }

    fn rebuild(&mut self, pixels: usize) {
        self.table.resize(pixels * 2, 0);
        for i in 0..pixels {
            self.table[i * 2] = self.rng.next_i32(Self::FULL) as u8;
            self.table[i * 2 + 1] = self.rng.next_i32(Self::PERCENT) as u8;
        }
    }
}

impl AvsComponentRenderer for GrainRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        let amount_scaled = self.amount * Self::FULL / Self::PERCENT;
        let count = frame.pixels().len();
        if self.static_grain && self.table.len() != count * 2 {
            self.rebuild(count);
        }
        for (i, pixel) in frame.pixels_mut().iter_mut().enumerate() {
            let p = *pixel;
            if (p & Self::CHANNELS_MASK) == 0 {
                continue;
            }
            let (chosen, scale) = if self.static_grain {
                let s = i32::from(self.table[i * 2]);
                let c = i32::from(self.table[i * 2 + 1]) < amount_scaled;
                (c, s)
            } else {
                let c = self.rng.next_i32(Self::BYTE_SPAN) < amount_scaled;
                let s = if c {
                    self.rng.next_i32(Self::BYTE_SPAN)
                } else {
                    0
                };
                (c, s)
            };
            let candidate = if chosen {
                pixel_of(
                    (red_of(p) * scale) >> 8,
                    (green_of(p) * scale) >> 8,
                    (blue_of(p) * scale) >> 8,
                )
            } else {
                OPAQUE
            };
            *pixel = if self.blend == AvsBlendMode::Replace {
                candidate
            } else {
                AvsBlend::pixel(self.blend, candidate, p, 255)
            };
        }
    }
}

/// Settings for [`ColorMapRenderer`].
#[derive(Debug, Clone)]
pub struct ColorMapSettings {
    /// Channel key mode (`0` Red, `1` Green, `2` Blue, `3` `(R+G+B)/2`, `4` Max, `5` Average).
    pub key: i32,
    /// Blend mode index (`0..=9`).
    pub blend: i32,
    /// Beat-cycle mode (`0` None, `1` Random, `2` Sequential).
    pub cycle: i32,
    /// Adjustable blend weight (`0..=255`).
    pub adjust: i32,
    /// Wait for the current gradient crossfade to finish before starting the next beat cycle.
    pub wait_for_fade: bool,
    /// Fade increment per frame (`>= 1`).
    pub cycle_speed: i32,
}

impl Default for ColorMapSettings {
    fn default() -> Self {
        Self {
            key: 0,
            blend: 0,
            cycle: 0,
            adjust: 0,
            wait_for_fade: false,
            cycle_speed: 11,
        }
    }
}

/// One 256-entry baked gradient inside [`ColorMapRenderer`].
#[derive(Debug, Clone)]
pub struct ColorMapEntry {
    /// Whether beat cycling may pick this gradient.
    pub enabled: bool,
    /// Baked 256-entry `0xFFRRGGBB` lookup table.
    pub colours: Vec<u32>,
}

/// Gradient-recoloring APE (`Color Map`, `e_colormap.cpp`).
#[derive(Debug, Clone)]
pub struct ColorMapRenderer {
    settings: ColorMapSettings,
    maps: Vec<ColorMapEntry>,
    rng: AvsRng,
    current: usize,
    next: usize,
    fade: i32,
    fading: Vec<u32>,
}

impl ColorMapRenderer {
    const STEPS: usize = 256;
    const FULL: i32 = 255;
    const MAPS: usize = 8;
    const BASE_SIZE: usize = 16;
    const HEADER_SIZE: usize = 60;
    const FILENAME_SIZE: usize = 48;
    const MAX_COLOURS: i32 = 256;
    const INT_SIZE: usize = 4;
    const SEED: u64 = 0x636D_6170;

    /// Creates a `Color Map` renderer from `settings` and `maps`.
    pub fn new(settings: ColorMapSettings, maps: Vec<ColorMapEntry>) -> Self {
        let current = maps.iter().position(|m| m.enabled).unwrap_or(0);
        Self {
            settings,
            maps,
            rng: AvsRng::new(Self::SEED),
            current,
            next: current,
            fade: Self::STEPS as i32,
            fading: vec![OPAQUE; Self::STEPS],
        }
    }

    /// Blends `a` weighted `weight / 255` against `b` per channel.
    pub fn mix(a: u32, b: u32, weight: i32) -> u32 {
        let w = weight.clamp(0, Self::FULL);
        let inv = Self::FULL - w;
        pixel_of(
            (red_of(a) * w + red_of(b) * inv) / Self::FULL,
            (green_of(a) * w + green_of(b) * inv) / Self::FULL,
            (blue_of(a) * w + blue_of(b) * inv) / Self::FULL,
        )
    }

    /// Bakes `(position, 0x00RRGGBB)` gradient stops into a 256-entry lookup table.
    pub fn bake(stops: &[(i32, u32)]) -> Vec<u32> {
        let mut sorted: Vec<(i32, u32)> = stops.to_vec();
        sorted.sort_unstable();
        let mut out = vec![OPAQUE; Self::STEPS];
        if sorted.is_empty() {
            return out;
        }
        let mut at: usize = 0;
        let first_pos = sorted[0].0.max(0) as usize;
        let first_col = AvsFrame::from_config(sorted[0].1);
        while at < Self::STEPS && at < first_pos {
            out[at] = first_col;
            at += 1;
        }
        for pair in sorted.windows(2) {
            let (from_at, from) = pair[0];
            let (to_at, to) = pair[1];
            let to_idx = to_at.max(0) as usize;
            let span = to_at - from_at;
            while at < Self::STEPS && at < to_idx {
                let weight = if span > 0 {
                    (Self::STEPS as i32) * ((at as i32) - from_at) / span
                } else {
                    0
                };
                out[at] = Self::mix(
                    AvsFrame::from_config(to),
                    AvsFrame::from_config(from),
                    weight,
                );
                at += 1;
            }
        }
        let last_col = sorted
            .last()
            .map_or(OPAQUE, |&(_, rgb)| AvsFrame::from_config(rgb));
        while at < Self::STEPS {
            out[at] = last_col;
            at += 1;
        }
        out
    }

    fn plain() -> Vec<u32> {
        Self::bake(&[(0, 0x00_0000), (255, 0xFF_FFFF)])
    }

    /// Decodes a `Color Map` APE body.
    pub fn read(body: &[u8]) -> Self {
        if body.len() < Self::BASE_SIZE {
            let fresh = (0..Self::MAPS)
                .map(|i| ColorMapEntry {
                    enabled: i == 0,
                    colours: Self::plain(),
                })
                .collect();
            return Self::new(ColorMapSettings::default(), fresh);
        }
        let mut reader = BodyReader::new(body);
        let key = reader.int32();
        let blend = reader.int32();
        let cycle = reader.int32();
        let adjust = i32::from(reader.byte());
        let _ = reader.byte();
        let wait_for_fade = reader.byte() != 0;
        let cycle_speed = i32::from(reader.byte()).max(1);

        let mut enabled = [false; Self::MAPS];
        enabled[0] = true;
        let mut counts = [-1_i32; Self::MAPS];
        for i in 0..Self::MAPS {
            if !reader.has(Self::HEADER_SIZE) {
                break;
            }
            enabled[i] = reader.int32() != 0;
            counts[i] = reader.int32();
            reader.skip(Self::INT_SIZE + Self::FILENAME_SIZE);
        }
        let mut maps = Vec::with_capacity(Self::MAPS);
        for i in 0..Self::MAPS {
            let count = counts[i];
            let mut stops = Vec::new();
            if (1..=Self::MAX_COLOURS).contains(&count) {
                for _ in 0..count {
                    if reader.has(3 * Self::INT_SIZE) {
                        let pos = reader.int32().clamp(0, Self::FULL);
                        let col = reader.int32() as u32;
                        reader.skip(Self::INT_SIZE);
                        stops.push((pos, col));
                    }
                }
            }
            maps.push(ColorMapEntry {
                enabled: enabled[i],
                colours: if stops.is_empty() {
                    Self::plain()
                } else {
                    Self::bake(&stops)
                },
            });
        }
        Self::new(
            ColorMapSettings {
                key,
                blend,
                cycle,
                adjust,
                wait_for_fade,
                cycle_speed,
            },
            maps,
        )
    }

    fn pick_next(&mut self) {
        if !self.maps.iter().any(|m| m.enabled) {
            return;
        }
        loop {
            self.next = if self.settings.cycle == 1 {
                self.rng.next_usize(self.maps.len())
            } else {
                (self.next + 1) % self.maps.len()
            };
            if self.maps[self.next].enabled {
                break;
            }
        }
    }

    fn key_of(&self, pixel: u32) -> usize {
        let r = red_of(pixel);
        let g = green_of(pixel);
        let b = blue_of(pixel);
        let k = match self.settings.key {
            0 => r,
            1 => g,
            2 => b,
            3 => ((r + g + b) / 2).min(255),
            4 => r.max(g).max(b),
            _ => (r + g + b) / 3,
        };
        k.clamp(0, 255) as usize
    }

    fn blended(&self, mapped: u32, pixel: u32) -> u32 {
        match self.settings.blend {
            1 => AvsBlend::pixel(AvsBlendMode::Additive, mapped, pixel, Self::FULL),
            2 => AvsBlend::pixel(AvsBlendMode::Maximum, mapped, pixel, Self::FULL),
            3 => AvsBlend::pixel(AvsBlendMode::Minimum, mapped, pixel, Self::FULL),
            4 => AvsBlend::pixel(AvsBlendMode::FiftyFifty, mapped, pixel, Self::FULL),
            5 => pixel_of(
                red_of(pixel) - red_of(mapped),
                green_of(pixel) - green_of(mapped),
                blue_of(pixel) - blue_of(mapped),
            ),
            6 => pixel_of(
                red_of(mapped) - red_of(pixel),
                green_of(mapped) - green_of(pixel),
                blue_of(mapped) - blue_of(pixel),
            ),
            7 => AvsBlend::pixel(AvsBlendMode::Multiply, mapped, pixel, Self::FULL),
            8 => AvsBlend::pixel(AvsBlendMode::Xor, mapped, pixel, Self::FULL),
            9 => Self::mix(mapped, pixel, self.settings.adjust),
            _ => mapped,
        }
    }
}

impl AvsComponentRenderer for ColorMapRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if self.maps.is_empty() {
            return;
        }
        let use_fading = if self.settings.cycle == 0 {
            false
        } else {
            self.fade = (self.fade + self.settings.cycle_speed).min(Self::STEPS as i32);
            if state.beat && (!self.settings.wait_for_fade || self.fade == Self::STEPS as i32) {
                self.pick_next();
                self.fade = 0;
            }
            if self.fade == Self::STEPS as i32 {
                self.current = self.next;
            }
            if self.fade == 0 || self.fade == Self::STEPS as i32 || self.current == self.next {
                false
            } else {
                let from = &self.maps[self.current].colours;
                let to = &self.maps[self.next].colours;
                for i in 0..Self::STEPS {
                    self.fading[i] = Self::mix(to[i], from[i], self.fade);
                }
                true
            }
        };

        let table: &[u32] = if use_fading {
            &self.fading
        } else {
            &self.maps[self.current].colours
        };
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            let mapped = table[self.key_of(p)];
            *pixel = self.blended(mapped, p);
        }
    }
}

fn compile(eel: &mut Eel, source: &str) -> Option<EelCode> {
    let clean = as_eel(source);
    if clean.trim().is_empty() {
        None
    } else {
        eel.compile(&clean)
    }
}
