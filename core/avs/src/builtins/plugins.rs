// SPDX-License-Identifier: GPL-3.0-or-later

//! Built-in APE plug-ins and spatial filters: `Multiplier`, `Normalise`, `Add Borders`,
//! `MultiFilter`, `Framerate Limiter`, `Convolution Filter`, and `Interferences`.
//!
//! Arithmetic transcribed from `vis_avs` (BSD 3-clause; see `NOTICE.md`).

use std::f64::consts::PI;

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

/// Scales RGB channels by a power of two or pushes pixels to black/white (`Multiplier`,
/// `e_multiplier.cpp`).
#[derive(Debug, Clone)]
pub struct MultiplierRenderer {
    mode: i32,
}

impl MultiplierRenderer {
    const INFINITE_ROOT: i32 = 0;
    const TIMES_8: i32 = 1;
    const TIMES_2: i32 = 3;
    const HALF: i32 = 4;
    const EIGHTH: i32 = 6;
    const INFINITE_SQUARE: i32 = 7;
    const RGB: u32 = 0x00FF_FFFF;

    /// Creates a `Multiplier` renderer.
    pub fn new(mode: i32) -> Self {
        Self { mode }
    }

    /// Decodes a `Multiplier` APE body.
    pub fn read(body: &[u8]) -> Self {
        Self::new(BodyReader::new(body).int32_or(Self::TIMES_2))
    }
}

impl AvsComponentRenderer for MultiplierRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        let pixels = frame.pixels_mut();
        match self.mode {
            Self::INFINITE_ROOT => {
                for p in pixels {
                    if (*p & Self::RGB) != Self::RGB {
                        *p = OPAQUE;
                    }
                }
            }
            Self::INFINITE_SQUARE => {
                for p in pixels {
                    if (*p & Self::RGB) != 0 {
                        *p = OPAQUE | Self::RGB;
                    }
                }
            }
            m if (Self::TIMES_8..=Self::TIMES_2).contains(&m) => {
                let shift = (Self::TIMES_2 - m + 1) as u32;
                for p in pixels {
                    let v = *p;
                    *p = pixel_of(
                        red_of(v) << shift,
                        green_of(v) << shift,
                        blue_of(v) << shift,
                    );
                }
            }
            m if (Self::HALF..=Self::EIGHTH).contains(&m) => {
                let shift = (m - Self::HALF + 1) as u32;
                for p in pixels {
                    let v = *p;
                    *p = pixel_of(
                        red_of(v) >> shift,
                        green_of(v) >> shift,
                        blue_of(v) >> shift,
                    );
                }
            }
            _ => {}
        }
    }
}

/// Stretches the frame's dynamic range to `0..=255` (`Trans: Normalise`, `e_normalise.cpp`).
#[derive(Debug, Clone)]
pub struct NormaliseRenderer {
    enabled: bool,
    table: [i32; 256],
}

impl NormaliseRenderer {
    /// Creates a `Normalise` renderer.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            table: [0; 256],
        }
    }

    /// Decodes a `Trans: Normalise` APE body.
    pub fn read(body: &[u8]) -> Self {
        Self::new(BodyReader::new(body).int32_or(0) != 0)
    }
}

impl AvsComponentRenderer for NormaliseRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        let mut lowest = 255_i32;
        let mut highest = 0_i32;
        for &p in frame.pixels() {
            let r = red_of(p);
            let g = green_of(p);
            let b = blue_of(p);
            highest = highest.max(r).max(g).max(b);
            lowest = lowest.min(r).min(g).min(b);
        }
        if highest == 255 && lowest == 0 {
            return;
        }
        self.table.fill(0);
        if highest > lowest {
            let stretch = 255.0_f32 / ((highest - lowest) as f32);
            for level in lowest..=highest {
                self.table[level as usize] = (((level - lowest) as f32) * stretch) as i32;
            }
        }
        for p in frame.pixels_mut() {
            let v = *p;
            *p = pixel_of(
                self.table[red_of(v) as usize],
                self.table[green_of(v) as usize],
                self.table[blue_of(v) as usize],
            );
        }
    }
}

/// Draws a solid border around the frame (`Virtual Effect: Addborders`, `e_addborders.cpp`).
#[derive(Debug, Clone)]
pub struct AddBordersRenderer {
    enabled: bool,
    colour: u32,
    percent: usize,
}

impl AddBordersRenderer {
    /// Creates an `Add Borders` renderer.
    pub fn new(enabled: bool, colour: u32, percent: usize) -> Self {
        Self {
            enabled,
            colour: AvsFrame::from_config(colour),
            percent: percent.clamp(1, 50),
        }
    }

    /// Decodes a `Virtual Effect: Addborders` APE body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(0) != 0;
        let colour = reader.int32_or(0) as u32;
        let percent = reader.int32_or(1).clamp(1, 50) as usize;
        Self::new(enabled, colour, percent)
    }
}

impl AvsComponentRenderer for AddBordersRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        let rows = (h * self.percent / 100).clamp(1, h);
        let cols = (w * self.percent / 100).clamp(1, w);
        for y in 0..h {
            let edge_row = y < rows || y >= h - rows;
            for x in 0..w {
                if edge_row || x < cols || x >= w - cols {
                    frame.set(x, y, self.colour);
                }
            }
        }
    }
}

/// Four fixed filters: single/double/triple chrome and white border (`Jheriko : MULTIFILTER`,
/// `e_multifilter.cpp`).
#[derive(Debug, Clone)]
pub struct MultiFilterRenderer {
    enabled: bool,
    effect: usize,
    toggle_on_beat: bool,
    toggled_on: bool,
    lut: [i32; 256],
}

impl MultiFilterRenderer {
    const BORDER: usize = 3;
    const RGB: u32 = 0x00FF_FFFF;
    const WHITE: u32 = 0xFFFF_FFFF;

    /// Creates a `MultiFilter` renderer (`effect` `0..=3`).
    pub fn new(enabled: bool, effect: usize, toggle_on_beat: bool) -> Self {
        let clamped = if effect <= Self::BORDER { effect } else { 0 };
        let folds = clamped + 1;
        let mut lut = [0_i32; 256];
        for (level, slot) in lut.iter_mut().enumerate() {
            let mut val = level as i32;
            for _ in 0..folds {
                val = if val < 128 { val * 2 } else { 510 - val * 2 };
            }
            *slot = val;
        }
        Self {
            enabled,
            effect: clamped,
            toggle_on_beat,
            toggled_on: false,
            lut,
        }
    }

    /// Decodes a `Jheriko : MULTIFILTER` APE body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let raw = reader.int32_or(0);
        let effect = usize::try_from(raw)
            .ok()
            .filter(|&v| v <= Self::BORDER)
            .unwrap_or(0);
        let toggle = reader.int32_or(0) != 0;
        Self::new(enabled, effect, toggle)
    }
}

impl AvsComponentRenderer for MultiFilterRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        if self.toggle_on_beat {
            if state.beat {
                self.toggled_on = !self.toggled_on;
            }
            if !self.toggled_on {
                return;
            }
        }
        if self.effect == Self::BORDER {
            let w = frame.width();
            let pixels = frame.pixels_mut();
            for at in 0..pixels.len() {
                if (pixels[at] & Self::RGB) != 0 {
                    pixels[at] = Self::WHITE;
                    if at >= w {
                        pixels[at - w] = Self::WHITE;
                    }
                    if at % w > 0 {
                        pixels[at - 1] = Self::WHITE;
                    }
                } else {
                    pixels[at] = OPAQUE;
                }
            }
        } else {
            for p in frame.pixels_mut() {
                let v = *p;
                *p = pixel_of(
                    self.lut[red_of(v) as usize],
                    self.lut[green_of(v) as usize],
                    self.lut[blue_of(v) as usize],
                );
            }
        }
    }
}

/// No-op renderer for `VFX FRAMERATE LIMITER` (hosts pace their own frames).
#[derive(Debug, Clone, Copy, Default)]
pub struct FramerateLimiterRenderer;

impl AvsComponentRenderer for FramerateLimiterRenderer {
    fn render(
        &mut self,
        _frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
    }
}

/// Settings for [`ConvolutionRenderer`].
#[derive(Debug, Clone)]
pub struct ConvolutionSettings {
    /// Enabled flag.
    pub enabled: bool,
    /// Wrap channel results modulo 256 instead of clamping.
    pub wrap: bool,
    /// Take absolute value of negative channel sums.
    pub absolute: bool,
    /// Apply a second pass with the kernel rotated 90 degrees and sum both passes.
    pub two_pass: bool,
    /// 49-element row-major 7x7 kernel weights.
    pub kernel: [i32; 49],
    /// Constant added to each channel sum per pass.
    pub bias: i32,
    /// Divisor applied to the final channel sum (`0` treated as `1`).
    pub scale: i32,
}

impl Default for ConvolutionSettings {
    fn default() -> Self {
        let mut kernel = [0; 49];
        kernel[24] = 1;
        Self {
            enabled: true,
            wrap: false,
            absolute: false,
            two_pass: false,
            kernel,
            bias: 0,
            scale: 1,
        }
    }
}

/// 7x7 spatial convolution filter (`Holden03: Convolution Filter`, `e_convolution.cpp`).
#[derive(Debug, Clone)]
pub struct ConvolutionRenderer {
    settings: ConvolutionSettings,
    passes: Vec<Vec<[i32; 3]>>,
    scale: i32,
    incoming: Vec<u32>,
}

impl ConvolutionRenderer {
    const DIM: i32 = 7;
    const REACH: i32 = 3;

    /// Creates a `Convolution` renderer.
    pub fn new(settings: ConvolutionSettings) -> Self {
        let mut passes = vec![Self::taps(&settings.kernel, false)];
        if settings.two_pass {
            passes.push(Self::taps(&settings.kernel, true));
        }
        let scale = if settings.scale == 0 {
            1
        } else {
            settings.scale
        };
        Self {
            settings,
            passes,
            scale,
            incoming: Vec::new(),
        }
    }

    /// Decodes a `Holden03: Convolution Filter` APE body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let defaults = ConvolutionSettings::default();
        let enabled = reader.int32_or(1) == 1;
        let wrap = reader.int32_or(0) == 1;
        let absolute = reader.int32_or(0) == 1;
        let two_pass = reader.int32_or(0) == 1;
        let mut kernel = defaults.kernel;
        for slot in &mut kernel {
            *slot = reader.int32_or(*slot);
        }
        let bias = reader.int32_or(0);
        let scale = reader.int32_or(1);
        Self::new(ConvolutionSettings {
            enabled,
            wrap,
            absolute,
            two_pass,
            kernel,
            bias,
            scale,
        })
    }

    fn taps(kernel: &[i32; 49], turned: bool) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for (idx, &weight) in kernel.iter().enumerate() {
            if weight == 0 {
                continue;
            }
            let col = (idx as i32) % Self::DIM;
            let row = (idx as i32) / Self::DIM;
            if turned {
                out.push([Self::DIM - 1 - row - Self::REACH, col - Self::REACH, weight]);
            } else {
                out.push([col - Self::REACH, row - Self::REACH, weight]);
            }
        }
        out
    }

    #[inline]
    fn level(&self, sum: i32) -> u32 {
        let scaled = sum / self.scale;
        if self.settings.wrap {
            (scaled & 0xFF) as u32
        } else {
            scaled.clamp(0, 255) as u32
        }
    }
}

impl AvsComponentRenderer for ConvolutionRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.settings.enabled {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        let wi = w as i32;
        let hi = h as i32;
        let total = w * h;
        if self.incoming.len() != total {
            self.incoming.resize(total, OPAQUE);
        }
        self.incoming.copy_from_slice(frame.pixels());
        let out = frame.pixels_mut();
        for y in 0..h {
            let yi = y as i32;
            for x in 0..w {
                let xi = x as i32;
                let mut sums = [0_i32; 3];
                for pass in &self.passes {
                    let mut r = self.settings.bias;
                    let mut g = self.settings.bias;
                    let mut b = self.settings.bias;
                    for &[dx, dy, weight] in pass {
                        let sx = (xi + dx).clamp(0, wi - 1) as usize;
                        let sy = (yi + dy).clamp(0, hi - 1) as usize;
                        let p = self.incoming[sy * w + sx];
                        r += red_of(p) * weight;
                        g += green_of(p) * weight;
                        b += blue_of(p) * weight;
                    }
                    if self.settings.absolute {
                        r = r.abs();
                        g = g.abs();
                        b = b.abs();
                    }
                    sums[0] += r;
                    sums[1] += g;
                    sums[2] += b;
                }
                out[y * w + x] = OPAQUE
                    | (self.level(sums[0]) << 16)
                    | (self.level(sums[1]) << 8)
                    | self.level(sums[2]);
            }
        }
    }
}

/// Settings for [`InterferencesRenderer`].
#[derive(Debug, Clone)]
pub struct InterferencesConfig {
    /// Enabled flag.
    pub enabled: bool,
    /// Number of offset copies (`0..=8`).
    pub layers: usize,
    /// Initial angular offset (`0..=255`).
    pub init_rotation: i32,
    /// Base pixel radius.
    pub distance: i32,
    /// Base per-layer alpha (`0..=255`).
    pub alpha: i32,
    /// Base rotation step per frame.
    pub rotation: i32,
    /// Output blend mode (`Replace`, `Additive`, `FiftyFifty`).
    pub blend: AvsBlendMode,
    /// On-beat target pixel radius.
    pub on_beat_distance: i32,
    /// On-beat target alpha.
    pub on_beat_alpha: i32,
    /// On-beat target rotation step.
    pub on_beat_rotation: i32,
    /// Split RGB channels across multiples of 3 layers.
    pub separate_rgb: bool,
    /// Enable on-beat sine interpolation.
    pub on_beat: bool,
    /// Sine fade speed in radians per frame.
    pub on_beat_speed: f32,
}

/// Circular multi-copy RGB interference effect (`Interferences`, `e_interferences.cpp`).
#[derive(Debug, Clone)]
pub struct InterferencesRenderer {
    config: InterferencesConfig,
    current_rotation: i32,
    fadeout: f64,
    scratch: Option<AvsFrame>,
}

impl InterferencesRenderer {
    const FULL: i32 = 255;
    const MAX_LAYERS: i32 = 8;

    /// Creates an `Interferences` renderer.
    pub fn new(config: InterferencesConfig) -> Self {
        let rot = config.init_rotation;
        Self {
            config,
            current_rotation: rot,
            fadeout: PI,
            scratch: None,
        }
    }

    /// Decodes an `Interferences` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let layers = reader.int32_or(2).clamp(0, Self::MAX_LAYERS) as usize;
        let init_rotation = reader.int32_or(0);
        let distance = reader.int32_or(10);
        let alpha = reader.int32_or(128);
        let rotation = reader.int32_or(0);
        let additive = reader.int32_or(0) != 0;
        let fifty = reader.int32_or(0) != 0;
        let blend = if additive {
            AvsBlendMode::Additive
        } else if fifty {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        Self::new(InterferencesConfig {
            enabled,
            layers,
            init_rotation,
            distance,
            alpha,
            rotation,
            blend,
            on_beat_distance: reader.int32_or(32),
            on_beat_alpha: reader.int32_or(192),
            on_beat_rotation: reader.int32_or(25),
            separate_rgb: reader.int32_or(1) != 0,
            on_beat: reader.int32_or(1) != 0,
            on_beat_speed: reader.float_or(0.2),
        })
    }

    #[inline]
    fn lerp(from: i32, to: i32, s: f64) -> i32 {
        (f64::from(from) + f64::from(to - from) * s) as i32
    }
}

impl AvsComponentRenderer for InterferencesRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.config.enabled || self.config.layers == 0 {
            return;
        }
        if self.config.on_beat && state.beat && self.fadeout >= PI {
            self.fadeout = 0.0;
        }
        let s = self.fadeout.sin();
        let rot_step = Self::lerp(self.config.rotation, self.config.on_beat_rotation, s);
        let alpha_now = Self::lerp(self.config.alpha, self.config.on_beat_alpha, s);
        let dist_now = Self::lerp(self.config.distance, self.config.on_beat_distance, s);

        let layers = self.config.layers;
        let mut x_pts = [0_i32; 8];
        let mut y_pts = [0_i32; 8];
        let mut angle = f64::from(self.current_rotation) / f64::from(Self::FULL) * 2.0 * PI;
        let angle_step = 2.0 * PI / (layers as f64);
        for i in 0..layers {
            x_pts[i] = (angle.cos() * f64::from(dist_now)) as i32;
            y_pts[i] = (angle.sin() * f64::from(dist_now)) as i32;
            angle += angle_step;
        }

        let needs_new = self
            .scratch
            .as_ref()
            .is_none_or(|existing| !existing.same_size_as(frame));
        if needs_new {
            self.scratch = Some(AvsFrame::new(frame.width(), frame.height()));
        }
        let out = self.scratch.as_mut().expect("scratch just allocated");
        let w = frame.width();
        let h = frame.height();
        let wi = w as i32;
        let hi = h as i32;
        let split_channels = self.config.separate_rgb && layers.is_multiple_of(3);
        let src = frame.pixels();
        let dst = out.pixels_mut();

        for y in 0..h {
            let yi = y as i32;
            for x in 0..w {
                let xi = x as i32;
                let (mut r, mut g, mut b) = (0_i32, 0_i32, 0_i32);
                for i in 0..layers {
                    let sx = xi - x_pts[i];
                    let sy = yi - y_pts[i];
                    if sx < 0 || sx >= wi || sy < 0 || sy >= hi {
                        continue;
                    }
                    let px = src[(sy as usize) * w + (sx as usize)];
                    if split_channels {
                        match i % 3 {
                            0 => r += red_of(px) * alpha_now / Self::FULL,
                            1 => g += green_of(px) * alpha_now / Self::FULL,
                            _ => b += blue_of(px) * alpha_now / Self::FULL,
                        }
                    } else {
                        r += red_of(px) * alpha_now / Self::FULL;
                        g += green_of(px) * alpha_now / Self::FULL;
                        b += blue_of(px) * alpha_now / Self::FULL;
                    }
                }
                dst[y * w + x] = pixel_of(r, g, b);
            }
        }

        self.current_rotation += rot_step;
        if self.current_rotation > Self::FULL {
            self.current_rotation -= Self::FULL;
        }
        if self.current_rotation < -Self::FULL {
            self.current_rotation += Self::FULL;
        }
        self.fadeout = (self.fadeout + f64::from(self.config.on_beat_speed)).min(PI);
        if self.fadeout < -PI {
            self.fadeout = PI;
        }

        if self.config.blend == AvsBlendMode::Replace {
            frame.copy_from(out);
        } else {
            AvsBlend::blend(self.config.blend, out, frame, Self::FULL);
        }
    }
}
