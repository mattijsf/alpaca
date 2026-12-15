// SPDX-License-Identifier: GPL-3.0-or-later

//! Pixel-loop Trans and Render components: `Fast Brightness`, `Brightness`, `Colorfade`,
//! `Color Clip`, `Unique Tone`, `Mirror`, `Clear Screen`, `Mosaic`, and `Interleave`.
//!
//! Arithmetic transcribed from `vis_avs` (BSD 3-clause; see `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::builtins::beat_color::fill_frame;
use crate::fields::pair_blend;
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Doubles, halves, or leaves every pixel unchanged (`Fast Brightness`).
#[derive(Debug, Clone)]
pub struct FastBrightnessRenderer {
    factor: f64,
}

impl FastBrightnessRenderer {
    const FACTORS: [f64; 3] = [2.0, 0.5, 1.0];

    /// Creates a `Fast Brightness` renderer.
    pub fn new(factor: f64) -> Self {
        Self { factor }
    }

    /// Decodes a `Fast Brightness` component body.
    pub fn read(body: &[u8]) -> Self {
        let idx = BodyReader::new(body).int32_or(0);
        let factor = usize::try_from(idx)
            .ok()
            .and_then(|i| Self::FACTORS.get(i).copied())
            .unwrap_or(1.0);
        Self::new(factor)
    }
}

impl AvsComponentRenderer for FastBrightnessRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if self.factor == 1.0 {
            return;
        }
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            *pixel = pixel_of(
                (f64::from(red_of(p)) * self.factor) as i32,
                (f64::from(green_of(p)) * self.factor) as i32,
                (f64::from(blue_of(p)) * self.factor) as i32,
            );
        }
    }
}

/// Per-channel asymmetric brightness gain with optional color-cube exclusion (`Brightness`,
/// `e_brightness.cpp`).
#[derive(Debug, Clone)]
pub struct BrightnessRenderer {
    enabled: bool,
    red_table: [i32; 256],
    green_table: [i32; 256],
    blue_table: [i32; 256],
    blend: AvsBlendMode,
    exclude: bool,
    exclude_colour: u32,
    exclude_distance: i32,
}

impl BrightnessRenderer {
    const UNITY: f32 = 4096.0;
    const POSITIVE_STEEPNESS: f32 = 16.0;
    const FIXED_ONE: f32 = 65_536.0;
    const DEFAULT_DISTANCE: i32 = 16;

    /// Creates a `Brightness` renderer (`gains` in `-4096..=4096`).
    pub fn new(
        enabled: bool,
        gains: [i32; 3],
        blend: AvsBlendMode,
        exclude: bool,
        exclude_colour: u32,
        exclude_distance: i32,
    ) -> Self {
        Self {
            enabled,
            red_table: Self::table_for(gains[0]),
            green_table: Self::table_for(gains[1]),
            blue_table: Self::table_for(gains[2]),
            blend,
            exclude,
            exclude_colour: AvsFrame::from_config(exclude_colour),
            exclude_distance,
        }
    }

    /// Decodes a `Brightness` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let additive = reader.int32_or(0) != 0;
        let fifty = reader.int32_or(1) != 0;
        let blend = if fifty {
            AvsBlendMode::FiftyFifty
        } else if additive {
            AvsBlendMode::Additive
        } else {
            AvsBlendMode::Replace
        };
        let red = reader.int32_or(0);
        let green = reader.int32_or(0);
        let blue = reader.int32_or(0);
        let separate = reader.int32_or(0) != 0;
        let exclude_colour = AvsFrame::from_config(reader.int32_or(0) as u32);
        let exclude = reader.int32_or(0) != 0;
        let distance = reader.int32_or(Self::DEFAULT_DISTANCE);
        Self::new(
            enabled,
            [
                red,
                if separate { green } else { red },
                if separate { blue } else { red },
            ],
            blend,
            exclude,
            exclude_colour,
            distance,
        )
    }

    fn table_for(gain: i32) -> [i32; 256] {
        let steepness = if gain < 0 {
            1.0
        } else {
            Self::POSITIVE_STEEPNESS
        };
        let scale = ((1.0 + steepness * ((gain as f32) / Self::UNITY)) * Self::FIXED_ONE) as i32;
        let mut table = [0_i32; 256];
        for (n, slot) in table.iter_mut().enumerate() {
            *slot = (((n as i32) * scale) >> 16).clamp(0, 255);
        }
        table
    }

    #[inline]
    fn near(&self, pixel: u32) -> bool {
        (red_of(pixel) - red_of(self.exclude_colour)).abs() <= self.exclude_distance
            && (green_of(pixel) - green_of(self.exclude_colour)).abs() <= self.exclude_distance
            && (blue_of(pixel) - blue_of(self.exclude_colour)).abs() <= self.exclude_distance
    }
}

impl AvsComponentRenderer for BrightnessRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            if self.exclude && self.near(p) {
                continue;
            }
            let lit = pixel_of(
                self.red_table[red_of(p) as usize],
                self.green_table[green_of(p) as usize],
                self.blue_table[blue_of(p) as usize],
            );
            *pixel = if self.blend == AvsBlendMode::Replace {
                lit
            } else {
                AvsBlend::pixel(self.blend, lit, p, 255)
            };
        }
    }
}

/// Settings for [`ColorfadeRenderer`].
#[derive(Debug, Clone)]
pub struct ColorfadeSettings {
    /// Whether the effect is enabled.
    pub enabled: bool,
    /// Steady-state faders `(2nd, max, 3rd/gray)`.
    pub faders: [i32; 3],
    /// Beat-triggered faders `(2nd, max, 3rd/gray)`.
    pub beat_faders: [i32; 3],
    /// Enable on-beat fader snaps.
    pub on_beat: bool,
    /// Roll random faders on beat.
    pub on_beat_random: bool,
    /// Use Winamp v2.81d swapped walk between beats (version byte `0`).
    pub swapped_walk: bool,
}

/// Drifts a pixel's channels apart based on which channel is strictly brightest (`Colorfade`,
/// `e_colorfade.cpp`).
#[derive(Debug, Clone)]
pub struct ColorfadeRenderer {
    settings: ColorfadeSettings,
    cur: [i32; 3],
    rng: AvsRng,
}

impl ColorfadeRenderer {
    const ENABLED_BIT: i32 = 0x01;
    const RANDOM_BIT: i32 = 0x02;
    const ON_BEAT_BIT: i32 = 0x04;
    const DEFAULT_FADER: i32 = 8;
    const SEED: u64 = 0x6661_6465;

    /// Creates a `Colorfade` renderer.
    pub fn new(settings: ColorfadeSettings) -> Self {
        let cur = settings.faders;
        Self {
            settings,
            cur,
            rng: AvsRng::new(Self::SEED),
        }
    }

    /// Decodes a `Colorfade` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let flags = reader.int32_or(Self::ENABLED_BIT);
        let f2 = reader.int32_or(Self::DEFAULT_FADER);
        let fmax = reader.int32_or(-Self::DEFAULT_FADER);
        let f3 = reader.int32_or(-Self::DEFAULT_FADER);
        let b2 = reader.int32_or(f2);
        let bmax = reader.int32_or(fmax);
        let b3 = reader.int32_or(f3);
        Self::new(ColorfadeSettings {
            enabled: (flags & Self::ENABLED_BIT) != 0,
            faders: [f2, fmax, f3],
            beat_faders: [b2, bmax, b3],
            on_beat: (flags & Self::ON_BEAT_BIT) != 0,
            on_beat_random: (flags & Self::RANDOM_BIT) != 0,
            swapped_walk: (flags >> 24).trailing_zeros() >= 7,
        })
    }

    #[inline]
    fn step_toward(cur: i32, target: i32) -> i32 {
        match cur.cmp(&target) {
            std::cmp::Ordering::Less => cur + 1,
            std::cmp::Ordering::Greater => cur - 1,
            std::cmp::Ordering::Equal => cur,
        }
    }

    fn step(&mut self, beat: bool) {
        self.cur[0] = Self::step_toward(self.cur[0], self.settings.faders[0]);
        if self.settings.swapped_walk {
            self.cur[1] = Self::step_toward(self.cur[1], self.settings.faders[2]);
            self.cur[2] = Self::step_toward(self.cur[2], self.settings.faders[1]);
        } else {
            self.cur[1] = Self::step_toward(self.cur[1], self.settings.faders[1]);
            self.cur[2] = Self::step_toward(self.cur[2], self.settings.faders[2]);
        }
        if !self.settings.on_beat {
            self.cur = self.settings.faders;
        } else if beat && self.settings.on_beat_random {
            self.cur[0] = self.rng.next_i32(32) - 6;
            let mut m = self.rng.next_i32(64) - 32;
            if m < 0 && m > -16 {
                m = -32;
            }
            if (0..16).contains(&m) {
                m = 32;
            }
            self.cur[1] = m;
            self.cur[2] = self.rng.next_i32(32) - 6;
        } else if beat {
            self.cur = self.settings.beat_faders;
        }
    }
}

impl AvsComponentRenderer for ColorfadeRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled {
            return;
        }
        self.step(state.beat);
        let [c2, cmax, c3] = self.cur;
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            let r = red_of(p);
            let g = green_of(p);
            let b = blue_of(p);
            *pixel = if g > r && g > b {
                pixel_of(r + c2, g + cmax, b + c3)
            } else if b > r && b > g {
                pixel_of(r + c3, g + c2, b + cmax)
            } else if r > g && r > b {
                pixel_of(r + cmax, g + c3, b + c2)
            } else {
                pixel_of(r + c3, g + c3, b + c3)
            };
        }
    }
}

/// Threshold mode for [`ColorClipRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsClipMode {
    /// Disabled.
    Off,
    /// Replace pixels where every channel is `<=` the threshold color.
    Below,
    /// Replace pixels where every channel is `>=` the threshold color.
    Above,
    /// Replace pixels within Euclidean distance `level * 2` of the threshold color.
    Near,
}

/// Replaces pixels matching a channel threshold or color sphere (`Color Clip`, `e_colorclip.cpp`).
#[derive(Debug, Clone)]
pub struct ColorClipRenderer {
    mode: AvsClipMode,
    against: u32,
    replacement: u32,
    level: i32,
}

impl ColorClipRenderer {
    const DEFAULT_CLIP: i32 = 0x20_2020;
    const DEFAULT_LEVEL: i32 = 10;

    /// Creates a `Color Clip` renderer.
    pub fn new(mode: AvsClipMode, against: u32, replacement: u32, level: i32) -> Self {
        Self {
            mode,
            against: AvsFrame::from_config(against),
            replacement: AvsFrame::from_config(replacement),
            level,
        }
    }

    /// Decodes a `Color Clip` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let mode = match reader.int32_or(1) {
            0 => AvsClipMode::Off,
            1 => AvsClipMode::Below,
            2 => AvsClipMode::Above,
            _ => AvsClipMode::Near,
        };
        let clip = reader.int32_or(Self::DEFAULT_CLIP);
        let replacement = reader.int32_or(clip);
        let level = reader.int32_or(Self::DEFAULT_LEVEL);
        Self::new(mode, clip as u32, replacement as u32, level)
    }

    #[inline]
    fn clips(&self, pixel: u32) -> bool {
        let r = red_of(pixel);
        let g = green_of(pixel);
        let b = blue_of(pixel);
        let ar = red_of(self.against);
        let ag = green_of(self.against);
        let ab = blue_of(self.against);
        match self.mode {
            AvsClipMode::Below => r <= ar && g <= ag && b <= ab,
            AvsClipMode::Above => r >= ar && g >= ag && b >= ab,
            AvsClipMode::Near => {
                let dr = r - ar;
                let dg = g - ag;
                let db = b - ab;
                let lim = self.level * 2;
                dr * dr + dg * dg + db * db <= lim * lim
            }
            AvsClipMode::Off => false,
        }
    }
}

impl AvsComponentRenderer for ColorClipRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if self.mode == AvsClipMode::Off {
            return;
        }
        for pixel in frame.pixels_mut() {
            if self.clips(*pixel) {
                *pixel = self.replacement;
            }
        }
    }
}

/// Monochromatic tinting driven by each pixel's brightest channel (`Unique Tone`,
/// `e_uniquetone.cpp`).
#[derive(Debug, Clone)]
pub struct UniqueToneRenderer {
    enabled: bool,
    red_table: [i32; 256],
    green_table: [i32; 256],
    blue_table: [i32; 256],
    invert: bool,
    blend: AvsBlendMode,
}

impl UniqueToneRenderer {
    const WHITE: i32 = 0x00FF_FFFF;

    /// Creates a `Unique Tone` renderer.
    pub fn new(enabled: bool, tone: u32, invert: bool, blend: AvsBlendMode) -> Self {
        let t = AvsFrame::from_config(tone);
        Self {
            enabled,
            red_table: Self::table_for(red_of(t)),
            green_table: Self::table_for(green_of(t)),
            blue_table: Self::table_for(blue_of(t)),
            invert,
            blend,
        }
    }

    /// Decodes a `Unique Tone` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let tone = reader.int32_or(Self::WHITE) as u32;
        let blend = pair_blend(&mut reader, 0).unwrap_or(AvsBlendMode::Replace);
        let invert = reader.int32_or(0) != 0;
        Self::new(enabled, tone, invert, blend)
    }

    fn table_for(channel: i32) -> [i32; 256] {
        let mut table = [0_i32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = (((i as f64) / 255.0) * f64::from(channel)) as i32;
        }
        table
    }
}

impl AvsComponentRenderer for UniqueToneRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if !self.enabled {
            return;
        }
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            let brightest = red_of(p).max(green_of(p)).max(blue_of(p));
            let idx = if self.invert {
                (255 - brightest) as usize
            } else {
                brightest as usize
            };
            let toned = pixel_of(
                self.red_table[idx],
                self.green_table[idx],
                self.blue_table[idx],
            );
            *pixel = if self.blend == AvsBlendMode::Replace {
                toned
            } else {
                AvsBlend::pixel(self.blend, toned, p, 255)
            };
        }
    }
}

/// Settings for [`MirrorRenderer`].
#[derive(Debug, Clone)]
pub struct MirrorSettings {
    /// Enabled flag.
    pub enabled: bool,
    /// Mirror top half onto bottom half.
    pub top_to_bottom: bool,
    /// Mirror bottom half onto top half.
    pub bottom_to_top: bool,
    /// Mirror left half onto right half.
    pub left_to_right: bool,
    /// Mirror right half onto left half.
    pub right_to_left: bool,
    /// Randomly roll active fold directions on each beat.
    pub on_beat_random: bool,
    /// Smooth 16-step transition duration in frames per step (`0` = instant).
    pub transition_duration: i32,
}

/// Folds halves of the frame onto each other (`Mirror`, `e_mirror.cpp`).
#[derive(Debug, Clone)]
pub struct MirrorRenderer {
    settings: MirrorSettings,
    cur: [i32; 4],    // [tb, bt, lr, rl]
    target: [i32; 4], // [tb, bt, lr, rl]
    stepper: i32,
    rng: AvsRng,
}

impl MirrorRenderer {
    const FULL_FOLD: i32 = 16;
    const NIBBLES: u32 = 0x000F_0F0F;
    const SEED: u64 = 0x6D69_7272;

    /// Creates a `Mirror` renderer.
    pub fn new(settings: MirrorSettings) -> Self {
        Self {
            settings,
            cur: [0; 4],
            target: [0; 4],
            stepper: 0,
            rng: AvsRng::new(Self::SEED),
        }
    }

    /// Decodes a `Mirror` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let directions = reader.int32_or(0x01);
        let on_beat_random = reader.int32_or(0) != 0;
        let smooth = reader.int32_or(0) != 0;
        let stored_duration = reader.int32_or(4);
        Self::new(MirrorSettings {
            enabled,
            top_to_bottom: (directions & 0x01) != 0,
            bottom_to_top: (directions & 0x02) != 0,
            left_to_right: (directions & 0x04) != 0,
            right_to_left: (directions & 0x08) != 0,
            on_beat_random,
            transition_duration: if smooth { stored_duration } else { 0 },
        })
    }

    fn roll_targets(&mut self) {
        let roll = self.rng.next_i32(32_768);
        let s = &self.settings;
        if s.top_to_bottom && s.bottom_to_top {
            let v = roll % 3;
            self.target[0] = if v == 2 { Self::FULL_FOLD } else { 0 };
            self.target[1] = if v == 1 { Self::FULL_FOLD } else { 0 };
        } else if s.top_to_bottom {
            self.target[0] = if (roll & 1) != 0 { Self::FULL_FOLD } else { 0 };
            self.target[1] = 0;
        } else if s.bottom_to_top {
            self.target[1] = if (roll & 1) != 0 { Self::FULL_FOLD } else { 0 };
            self.target[0] = 0;
        } else {
            self.target[0] = 0;
            self.target[1] = 0;
        }

        if s.left_to_right && s.right_to_left {
            let h = (roll >> 2) % 3;
            self.target[2] = if h == 2 { Self::FULL_FOLD } else { 0 };
            self.target[3] = if h == 1 { Self::FULL_FOLD } else { 0 };
        } else if s.left_to_right {
            self.target[2] = if (roll & 1) != 0 { Self::FULL_FOLD } else { 0 };
            self.target[3] = 0;
        } else if s.right_to_left {
            self.target[3] = if (roll & 1) != 0 { Self::FULL_FOLD } else { 0 };
            self.target[2] = 0;
        } else {
            self.target[2] = 0;
            self.target[3] = 0;
        }
    }

    fn step_currents(&mut self) {
        if self.settings.transition_duration <= 0 {
            return;
        }
        if self.stepper > 0 {
            self.stepper -= 1;
            return;
        }
        for i in 0..4 {
            self.cur[i] = match self.cur[i].cmp(&self.target[i]) {
                std::cmp::Ordering::Less => self.cur[i] + 1,
                std::cmp::Ordering::Greater => self.cur[i] - 1,
                std::cmp::Ordering::Equal => self.cur[i],
            };
        }
        self.stepper = self.settings.transition_duration;
    }

    #[inline]
    fn blend_adapt(a: u32, b: u32, divisor: i32) -> u32 {
        let d = divisor as u32;
        let inv = (Self::FULL_FOLD as u32) - d;
        OPAQUE | (((a >> 4) & Self::NIBBLES) * inv + ((b >> 4) & Self::NIBBLES) * d)
    }

    fn vertical(frame: &mut AvsFrame, from_top: bool, divisor: i32, blending: bool) {
        let w = frame.width();
        let h = frame.height();
        for y in 0..(h / 2) {
            let mirrored = h - 1 - y;
            let (from, to) = if from_top {
                (y, mirrored)
            } else {
                (mirrored, y)
            };
            if blending {
                for x in 0..w {
                    let dst = frame.get(x, to);
                    let src = frame.get(x, from);
                    frame.set(x, to, Self::blend_adapt(dst, src, divisor));
                }
            } else {
                let pixels = frame.pixels_mut();
                let from_start = from * w;
                let to_start = to * w;
                pixels.copy_within(from_start..from_start + w, to_start);
            }
        }
    }

    fn horizontal(frame: &mut AvsFrame, from_left: bool, divisor: i32, blending: bool) {
        let w = frame.width();
        let h = frame.height();
        for x in 0..(w / 2) {
            let mirrored = w - 1 - x;
            let (from, to) = if from_left {
                (x, mirrored)
            } else {
                (mirrored, x)
            };
            for y in 0..h {
                let src = frame.get(from, y);
                let out = if blending {
                    Self::blend_adapt(frame.get(to, y), src, divisor)
                } else {
                    src
                };
                frame.set(to, y, out);
            }
        }
    }
}

impl AvsComponentRenderer for MirrorRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled {
            return;
        }
        if self.settings.on_beat_random {
            if state.beat {
                self.roll_targets();
                if self.settings.transition_duration == 0 {
                    self.cur = self.target;
                }
            }
        } else {
            let s = &self.settings;
            self.cur = [
                if s.top_to_bottom { Self::FULL_FOLD } else { 0 },
                if s.bottom_to_top { Self::FULL_FOLD } else { 0 },
                if s.left_to_right { Self::FULL_FOLD } else { 0 },
                if s.right_to_left { Self::FULL_FOLD } else { 0 },
            ];
            self.target = self.cur;
        }
        let smooth = self.settings.transition_duration > 0;
        if self.cur[2] != 0 {
            Self::horizontal(
                frame,
                true,
                self.cur[2],
                smooth && self.cur[2] != self.target[2],
            );
        }
        if self.cur[3] != 0 {
            Self::horizontal(
                frame,
                false,
                self.cur[3],
                smooth && self.cur[3] != self.target[3],
            );
        }
        if self.cur[0] != 0 {
            Self::vertical(
                frame,
                true,
                self.cur[0],
                smooth && self.cur[0] != self.target[0],
            );
        }
        if self.cur[1] != 0 {
            Self::vertical(
                frame,
                false,
                self.cur[1],
                smooth && self.cur[1] != self.target[1],
            );
        }
        self.step_currents();
    }
}

/// Fills the whole frame with a solid color once or every frame (`Clear Screen`).
#[derive(Debug, Clone)]
pub struct ClearScreenRenderer {
    enabled: bool,
    colour: u32,
    blend: Option<AvsBlendMode>,
    only_first: bool,
    cleared: bool,
}

impl ClearScreenRenderer {
    /// Creates a `Clear Screen` renderer (`blend == None` inherits the active render mode).
    pub fn new(enabled: bool, colour: u32, blend: Option<AvsBlendMode>, only_first: bool) -> Self {
        Self {
            enabled,
            colour: AvsFrame::from_config(colour),
            blend,
            only_first,
            cleared: false,
        }
    }

    /// Decodes a `Clear Screen` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let colour = reader.int32_or(0) as u32;
        let blend = pair_blend(&mut reader, 0);
        let only_first = reader.int32_or(0) != 0;
        Self::new(enabled, colour, blend, only_first)
    }
}

impl AvsComponentRenderer for ClearScreenRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled || (self.only_first && self.cleared) {
            return;
        }
        self.cleared = true;
        fill_frame(
            frame,
            self.colour,
            self.blend.unwrap_or_else(|| state.render_blend()),
        );
    }
}

/// Fixed-point pixelation mosaic with optional beat snap and linear decay (`Mosaic`,
/// `e_mosaic.cpp`).
#[derive(Debug, Clone)]
pub struct MosaicRenderer {
    enabled: bool,
    size: i32,
    beat_size: i32,
    grow_on_beat: bool,
    blend: AvsBlendMode,
    beat_frames: i32,
    cur_size: i32,
    cooldown: i32,
    scratch: Vec<u32>,
}

impl MosaicRenderer {
    const CELLS_OFF: i32 = 100;

    /// Creates a `Mosaic` renderer.
    pub fn new(
        enabled: bool,
        size: i32,
        beat_size: i32,
        grow_on_beat: bool,
        blend: AvsBlendMode,
        beat_frames: i32,
    ) -> Self {
        Self {
            enabled,
            size,
            beat_size,
            grow_on_beat,
            blend,
            beat_frames,
            cur_size: size,
            cooldown: 0,
            scratch: Vec::new(),
        }
    }

    /// Decodes a `Mosaic` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let size = reader.int32_or(50);
        let beat_size = reader.int32_or(50);
        let blend = pair_blend(&mut reader, 0).unwrap_or(AvsBlendMode::Replace);
        let grow_on_beat = reader.int32_or(0) != 0;
        let beat_frames = reader.int32_or(15);
        Self::new(enabled, size, beat_size, grow_on_beat, blend, beat_frames)
    }

    fn paint(&mut self, frame: &mut AvsFrame) {
        let cells = self.cur_size.max(1);
        let w = frame.width();
        let h = frame.height();
        let total = w * h;
        if self.scratch.len() != total {
            self.scratch.resize(total, OPAQUE);
        }
        self.scratch.copy_from_slice(frame.pixels());
        let step_x = ((w as i32) << 16) / cells;
        let step_y = ((h as i32) << 16) / cells;
        let mut ypos = ((step_y as u32) >> 17) as usize;
        let mut dypos = 0_i32;
        let mut dest = 0_usize;
        let dst = frame.pixels_mut();
        for _ in 0..h {
            if ypos >= h {
                break;
            }
            let row_base = ypos * w;
            let mut xpos = ((step_x as u32) >> 17) as usize;
            let mut dpos = 0_i32;
            for _ in 0..w {
                if xpos >= w || dest >= total {
                    break;
                }
                let cell = self.scratch[row_base + xpos];
                dst[dest] = if self.blend == AvsBlendMode::Replace {
                    cell
                } else {
                    AvsBlend::pixel(self.blend, cell, self.scratch[dest], 255)
                };
                dest += 1;
                dpos += 1 << 16;
                if dpos >= step_x {
                    xpos += (dpos >> 16) as usize;
                    dpos -= step_x;
                    if xpos >= w {
                        break;
                    }
                }
            }
            dypos += 1 << 16;
            if dypos >= step_y {
                ypos += (dypos >> 16) as usize;
                dypos -= step_y;
            }
        }
    }
}

impl AvsComponentRenderer for MosaicRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        if self.grow_on_beat && state.beat {
            self.cur_size = self.beat_size;
            self.cooldown = self.beat_frames;
        } else if self.cooldown == 0 {
            self.cur_size = self.size;
        }
        if self.cur_size < Self::CELLS_OFF {
            self.paint(frame);
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            if self.cooldown > 0 && self.beat_frames > 0 {
                let step = (self.size - self.beat_size).abs() / self.beat_frames;
                self.cur_size += step * if self.beat_size > self.size { -1 } else { 1 };
            }
        }
    }
}

/// Settings for [`InterleaveRenderer`].
#[derive(Debug, Clone)]
pub struct InterleaveSettings {
    /// Enabled flag.
    pub enabled: bool,
    /// Horizontal band width (`0` disables X bands).
    pub every_x: i32,
    /// Vertical band height (`0` disables Y bands).
    pub every_y: i32,
    /// Band fill color (`0xFFRRGGBB`).
    pub colour: u32,
    /// Band blend mode.
    pub blend: AvsBlendMode,
    /// Snap widths on beat.
    pub on_beat: bool,
    /// Beat horizontal band width.
    pub beat_x: i32,
    /// Beat vertical band height.
    pub beat_y: i32,
    /// Beat decay duration (`0..=64`).
    pub beat_frames: i32,
}

/// Alternating horizontal/vertical colored bands (`Interleave`, `e_interleave.cpp`).
#[derive(Debug, Clone)]
pub struct InterleaveRenderer {
    settings: InterleaveSettings,
    cur_x: f64,
    cur_y: f64,
}

impl InterleaveRenderer {
    /// Creates an `Interleave` renderer.
    pub fn new(settings: InterleaveSettings) -> Self {
        let cur_x = f64::from(settings.every_x);
        let cur_y = f64::from(settings.every_y);
        Self {
            settings,
            cur_x,
            cur_y,
        }
    }

    /// Decodes an `Interleave` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let every_x = reader.int32_or(1);
        let every_y = reader.int32_or(1);
        let colour = AvsFrame::from_config(reader.int32_or(0) as u32);
        let blend = pair_blend(&mut reader, 0).unwrap_or(AvsBlendMode::Replace);
        let on_beat = reader.int32_or(0) != 0;
        let beat_x = reader.int32_or(1);
        let beat_y = reader.int32_or(1);
        let beat_frames = reader.int32_or(4);
        Self::new(InterleaveSettings {
            enabled,
            every_x,
            every_y,
            colour,
            blend,
            on_beat,
            beat_x,
            beat_y,
            beat_frames,
        })
    }

    fn fill_span(&self, pixels: &mut [u32], from: usize, count: usize) {
        let colour = self.settings.colour;
        if self.settings.blend == AvsBlendMode::Replace {
            pixels[from..from + count].fill(colour);
        } else {
            for p in &mut pixels[from..from + count] {
                *p = AvsBlend::pixel(self.settings.blend, colour, *p, 255);
            }
        }
    }
}

impl AvsComponentRenderer for InterleaveRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.settings.enabled {
            return;
        }
        let lerp = (f64::from(self.settings.beat_frames) + 512.0 - 64.0) / 512.0;
        self.cur_x = self.cur_x * lerp + f64::from(self.settings.every_x) * (1.0 - lerp);
        self.cur_y = self.cur_y * lerp + f64::from(self.settings.every_y) * (1.0 - lerp);
        if state.beat && self.settings.on_beat {
            self.cur_x = f64::from(self.settings.beat_x);
            self.cur_y = f64::from(self.settings.beat_y);
        }
        let stride_x = self.cur_x as i32;
        let stride_y = self.cur_y as i32;
        if stride_x < 0 || stride_y < 0 {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        let mut fill_y = stride_y != 0;
        let mut edge_y = if stride_y > 0 {
            ((h as i32) % stride_y) / 2
        } else {
            0
        };
        let edge_x = if stride_x > 0 {
            ((w as i32) % stride_x) / 2
        } else {
            0
        };
        let pixels = frame.pixels_mut();
        let mut dest = 0;
        for _ in 0..h {
            if stride_y != 0 {
                edge_y += 1;
                if edge_y >= stride_y {
                    fill_y = !fill_y;
                    edge_y = 0;
                }
            }
            if fill_y {
                self.fill_span(pixels, dest, w);
                dest += w;
            } else if stride_x != 0 {
                let mut x = w as i32;
                let mut edge = edge_x;
                let mut fill_x = true;
                while x > 0 {
                    let run = x.min(stride_x - edge).max(1) as usize;
                    edge = 0;
                    x -= run as i32;
                    if fill_x {
                        self.fill_span(pixels, dest, run);
                    }
                    dest += run;
                    fill_x = !fill_x;
                }
            } else {
                dest += w;
            }
        }
    }
}
