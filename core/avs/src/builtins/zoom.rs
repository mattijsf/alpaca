// SPDX-License-Identifier: GPL-3.0-or-later

//! Fixed-point and scripted zoom/shift/bump warps: `Roto Blitter`, `Dynamic Shift`,
//! `Dynamic Distance Modifier`, and `Bump`.
//!
//! Transcribed from `vis_avs` (`e_rotoblitter.cpp`, `e_dynshift.cpp`, `e_ddm.cpp`, `e_bump.cpp`;
//! BSD 3-clause; see `NOTICE.md`).

use std::f64::consts::PI;

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::eel::{self, Eel, EelCode, EelScope, EelVar};
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::{BodyReader, CodeSectionReader};
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

/// `Trans / Roto Blitter` — zoom + rotation with optional on-beat zoom snap and direction reversal.
pub struct RotoBlitterRenderer {
    zoom_config: i32,
    beat_zoom_config: i32,
    rotate_degrees: i32,
    blend: AvsBlendMode,
    on_beat_reverse: bool,
    reversal_speed: i32,
    on_beat: bool,
    bilinear: bool,
    current_zoom: i32,
    direction: i32,
    current_rotation: f64,
    scratch: Option<AvsFrame>,
}

impl RotoBlitterRenderer {
    const ZOOM_IDENTITY: i32 = 31;
    const ROTATE_STILL: i32 = 32;
    const ZOOM_SCALE: f64 = 31.0;
    const DECAY: i32 = 3;
    const FIXED_BITS: u32 = 16;
    const FIXED_ONE: f64 = 65_536.0;
    const HALF_PIXEL: i32 = 32_768;
    const CENTER_BIAS: i32 = 1 << 11;

    /// Parses a `Roto Blitter` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let zoom = reader.int32_or(Self::ZOOM_IDENTITY);
        let rotate = reader.int32_or(Self::ROTATE_STILL);
        let blend = if reader.int32_or(0) != 0 {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let on_beat_reverse = reader.int32_or(0) != 0;
        let reversal_speed = reader.int32_or(0).clamp(0, 8);
        let beat_zoom = reader.int32_or(Self::ZOOM_IDENTITY);
        let on_beat = reader.int32_or(0) != 0;
        let bilinear = reader.int32_or(1) != 0;
        Self {
            zoom_config: zoom - Self::ZOOM_IDENTITY,
            beat_zoom_config: beat_zoom - Self::ZOOM_IDENTITY,
            rotate_degrees: rotate - Self::ROTATE_STILL,
            blend,
            on_beat_reverse,
            reversal_speed,
            on_beat,
            bilinear,
            current_zoom: zoom - Self::ZOOM_IDENTITY,
            direction: 1,
            current_rotation: 1.0,
            scratch: None,
        }
    }

    fn advance_rotation(&mut self, beat: bool) {
        if beat && self.on_beat_reverse {
            self.direction = -self.direction;
        }
        if !self.on_beat_reverse {
            self.direction = 1;
        }
        let dir = f64::from(self.direction);
        self.current_rotation +=
            1.0 / f64::from(1 + self.reversal_speed * 4) * (dir - self.current_rotation);
        if self.direction > 0 && self.current_rotation > dir {
            self.current_rotation = dir;
        }
        if self.direction < 0 && self.current_rotation < dir {
            self.current_rotation = dir;
        }
    }

    fn advance_zoom(&mut self, beat: bool) -> i32 {
        if beat && self.on_beat {
            self.current_zoom = self.beat_zoom_config;
        }
        if self.zoom_config < self.beat_zoom_config {
            let z = self.current_zoom.max(self.zoom_config);
            if self.current_zoom > self.zoom_config {
                self.current_zoom -= Self::DECAY;
            }
            z
        } else {
            let z = self.current_zoom.min(self.zoom_config);
            if self.current_zoom < self.zoom_config {
                self.current_zoom += Self::DECAY;
            }
            z
        }
    }
}

impl AvsComponentRenderer for RotoBlitterRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        self.advance_rotation(state.beat);
        let factor = 1.0 + f64::from(self.advance_zoom(state.beat)) / Self::ZOOM_SCALE;
        let theta = f64::from(self.rotate_degrees) * self.current_rotation * PI / 180.0;
        let cosine = theta.cos() * factor;
        let sine = theta.sin() * factor;

        let w = frame.width();
        let h = frame.height();
        if w < 2 || h < 2 {
            return;
        }
        let wi = w as i32;
        let hi = h as i32;
        let ds_dx = (cosine * Self::FIXED_ONE) as i32;
        let dt_dy = ds_dx;
        let ds_dy = -(sine * Self::FIXED_ONE) as i32;
        let dt_dx = (sine * Self::FIXED_ONE) as i32;

        let ds = (wi - 1) << Self::FIXED_BITS;
        let dt = (hi - 1) << Self::FIXED_BITS;
        if ds_dx <= -ds || ds_dx >= ds || dt_dx <= -dt || dt_dx >= dt {
            return;
        }

        let mut s_start = -(((wi - 1) / 2) * ds_dx + ((hi - 1) / 2) * ds_dy)
            + (wi - 1) * (Self::HALF_PIXEL + Self::CENTER_BIAS);
        let mut t_start = -(((wi - 1) / 2) * dt_dx + ((hi - 1) / 2) * dt_dy)
            + (hi - 1) * (Self::HALF_PIXEL + Self::CENTER_BIAS);

        if self.scratch.as_ref().is_none_or(|b| !b.same_size_as(frame)) {
            self.scratch = Some(AvsFrame::new(w, h));
        }
        let source = self.scratch.as_mut().expect("scratch initialized");
        source.copy_from(frame);
        let fifty_fifty = self.blend == AvsBlendMode::FiftyFifty;

        for y in 0..h {
            let mut s = s_start;
            let mut t = t_start;
            s_start = s_start.wrapping_add(ds_dy);
            t_start = t_start.wrapping_add(dt_dy);
            let dest_row = y * w;
            for x in 0..w {
                let sw = s.rem_euclid(ds);
                let tw = t.rem_euclid(dt);
                let pixel = if self.bilinear {
                    source.sample_bilinear_fixed(sw, tw, true)
                } else {
                    let sx = (sw >> Self::FIXED_BITS) as usize;
                    let sy = (tw >> Self::FIXED_BITS) as usize;
                    source.pixels()[sy * w + sx]
                };
                frame.pixels_mut()[dest_row + x] = if fifty_fifty {
                    AvsBlend::pixel(
                        AvsBlendMode::FiftyFifty,
                        pixel,
                        source.pixels()[dest_row + x],
                        255,
                    )
                } else {
                    pixel
                };
                s = s.wrapping_add(ds_dx);
                t = t.wrapping_add(dt_dx);
            }
        }
    }
}

/// `Trans / Dynamic Shift` — scripted whole-frame `(x, y)` translation.
pub struct DynamicShiftRenderer {
    blend: bool,
    bilinear: bool,
    eel: Eel,
    v_x: EelVar,
    v_y: EelVar,
    v_w: EelVar,
    v_h: EelVar,
    v_b: EelVar,
    v_alpha: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    errors: Vec<String>,
    scratch: Option<AvsFrame>,
    initialized: bool,
}

impl DynamicShiftRenderer {
    const FIXED_ONE: f64 = 65_536.0;

    /// Parses a `Dynamic Shift` binary body.
    pub fn read(body: &[u8], scope: &EelScope) -> Option<Self> {
        if body.is_empty() {
            return None;
        }
        let current = body[0] == 1;
        let mut reader = CodeSectionReader::new(body, usize::from(current), current);
        let init = reader.next_section();
        let per_frame = reader.next_section();
        let on_beat = reader.next_section();
        if !reader.ok() {
            return None;
        }
        let mut rest = reader.rest();
        let blend = rest.int32_or(0) != 0;
        let bilinear = rest.int32_or(1) != 0;
        Some(Self::new(
            &init,
            &per_frame,
            &on_beat,
            blend,
            bilinear,
            Eel::in_scope(scope),
        ))
    }

    /// Creates a `DynamicShiftRenderer` directly.
    pub fn new(
        init: &str,
        per_frame: &str,
        on_beat: &str,
        blend: bool,
        bilinear: bool,
        mut eel: Eel,
    ) -> Self {
        let v_x = eel.variable("x");
        let v_y = eel.variable("y");
        let v_w = eel.variable("w");
        let v_h = eel.variable("h");
        let v_b = eel.variable("b");
        let v_alpha = eel.variable("alpha");

        let mut errors = Vec::new();
        let mut compile = |name: &str, src: &str| {
            let norm = eel::as_eel(src);
            let compiled = if norm.is_empty() {
                None
            } else {
                eel.compile(&norm)
            };
            if eel::has_code(src) && compiled.is_none() {
                errors.push(name.to_string());
            }
            compiled
        };
        let init_code = compile("init", init);
        let per_frame_code = compile("per frame", per_frame);
        let on_beat_code = compile("on beat", on_beat);
        Self {
            blend,
            bilinear,
            eel,
            v_x,
            v_y,
            v_w,
            v_h,
            v_b,
            v_alpha,
            init_code,
            per_frame_code,
            on_beat_code,
            errors,
            scratch: None,
            initialized: false,
        }
    }
}

impl AvsComponentRenderer for DynamicShiftRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width();
        let h = frame.height();
        self.eel.set(self.v_w, w as f64);
        self.eel.set(self.v_h, h as f64);
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if !self.initialized {
            self.initialized = true;
            self.eel.set(self.v_x, 0.0);
            self.eel.set(self.v_y, 0.0);
            self.eel.set(self.v_alpha, 0.5);
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }

        let fx = self.eel.get(self.v_x);
        let fy = self.eel.get(self.v_y);
        let dx = if fx.is_finite() { fx } else { 0.0 };
        let dy = if fy.is_finite() { fy } else { 0.0 };
        let alpha = (self.eel.get(self.v_alpha).clamp(0.0, 1.0) * 255.0) as i32;

        if self.scratch.as_ref().is_none_or(|b| !b.same_size_as(frame)) {
            self.scratch = Some(AvsFrame::new(w, h));
        }
        let source = self.scratch.as_mut().expect("scratch initialized");
        source.copy_from(frame);

        let wi = w as i32;
        let hi = h as i32;
        if self.bilinear {
            let dx16 = (dx * Self::FIXED_ONE) as i32;
            let dy16 = (dy * Self::FIXED_ONE) as i32;
            for y in 0..h {
                let sy16 = ((y as i32) << 16).wrapping_sub(dy16);
                let sy_int = sy16 >> 16;
                let dest_row = y * w;
                for x in 0..w {
                    let sx16 = ((x as i32) << 16).wrapping_sub(dx16);
                    let sx_int = sx16 >> 16;
                    let pixel = if sx_int >= 0 && sx_int < wi && sy_int >= 0 && sy_int < hi {
                        source.sample_bilinear_fixed(sx16, sy16, false)
                    } else {
                        OPAQUE
                    };
                    frame.pixels_mut()[dest_row + x] = if self.blend {
                        AvsBlend::pixel(
                            AvsBlendMode::Adjustable,
                            pixel,
                            source.pixels()[dest_row + x],
                            alpha,
                        )
                    } else {
                        pixel
                    };
                }
            }
        } else {
            let shift_x = dx as i32;
            let shift_y = dy as i32;
            for y in 0..h {
                let sy = y as i32 - shift_y;
                let dest_row = y * w;
                for x in 0..w {
                    let sx = x as i32 - shift_x;
                    let pixel = if sx >= 0 && sx < wi && sy >= 0 && sy < hi {
                        source.pixels()[sy as usize * w + sx as usize]
                    } else {
                        OPAQUE
                    };
                    frame.pixels_mut()[dest_row + x] = if self.blend {
                        AvsBlend::pixel(
                            AvsBlendMode::Adjustable,
                            pixel,
                            source.pixels()[dest_row + x],
                            alpha,
                        )
                    } else {
                        pixel
                    };
                }
            }
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

/// Decoded `Trans / Dynamic Distance Modifier` configuration.
#[derive(Debug, Clone)]
pub struct DdmConfig {
    /// Per-point (`d`) ns-eel section.
    pub per_point: String,
    /// Per-frame ns-eel section.
    pub per_frame: String,
    /// On-beat ns-eel section.
    pub on_beat: String,
    /// Init ns-eel section.
    pub init: String,
    /// Whether to blend 50/50 with the incoming frame.
    pub blend: bool,
    /// Whether to use bilinear pixel sampling.
    pub bilinear: bool,
}

/// `Trans / Dynamic Distance Modifier` — radial lookup table indexed by distance from center.
pub struct DynamicDistanceModifierRenderer {
    blend: bool,
    bilinear: bool,
    eel: Eel,
    v_d: EelVar,
    v_b: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    per_point_code: Option<EelCode>,
    errors: Vec<String>,
    table: Vec<i32>,
    scratch: Option<AvsFrame>,
    initialized: bool,
}

impl DynamicDistanceModifierRenderer {
    const FIXED_BITS: u32 = 16;
    const FIXED_ONE: f64 = 65_536.0;

    /// Parses a `Dynamic Distance Modifier` binary body.
    pub fn read_config(body: &[u8]) -> Option<DdmConfig> {
        if body.is_empty() {
            return None;
        }
        let current = body[0] == 1;
        let mut reader = CodeSectionReader::new(body, usize::from(current), current);
        let per_point = reader.next_section();
        let per_frame = reader.next_section();
        let on_beat = reader.next_section();
        let init = reader.next_section();
        if !reader.ok() {
            return None;
        }
        let mut rest = reader.rest();
        let blend = rest.int32_or(0) != 0;
        let bilinear = rest.int32_or(1) != 0;
        Some(DdmConfig {
            per_point,
            per_frame,
            on_beat,
            init,
            blend,
            bilinear,
        })
    }

    /// Reads and constructs a `DynamicDistanceModifierRenderer`.
    pub fn read(body: &[u8], scope: &EelScope) -> Option<Self> {
        Self::read_config(body).map(|cfg| Self::new(&cfg, Eel::in_scope(scope)))
    }

    /// Creates a `DynamicDistanceModifierRenderer` directly.
    pub fn new(config: &DdmConfig, mut eel: Eel) -> Self {
        let v_d = eel.variable("d");
        let v_b = eel.variable("b");
        let mut errors = Vec::new();
        let mut compile = |name: &str, src: &str| {
            let norm = eel::as_eel(src);
            let compiled = if norm.is_empty() {
                None
            } else {
                eel.compile(&norm)
            };
            if eel::has_code(src) && compiled.is_none() {
                errors.push(name.to_string());
            }
            compiled
        };
        let init_code = compile("init", &config.init);
        let per_frame_code = compile("per frame", &config.per_frame);
        let on_beat_code = compile("on beat", &config.on_beat);
        let per_point_code = compile("per point", &config.per_point);
        Self {
            blend: config.blend,
            bilinear: config.bilinear,
            eel,
            v_d,
            v_b,
            init_code,
            per_frame_code,
            on_beat_code,
            per_point_code,
            errors,
            table: Vec::new(),
            scratch: None,
            initialized: false,
        }
    }

    /// Integer square root matching `vis_avs` `isqrt` (`floor(sqrt(n))`).
    #[inline]
    pub fn isqrt(n: u32) -> u32 {
        (f64::from(n).sqrt()) as u32
    }
}

impl AvsComponentRenderer for DynamicDistanceModifierRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.initialized {
            self.initialized = true;
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }

        let w = frame.width();
        let h = frame.height();
        let half_w = (w / 2) as i32;
        let half_h = (h / 2) as i32;
        let max_d = Self::isqrt((half_w * half_w + half_h * half_h) as u32) as usize + 2;
        if self.table.len() < max_d {
            self.table.resize(max_d, 0);
        }
        let inv_max = 1.0 / ((max_d.saturating_sub(1)).max(1) as f64);
        for dist in 0..max_d {
            let norm_d = (dist as f64) * inv_max;
            self.eel.set(self.v_d, norm_d);
            if let Some(code) = self.per_point_code {
                self.eel.run(code);
            }
            let out_d = self.eel.get(self.v_d);
            let ratio = if dist == 0 || !out_d.is_finite() {
                1.0
            } else {
                out_d / norm_d
            };
            self.table[dist] = (ratio * Self::FIXED_ONE) as i32;
        }

        if self.scratch.as_ref().is_none_or(|b| !b.same_size_as(frame)) {
            self.scratch = Some(AvsFrame::new(w, h));
        }
        let source = self.scratch.as_mut().expect("scratch initialized");
        source.copy_from(frame);
        let wi = w as i32;
        let hi = h as i32;

        for y in 0..h {
            let dy = y as i32 - half_h;
            let dy2 = (dy * dy) as u32;
            let dest_row = y * w;
            for x in 0..w {
                let dx = x as i32 - half_w;
                let dist = Self::isqrt((dx * dx) as u32 + dy2) as usize;
                let scale = self.table[dist.min(max_d - 1)];
                let sx16 = (half_w << Self::FIXED_BITS).wrapping_add(dx.wrapping_mul(scale));
                let sy16 = (half_h << Self::FIXED_BITS).wrapping_add(dy.wrapping_mul(scale));
                let pixel = if self.bilinear {
                    source.sample_bilinear_fixed(sx16, sy16, false)
                } else {
                    let sx = (sx16 >> Self::FIXED_BITS).clamp(0, wi - 1) as usize;
                    let sy = (sy16 >> Self::FIXED_BITS).clamp(0, hi - 1) as usize;
                    source.pixels()[sy * w + sx]
                };
                frame.pixels_mut()[dest_row + x] = if self.blend {
                    AvsBlend::pixel(
                        AvsBlendMode::FiftyFifty,
                        pixel,
                        source.pixels()[dest_row + x],
                        255,
                    )
                } else {
                    pixel
                };
            }
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}

/// Decoded `Trans / Bump` settings.
#[derive(Debug, Clone)]
pub struct BumpSettings {
    /// Whether the effect is enabled.
    pub enabled: bool,
    /// Whether on-beat depth overrides apply.
    pub on_beat: bool,
    /// Number of frames the beat depth lasts.
    pub duration: i32,
    /// Normal bump depth (`0..=100`).
    pub depth: i32,
    /// Beat bump depth (`0..=100`).
    pub beat_depth: i32,
    /// Blend mode (`Replace`, `Additive`, or `FiftyFifty`).
    pub blend: AvsBlendMode,
    /// Whether to draw a white dot at the light source position.
    pub show_dot: bool,
    /// Invert depth map sign.
    pub invert: bool,
    /// Buffer slot (`0` = current frame, `1..=8` = global buffers).
    pub depth_buffer: i32,
    /// Per-frame ns-eel section.
    pub per_frame: String,
    /// On-beat ns-eel section.
    pub on_beat_code: String,
    /// Init ns-eel section.
    pub init: String,
}

/// `Trans / Bump` — 2D emboss light moving over a frame or buffer heightfield.
pub struct BumpRenderer {
    settings: BumpSettings,
    eel: Eel,
    v_x: EelVar,
    v_y: EelVar,
    v_is_beat: EelVar,
    v_is_long_beat: EelVar,
    v_bi: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    errors: Vec<String>,
    initialized: bool,
    beat_frames: i32,
    scratch: Option<AvsFrame>,
}

impl BumpRenderer {
    const MAX_DEPTH: i32 = 100;

    /// Parses a `Bump` binary body.
    pub fn read_settings(body: &[u8]) -> BumpSettings {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let on_beat = reader.int32_or(0) != 0;
        let duration = reader.int32_or(15).clamp(1, 100);
        let depth = reader.int32_or(30).clamp(0, Self::MAX_DEPTH);
        let beat_depth = reader.int32_or(100).clamp(0, Self::MAX_DEPTH);
        let additive = reader.int32_or(0) != 0;
        let fifty_fifty = reader.int32_or(0) != 0;
        let blend = if additive {
            AvsBlendMode::Additive
        } else if fifty_fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let (per_frame, on_beat_code, init) = Self::read_scripts(&mut reader);
        let show_dot = reader.int32_or(0) != 0;
        let invert = reader.int32_or(0) != 0;
        let _old_style = reader.int32_or(0);
        let depth_buffer = reader.int32_or(0).clamp(0, 8);
        BumpSettings {
            enabled,
            on_beat,
            duration,
            depth,
            beat_depth,
            blend,
            show_dot,
            invert,
            depth_buffer,
            per_frame,
            on_beat_code,
            init,
        }
    }

    fn read_scripts(reader: &mut BodyReader<'_>) -> (String, String, String) {
        if reader.remaining().is_empty() {
            return (String::new(), String::new(), String::new());
        }
        let is_sized = reader.remaining().first().copied() == Some(1);
        if is_sized {
            let _ = reader.byte();
            let pf = reader.string();
            let ob = reader.string();
            let init = reader.string();
            (pf, ob, init)
        } else {
            let pf = reader.fixed_text(256);
            let ob = reader.fixed_text(256);
            let init = reader.fixed_text(256);
            (pf, ob, init)
        }
    }

    /// Reads and constructs a `BumpRenderer`.
    pub fn read(body: &[u8], scope: &EelScope) -> Self {
        Self::new(Self::read_settings(body), Eel::in_scope(scope))
    }

    /// Creates a `BumpRenderer` from settings and an EEL context.
    pub fn new(settings: BumpSettings, mut eel: Eel) -> Self {
        let v_x = eel.variable("x");
        let v_y = eel.variable("y");
        let v_is_beat = eel.variable("isBeat");
        let v_is_long_beat = eel.variable("isLBeat");
        let v_bi = eel.variable("bi");

        let mut errors = Vec::new();
        let mut compile = |name: &str, src: &str| {
            let norm = eel::as_eel(src);
            let compiled = if norm.is_empty() {
                None
            } else {
                eel.compile(&norm)
            };
            if eel::has_code(src) && compiled.is_none() {
                errors.push(name.to_string());
            }
            compiled
        };
        let init_code = compile("init", &settings.init);
        let per_frame_code = compile("per frame", &settings.per_frame);
        let on_beat_code = compile("on beat", &settings.on_beat_code);
        Self {
            settings,
            eel,
            v_x,
            v_y,
            v_is_beat,
            v_is_long_beat,
            v_bi,
            init_code,
            per_frame_code,
            on_beat_code,
            errors,
            initialized: false,
            beat_frames: 0,
            scratch: None,
        }
    }

    #[inline]
    fn depth_of(pixel: u32, invert: bool) -> i32 {
        let v = red_of(pixel).max(green_of(pixel)).max(blue_of(pixel));
        if invert {
            255 - v
        } else {
            v
        }
    }
}

impl AvsComponentRenderer for BumpRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled {
            return;
        }
        if !self.initialized {
            self.initialized = true;
            self.eel.set(self.v_x, 0.5);
            self.eel.set(self.v_y, 0.5);
            self.eel.set(self.v_bi, 1.0);
            if let Some(code) = self.init_code {
                self.eel.run(code);
            }
        }
        if state.beat {
            self.beat_frames = self.settings.duration;
        }
        let depth = if self.settings.on_beat && self.beat_frames > 0 {
            let cur = self.settings.depth
                + (self.settings.beat_depth - self.settings.depth) * self.beat_frames
                    / self.settings.duration.max(1);
            self.beat_frames -= 1;
            cur
        } else {
            self.settings.depth
        };

        self.eel
            .set(self.v_is_beat, if state.beat { 1.0 } else { 0.0 });
        self.eel.set(
            self.v_is_long_beat,
            if self.beat_frames > 0 { 1.0 } else { 0.0 },
        );
        if let Some(code) = self.per_frame_code {
            self.eel.run(code);
        }
        if state.beat {
            if let Some(code) = self.on_beat_code {
                self.eel.run(code);
            }
        }

        let w = frame.width();
        let h = frame.height();
        if w < 3 || h < 3 {
            return;
        }
        let lx = (self.eel.get(self.v_x) * (w as f64)) as i32;
        let ly = (self.eel.get(self.v_y) * (h as f64)) as i32;

        if self.scratch.as_ref().is_none_or(|b| !b.same_size_as(frame)) {
            self.scratch = Some(AvsFrame::new(w, h));
        }
        let source = self.scratch.as_mut().expect("scratch initialized");
        source.copy_from(frame);

        let depth_pixels: &[u32] = if self.settings.depth_buffer > 0 {
            state
                .buffers
                .peek((self.settings.depth_buffer - 1) as usize)
                .filter(|b| b.same_size_as(frame))
                .map_or(source.pixels(), AvsFrame::pixels)
        } else {
            source.pixels()
        };

        let inv = self.settings.invert;
        let scale = f64::from(depth) / 100.0;
        let src_px = source.pixels();
        let dst_px = frame.pixels_mut();

        for y in 1..h - 1 {
            let row = y * w;
            for x in 1..w - 1 {
                let d_l = Self::depth_of(depth_pixels[row + x - 1], inv);
                let d_r = Self::depth_of(depth_pixels[row + x + 1], inv);
                let d_u = Self::depth_of(depth_pixels[row - w + x], inv);
                let d_d = Self::depth_of(depth_pixels[row + w + x], inv);
                let nx = (d_l - d_r) as f64 * scale;
                let ny = (d_u - d_d) as f64 * scale;
                let dx = (x as i32 - lx) as f64;
                let dy = (y as i32 - ly) as f64;
                let dist = ((dx - nx).hypot(dy - ny) / ((w.max(h) as f64) * 0.5)).min(1.0);
                let shade = ((1.0 - dist) * 255.0) as i32;
                let base = src_px[row + x];
                let lit = pixel_of(
                    red_of(base) * shade / 255,
                    green_of(base) * shade / 255,
                    blue_of(base) * shade / 255,
                );
                dst_px[row + x] = match self.settings.blend {
                    AvsBlendMode::Replace => lit,
                    mode => AvsBlend::pixel(mode, lit, base, 255),
                };
            }
        }
        if self.settings.show_dot && lx >= 0 && lx < w as i32 && ly >= 0 && ly < h as i32 {
            frame.set(lx as usize, ly as usize, 0xFFFF_FFFF);
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}
