// SPDX-License-Identifier: GPL-3.0-or-later

//! Built-in AVS `Render` components: `Timescope`, `Dot Grid`, `Ring`, `Starfield`, `Bass Spin`,
//! `Oscilloscope Star`, `Rotating Stars`, `Dot Fountain`, `Dot Plane`, and `Triangle`.
//!
//! Transcribed from `vis_avs` (BSD 3-clause; see `NOTICE.md`).

use std::f64::consts::PI;

use crate::audio::{AvsAudioFrame, AVS_SAMPLES};
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::draw::{AvsDraw, LineStyle};
use crate::eel::{self, Eel, EelCode, EelScope, EelVar};
use crate::fields::{colour_list_or, pair_blend, ColourCycle};
use crate::frame::{blue_of, green_of, pixel_of, red_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// `Render / Timescope` — scrolling vertical spectrogram bar.
pub struct TimescopeRenderer {
    enabled: bool,
    colour: u32,
    blend: Option<AvsBlendMode>,
    channel: i32,
    bands: usize,
    column: usize,
}

impl TimescopeRenderer {
    /// Parses a `Timescope` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let colour = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        let blend = pair_blend(&mut reader, 0);
        let channel = reader.int32_or(2);
        let bands = reader.int32_or(576).clamp(16, 576) as usize;
        Self {
            enabled,
            colour,
            blend,
            channel,
            bands,
            column: 0,
        }
    }

    fn channel_spectrum<'a>(&self, audio: &'a AvsAudioFrame) -> &'a [f32] {
        let _ = self.channel;
        audio.spectrum()
    }
}

impl AvsComponentRenderer for TimescopeRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        let w = frame.width();
        let h = frame.height();
        let x = self.column % w;
        self.column = (x + 1) % w;
        let spec = self.channel_spectrum(audio);
        let mode = self.blend.unwrap_or_else(|| state.render_blend());
        let adjust = state.render_adjust();
        let r = red_of(self.colour);
        let g = green_of(self.colour);
        let b = blue_of(self.colour);
        let bands = self.bands.min(spec.len());
        if bands == 0 {
            return;
        }

        for y in 0..h {
            let idx = (y * bands / h).min(spec.len() - 1);
            let amp = (spec[idx] * 255.0).clamp(0.0, 255.0) as i32;
            let px = pixel_of(r * amp / 255, g * amp / 255, b * amp / 255);
            AvsDraw::dot(frame, x as i32, y as i32, px, mode, adjust);
        }
    }
}

/// `Render / Dot Grid` — drifting grid of colored dots.
pub struct DotGridRenderer {
    colours: ColourCycle,
    spacing: i32,
    x_move: i32,
    y_move: i32,
    blend: Option<AvsBlendMode>,
    xp: f64,
    yp: f64,
}

impl DotGridRenderer {
    /// Parses a `Dot Grid` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let colours = ColourCycle::new(colour_list_or(&mut reader, 1));
        let spacing = reader.int32_or(8).max(2);
        let x_move = reader.int32_or(128);
        let y_move = reader.int32_or(128);
        let blend_raw = reader.int32_or(3);
        let blend = match blend_raw {
            0 => Some(AvsBlendMode::Replace),
            1 => Some(AvsBlendMode::Additive),
            2 => Some(AvsBlendMode::FiftyFifty),
            _ => None,
        };
        Self {
            colours,
            spacing,
            x_move,
            y_move,
            blend,
            xp: 0.0,
            yp: 0.0,
        }
    }
}

impl AvsComponentRenderer for DotGridRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let colour = self.colours.next();
        let mode = self.blend.unwrap_or_else(|| state.render_blend());
        let adjust = state.render_adjust();
        let w = frame.width() as i32;
        let h = frame.height() as i32;
        let spacing = self.spacing.max(2);
        let sx = (self.xp as i32).rem_euclid(spacing);
        let sy = (self.yp as i32).rem_euclid(spacing);

        let mut y = sy;
        while y < h {
            let mut x = sx;
            while x < w {
                AvsDraw::dot(frame, x, y, colour, mode, adjust);
                x += spacing;
            }
            y += spacing;
        }
        self.xp += f64::from(self.x_move) / 32.0;
        self.yp += f64::from(self.y_move) / 32.0;
    }
}

/// `Render / Ring` — circular oscilloscope or spectrum ring.
pub struct RingRenderer {
    effect: i32,
    colours: ColourCycle,
    size: i32,
    source: i32,
}

impl RingRenderer {
    const SEGMENTS: usize = 80;

    /// Parses a `Ring` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let effect = reader.int32_or(0);
        let colours = ColourCycle::new(colour_list_or(&mut reader, 1));
        let size = reader.int32_or(8).clamp(1, 64);
        let source = reader.int32_or(0);
        Self {
            effect,
            colours,
            size,
            source,
        }
    }
}

impl AvsComponentRenderer for RingRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        let colour = self.colours.next();
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };

        let position = (self.effect >> 4) & 3;
        let cx = match position {
            0 => w * 0.25,
            1 => w * 0.75,
            _ => w * 0.5,
        };
        let cy = h * 0.5;
        let base_r = (w.min(h) * f64::from(self.size) / 32.0) * 0.5;
        let scale = w.min(h) * 0.25;
        let is_spectrum = self.source != 0;
        let data = if is_spectrum {
            audio.spectrum()
        } else {
            audio.waveform()
        };
        if data.is_empty() {
            return;
        }

        let mut prev: Option<(i32, i32)> = None;
        let mut first: Option<(i32, i32)> = None;
        for i in 0..Self::SEGMENTS {
            let angle = (i as f64) * 2.0 * PI / (Self::SEGMENTS as f64);
            let idx = (i * data.len() / Self::SEGMENTS).min(data.len() - 1);
            let val = f64::from(data[idx]);
            let rad = base_r + val * scale * 0.5;
            let px = (cx + angle.cos() * rad) as i32;
            let py = (cy + angle.sin() * rad) as i32;
            if let Some(p) = prev {
                AvsDraw::line(frame, p, (px, py), style);
            } else {
                first = Some((px, py));
            }
            prev = Some((px, py));
        }
        if let (Some(p), Some(f)) = (prev, first) {
            AvsDraw::line(frame, p, f, style);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Star {
    x: f64,
    y: f64,
    z: f64,
    speed: f64,
}

/// `Render / Starfield` — 3D radial starfield with optional on-beat warp speed.
pub struct StarfieldRenderer {
    enabled: bool,
    colour: u32,
    blend: Option<AvsBlendMode>,
    max_stars: usize,
    warp_speed: f64,
    on_beat: bool,
    beat_speed: f64,
    beat_dur: i32,
    current_speed: f64,
    stars: Vec<Star>,
    rng: AvsRng,
    initialized: bool,
}

impl StarfieldRenderer {
    /// Parses a `Starfield` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(1) != 0;
        let colour = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        let blend = pair_blend(&mut reader, 0);
        let warp_speed = f64::from(reader.float_or(6.0)).clamp(0.1, 50.0);
        let max_stars = reader.int32_or(350).clamp(1, 4095) as usize;
        let on_beat = reader.int32_or(0) != 0;
        let beat_speed = f64::from(reader.float_or(4.0)).clamp(0.1, 50.0);
        let beat_dur = reader.int32_or(15).clamp(1, 100);
        Self {
            enabled,
            colour,
            blend,
            max_stars,
            warp_speed,
            on_beat,
            beat_speed,
            beat_dur,
            current_speed: warp_speed,
            stars: Vec::new(),
            rng: AvsRng::new(0x57A8_F1E1),
            initialized: false,
        }
    }

    fn respawn(&mut self, w: f64, h: f64) -> Star {
        let x = (self.rng.next_f64() - 0.5) * w;
        let y = (self.rng.next_f64() - 0.5) * h;
        let z = self.rng.next_f64() * 255.0 + 1.0;
        let speed = (self.rng.next_f64() * 0.9) + 0.1;
        Star { x, y, z, speed }
    }
}

impl AvsComponentRenderer for StarfieldRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        if !self.initialized {
            self.initialized = true;
            self.stars = (0..self.max_stars).map(|_| self.respawn(w, h)).collect();
        }
        if self.on_beat && state.beat {
            self.current_speed = self.beat_speed;
        } else {
            let diff = self.warp_speed - self.current_speed;
            self.current_speed += diff / f64::from(self.beat_dur);
        }
        let mode = self.blend.unwrap_or_else(|| state.render_blend());
        let adjust = state.render_adjust();
        let cr = red_of(self.colour);
        let cg = green_of(self.colour);
        let cb = blue_of(self.colour);

        for i in 0..self.stars.len() {
            let mut star = self.stars[i];
            star.z -= self.current_speed * star.speed;
            if star.z <= 1.0 {
                star = self.respawn(w, h);
                star.z = 255.0;
            }
            let sx = (star.x * 256.0 / star.z + w * 0.5) as i32;
            let sy = (star.y * 256.0 / star.z + h * 0.5) as i32;
            if sx < 0 || sx >= frame.width() as i32 || sy < 0 || sy >= frame.height() as i32 {
                star = self.respawn(w, h);
                star.z = 255.0;
            } else {
                let c = (255 - star.z as i32).clamp(0, 255);
                let px = pixel_of(cr * c / 255, cg * c / 255, cb * c / 255);
                AvsDraw::dot(frame, sx, sy, px, mode, adjust);
            }
            self.stars[i] = star;
        }
    }
}

/// `Render / Bass Spin` — left and right bass-driven spinning lines or filled triangles.
pub struct BassSpinRenderer {
    enabled: i32,
    colours: [u32; 2],
    mode: i32,
    last_a: [f64; 2],
    r_v: [f64; 2],
    v: [f64; 2],
    dir: [f64; 2],
    lx: [[i32; 2]; 2],
    ly: [[i32; 2]; 2],
}

impl BassSpinRenderer {
    /// Parses a `Bass Spin` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let enabled = reader.int32_or(3);
        let c0 = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        let c1 = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        let mode = reader.int32_or(1);
        Self {
            enabled,
            colours: [c0, c1],
            mode,
            last_a: [0.0; 2],
            r_v: [PI, 0.0],
            v: [0.0; 2],
            dir: [-1.0, 1.0],
            lx: [[0; 2]; 2],
            ly: [[0; 2]; 2],
        }
    }

    fn fill_triangle(
        frame: &mut AvsFrame,
        pts: [(i32, i32); 3],
        colour: u32,
        mode: AvsBlendMode,
        adjust: i32,
    ) {
        let mut sorted = pts;
        sorted.sort_by_key(|p| p.1);
        let (p0, p1, p2) = (sorted[0], sorted[1], sorted[2]);
        let total_h = p2.1 - p0.1;
        if total_h == 0 {
            return;
        }
        let w = frame.width() as i32;
        let h = frame.height() as i32;
        let y_start = p0.1.max(0);
        let y_end = p2.1.min(h - 1);
        for y in y_start..=y_end {
            let second_half = y > p1.1 || p1.1 == p0.1;
            let seg_h = if second_half {
                p2.1 - p1.1
            } else {
                p1.1 - p0.1
            };
            if seg_h == 0 {
                continue;
            }
            let alpha = f64::from(y - p0.1) / f64::from(total_h);
            let beta = f64::from(y - if second_half { p1.1 } else { p0.1 }) / f64::from(seg_h);
            let mut xa = p0.0 + ((f64::from(p2.0 - p0.0)) * alpha) as i32;
            let mut xb = if second_half {
                p1.0 + ((f64::from(p2.0 - p1.0)) * beta) as i32
            } else {
                p0.0 + ((f64::from(p1.0 - p0.0)) * beta) as i32
            };
            if xa > xb {
                std::mem::swap(&mut xa, &mut xb);
            }
            let x0 = xa.max(0);
            let x1 = xb.min(w - 1);
            for x in x0..=x1 {
                AvsDraw::dot(frame, x, y, colour, mode, adjust);
            }
        }
    }
}

impl AvsComponentRenderer for BassSpinRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as i32;
        let h = frame.height() as i32;
        let ss = (h / 2).min((w * 3) / 8);
        let blend = state.render_blend();
        let adjust = state.render_adjust();
        let line_size = state.line_size();

        for ch in 0..2 {
            if (self.enabled & (1 << ch)) == 0 {
                continue;
            }
            let spec = audio.spectrum();
            let mut bass = 0.0_f64;
            for &s in spec.iter().take(44) {
                bass += f64::from(s) * 255.0;
            }
            let oc6 = bass;
            let s = ((bass - self.last_a[ch]).max(0.0)) / 512.0;
            self.last_a[ch] = oc6;
            self.v[ch] = 0.7 * self.v[ch].max(s * 3.0) + 0.3 * s;
            let d = (self.v[ch] * 3.0).clamp(0.0, 1.0);
            self.r_v[ch] += PI / 6.0 * d * self.dir[ch];
            if self.v[ch] > 1.0 {
                self.dir[ch] = -self.dir[ch];
            }

            let xp = if ch == 0 {
                w / 2 - ss / 2
            } else {
                w / 2 + ss / 2
            };
            let yp = h / 2;
            let len = f64::from(ss) * (0.2 + 0.8 * d);
            let dx = (self.r_v[ch].cos() * len) as i32;
            let dy = (self.r_v[ch].sin() * len) as i32;

            let colour = self.colours[ch];
            if self.mode == 0 {
                let style = LineStyle {
                    colour,
                    thickness: line_size,
                    mode: blend,
                    adjust,
                };
                AvsDraw::line(frame, (xp - dx, yp - dy), (xp + dx, yp + dy), style);
            } else {
                let p_cur = (xp + dx, yp + dy);
                let p_opp = (xp - dx, yp - dy);
                let prev0 = (self.lx[0][ch], self.ly[0][ch]);
                let prev1 = (self.lx[1][ch], self.ly[1][ch]);
                if prev0 != (0, 0) || prev1 != (0, 0) {
                    Self::fill_triangle(frame, [(xp, yp), p_cur, prev0], colour, blend, adjust);
                    Self::fill_triangle(frame, [(xp, yp), p_opp, prev1], colour, blend, adjust);
                }
                self.lx[0][ch] = p_cur.0;
                self.ly[0][ch] = p_cur.1;
                self.lx[1][ch] = p_opp.0;
                self.ly[1][ch] = p_opp.1;
            }
        }
    }
}

/// `Render / Oscilloscope Star` — 5-arm rotating oscilloscope star.
pub struct OscilloscopeStarRenderer {
    effect: i32,
    colours: ColourCycle,
    size: i32,
    rot: i32,
    angle: f64,
}

impl OscilloscopeStarRenderer {
    /// Parses an `Oscilloscope Star` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let effect = reader.int32_or(0);
        let colours = ColourCycle::new(colour_list_or(&mut reader, 1));
        let size = reader.int32_or(8).clamp(1, 32);
        let rot = reader.int32_or(3);
        Self {
            effect,
            colours,
            size,
            rot,
            angle: 0.0,
        }
    }
}

impl AvsComponentRenderer for OscilloscopeStarRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        let colour = self.colours.next();
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        let pos = (self.effect >> 4) & 3;
        let cx = match pos {
            0 => w * 0.25,
            1 => w * 0.75,
            _ => w * 0.5,
        };
        let cy = h * 0.5;
        let wave = audio.waveform();
        if wave.is_empty() {
            return;
        }
        let arm_len = w.min(h) * f64::from(self.size) / 32.0;

        for arm in 0..5 {
            let a = self.angle + (arm as f64) * 2.0 * PI / 5.0;
            let (sin_a, cos_a) = a.sin_cos();
            let mut prev = (cx as i32, cy as i32);
            for s in 0..64 {
                let idx = (s * wave.len() / 64).min(wave.len() - 1);
                let amp = f64::from(wave[idx]) * arm_len * 0.5;
                let dist = (s as f64 + 1.0) / 64.0 * arm_len;
                let px = (cx + cos_a * dist - sin_a * amp) as i32;
                let py = (cy + sin_a * dist + cos_a * amp) as i32;
                AvsDraw::line(frame, prev, (px, py), style);
                prev = (px, py);
            }
        }
        self.angle += f64::from(self.rot) / 100.0;
    }
}

/// `Render / Rotating Stars` — two counter-rotating 5-point stars sized by stereo channels.
pub struct RotatingStarsRenderer {
    colours: ColourCycle,
    angle: f64,
}

impl RotatingStarsRenderer {
    /// Parses a `Rotating Stars` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let colours = ColourCycle::new(colour_list_or(&mut reader, 1));
        Self {
            colours,
            angle: 0.0,
        }
    }
}

impl AvsComponentRenderer for RotatingStarsRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        let colour = self.colours.next();
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        let x_scale = w * 0.25;
        let y_scale = h * 0.25;

        for ch in 0..2 {
            let spec = audio.spectrum();
            let peak = spec.iter().take(64).copied().fold(0.0_f32, f32::max);
            let r = (f64::from(peak) * w.min(h) * 0.25).max(3.0);
            let cx = w * 0.5 + self.angle.cos() * x_scale * if ch == 0 { 1.0 } else { -1.0 };
            let cy = h * 0.5 + self.angle.sin() * y_scale * if ch == 0 { 1.0 } else { -1.0 };
            let mut pts = [(0, 0); 5];
            for (k, pt) in pts.iter_mut().enumerate() {
                let a = self.angle * 2.0 + (k as f64) * 4.0 * PI / 5.0;
                *pt = ((cx + a.cos() * r) as i32, (cy + a.sin() * r) as i32);
            }
            for k in 0..5 {
                AvsDraw::line(frame, pts[k], pts[(k + 1) % 5], style);
            }
        }
        self.angle += 0.1;
    }
}

/// Shared 3D perspective camera helper for `Dot Fountain` and `Dot Plane`.
#[derive(Debug, Clone, Copy)]
pub struct DotCamera {
    /// Horizontal rotation in degrees.
    pub rotation: f64,
    /// Camera tilt angle in degrees.
    pub angle: f64,
}

impl DotCamera {
    /// Projects `(x, y, z)` into screen pixel coordinates, returning `None` if behind the camera.
    pub fn project(self, x: f64, y: f64, z: f64, w: f64, h: f64) -> Option<(i32, i32)> {
        let ry = self.rotation * PI / 180.0;
        let rx = self.angle * PI / 180.0;
        let (sy, cy) = ry.sin_cos();
        let (sx, cx) = rx.sin_cos();

        let x1 = x * cy - z * sy;
        let z1 = x * sy + z * cy;
        let y2 = y * cx - z1 * sx;
        let z2 = y * sx + z1 * cx + 400.0;
        if z2 <= 1.0 {
            return None;
        }
        let fov = w.min(h) * 1.1;
        let px = (w * 0.5 + x1 * fov / z2) as i32;
        let py = (h * 0.5 + y2 * fov / z2) as i32;
        Some((px, py))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct FountainPoint {
    r: f64,
    dr: f64,
    h: f64,
    dh: f64,
    ax: f64,
    ay: f64,
    colour: u32,
}

/// `Render / Dot Fountain` — 3D rotating fountain of audio-driven dots.
pub struct DotFountainRenderer {
    rot_vel: i32,
    colours: [u32; 5],
    angle: f64,
    rotation: f64,
    points: Vec<FountainPoint>,
}

impl DotFountainRenderer {
    const DIVISIONS: usize = 30;
    const RINGS: usize = 30;

    /// Parses a `Dot Fountain` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let rot_vel = reader.int32_or(16);
        let mut colours = [0xFFFF_FFFF; 5];
        for c in &mut colours {
            *c = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        }
        let angle = f64::from(reader.int32_or(-20));
        let rotation = f64::from(reader.int32_or(0));
        Self {
            rot_vel,
            colours,
            angle,
            rotation,
            points: vec![FountainPoint::default(); Self::DIVISIONS * Self::RINGS],
        }
    }

    fn palette_colour(&self, t: f64) -> u32 {
        let scaled = t.clamp(0.0, 1.0) * 4.0;
        let idx = (scaled as usize).min(3);
        let frac = scaled - idx as f64;
        let c0 = self.colours[idx];
        let c1 = self.colours[idx + 1];
        let lerp = |a: i32, b: i32| a + ((f64::from(b - a)) * frac) as i32;
        pixel_of(
            lerp(red_of(c0), red_of(c1)),
            lerp(green_of(c0), green_of(c1)),
            lerp(blue_of(c0), blue_of(c1)),
        )
    }
}

impl AvsComponentRenderer for DotFountainRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        let mode = state.render_blend();
        let adjust = state.render_adjust();

        for ring in (1..Self::RINGS).rev() {
            for div in 0..Self::DIVISIONS {
                let mut p = self.points[(ring - 1) * Self::DIVISIONS + div];
                p.r += p.dr;
                p.h += p.dh;
                p.dh += 0.05;
                self.points[ring * Self::DIVISIONS + div] = p;
            }
        }
        let spec = audio.spectrum();
        for div in 0..Self::DIVISIONS {
            let idx = (div * AVS_SAMPLES / Self::DIVISIONS).min(spec.len().saturating_sub(1));
            let amp = spec.get(idx).copied().map_or(0.0, f64::from);
            let a = (div as f64) * 2.0 * PI / (Self::DIVISIONS as f64);
            self.points[div] = FountainPoint {
                r: 0.0,
                dr: 1.5 + amp * 3.0,
                h: 50.0,
                dh: -(1.0 + amp * 8.0),
                ax: a.cos(),
                ay: a.sin(),
                colour: self.palette_colour(amp),
            };
        }

        let camera = DotCamera {
            rotation: self.rotation,
            angle: self.angle,
        };
        for p in &self.points {
            let x = p.ax * p.r;
            let z = p.ay * p.r;
            let y = p.h;
            if let Some((px, py)) = camera.project(x, y, z, w, h) {
                AvsDraw::dot(frame, px, py, p.colour, mode, adjust);
            }
        }
        self.rotation += f64::from(self.rot_vel) / 5.0;
    }
}

/// `Render / Dot Plane` — 3D rotating grid displaced vertically by audio spectrum.
pub struct DotPlaneRenderer {
    rot_vel: i32,
    colours: [u32; 5],
    angle: f64,
    rotation: f64,
    heights: Vec<f64>,
    velocities: Vec<f64>,
}

impl DotPlaneRenderer {
    const GRID: usize = 24;

    /// Parses a `Dot Plane` binary body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let rot_vel = reader.int32_or(16);
        let mut colours = [0xFFFF_FFFF; 5];
        for c in &mut colours {
            *c = AvsFrame::from_config(reader.int32_or(0x00FF_FFFF) as u32);
        }
        let angle = f64::from(reader.int32_or(-20));
        let rotation = f64::from(reader.int32_or(0));
        Self {
            rot_vel,
            colours,
            angle,
            rotation,
            heights: vec![0.0; Self::GRID * Self::GRID],
            velocities: vec![0.0; Self::GRID * Self::GRID],
        }
    }

    fn palette_colour(&self, t: f64) -> u32 {
        let scaled = t.clamp(0.0, 1.0) * 4.0;
        let idx = (scaled as usize).min(3);
        let frac = scaled - idx as f64;
        let c0 = self.colours[idx];
        let c1 = self.colours[idx + 1];
        let lerp = |a: i32, b: i32| a + ((f64::from(b - a)) * frac) as i32;
        pixel_of(
            lerp(red_of(c0), red_of(c1)),
            lerp(green_of(c0), green_of(c1)),
            lerp(blue_of(c0), blue_of(c1)),
        )
    }
}

impl AvsComponentRenderer for DotPlaneRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width() as f64;
        let h = frame.height() as f64;
        let mode = state.render_blend();
        let adjust = state.render_adjust();
        let n = Self::GRID;

        for row in (1..n).rev() {
            for col in 0..n {
                let dst = row * n + col;
                let src = (row - 1) * n + col;
                let mut ht = self.heights[src] + self.velocities[src];
                let mut vel = self.velocities[src] - 0.15;
                if ht < 0.0 {
                    ht = 0.0;
                    vel = 0.0;
                }
                self.heights[dst] = ht;
                self.velocities[dst] = vel;
            }
        }
        let spec = audio.spectrum();
        for col in 0..n {
            let idx = (col * AVS_SAMPLES / n).min(spec.len().saturating_sub(1));
            let amp = spec.get(idx).copied().map_or(0.0, f64::from);
            self.heights[col] = amp * 80.0;
            self.velocities[col] = amp * 4.0;
        }

        let camera = DotCamera {
            rotation: self.rotation,
            angle: self.angle,
        };
        let half = (n as f64 - 1.0) * 0.5;
        let step = 12.0;
        for row in 0..n {
            for col in 0..n {
                let ht = self.heights[row * n + col];
                let x = (col as f64 - half) * step;
                let z = (row as f64 - half) * step;
                let y = 40.0 - ht;
                if let Some((px, py)) = camera.project(x, y, z, w, h) {
                    let colour = self.palette_colour(ht / 80.0);
                    AvsDraw::dot(frame, px, py, colour, mode, adjust);
                }
            }
        }
        self.rotation += f64::from(self.rot_vel) / 5.0;
    }
}

/// Shared per-frame z-buffer for `Triangle` components in a preset.
#[derive(Debug, Default)]
pub struct TriangleDepth {
    width: usize,
    height: usize,
    frame_number: u64,
    depths: Vec<f32>,
}

impl TriangleDepth {
    /// Ensures the depth buffer matches `width x height` and resets it on a new frame.
    pub fn prepare(&mut self, width: usize, height: usize, frame_number: u64) {
        let len = width * height;
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.depths.resize(len, f32::NEG_INFINITY);
            self.depths.fill(f32::NEG_INFINITY);
            self.frame_number = frame_number;
        } else if self.frame_number != frame_number {
            self.depths.fill(f32::NEG_INFINITY);
            self.frame_number = frame_number;
        }
    }

    /// Tests and updates depth at `(x, y)` (larger `z` is closer, matching AVS's Triangle APE).
    #[inline]
    pub fn test_and_set(&mut self, x: usize, y: usize, z: f32) -> bool {
        let idx = y * self.width + x;
        if z >= self.depths[idx] {
            self.depths[idx] = z;
            true
        } else {
            false
        }
    }
}

/// `Render / Triangle` (APE) — EEL-scripted flat-shaded triangles with optional z-buffer.
pub struct TriangleRenderer {
    eel: Eel,
    v_n: EelVar,
    v_i: EelVar,
    v_b: EelVar,
    v_w: EelVar,
    v_h: EelVar,
    v_x1: EelVar,
    v_y1: EelVar,
    v_z1: EelVar,
    v_x2: EelVar,
    v_y2: EelVar,
    v_z2: EelVar,
    v_x3: EelVar,
    v_y3: EelVar,
    v_z3: EelVar,
    v_red: EelVar,
    v_green: EelVar,
    v_blue: EelVar,
    v_skip: EelVar,
    v_zb: EelVar,
    init_code: Option<EelCode>,
    per_frame_code: Option<EelCode>,
    on_beat_code: Option<EelCode>,
    per_point_code: Option<EelCode>,
    errors: Vec<String>,
    initialized: bool,
}

impl TriangleRenderer {
    const MAX_TRIANGLES: usize = 4096;

    /// Parses a `Triangle` APE binary body.
    pub fn read(body: &[u8], scope: &EelScope) -> Self {
        let mut reader = BodyReader::new(body);
        let init = reader.c_string();
        let per_frame = reader.c_string();
        let on_beat = reader.c_string();
        let per_point = reader.c_string();
        Self::new(
            &init,
            &per_frame,
            &on_beat,
            &per_point,
            Eel::in_scope(scope),
        )
    }

    /// Creates a `TriangleRenderer` from four ns-eel code sections.
    pub fn new(init: &str, per_frame: &str, on_beat: &str, per_point: &str, mut eel: Eel) -> Self {
        let v_n = eel.variable("n");
        let v_i = eel.variable("i");
        let v_b = eel.variable("b");
        let v_w = eel.variable("w");
        let v_h = eel.variable("h");
        let v_x1 = eel.variable("x1");
        let v_y1 = eel.variable("y1");
        let v_z1 = eel.variable("z1");
        let v_x2 = eel.variable("x2");
        let v_y2 = eel.variable("y2");
        let v_z2 = eel.variable("z2");
        let v_x3 = eel.variable("x3");
        let v_y3 = eel.variable("y3");
        let v_z3 = eel.variable("z3");
        let v_red = eel.variable("red");
        let v_green = eel.variable("green");
        let v_blue = eel.variable("blue");
        let v_skip = eel.variable("skip");
        let v_zb = eel.variable("zb");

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
        let per_point_code = compile("per point", per_point);

        Self {
            eel,
            v_n,
            v_i,
            v_b,
            v_w,
            v_h,
            v_x1,
            v_y1,
            v_z1,
            v_x2,
            v_y2,
            v_z2,
            v_x3,
            v_y3,
            v_z3,
            v_red,
            v_green,
            v_blue,
            v_skip,
            v_zb,
            init_code,
            per_frame_code,
            on_beat_code,
            per_point_code,
            errors,
            initialized: false,
        }
    }

    fn rasterize(
        frame: &mut AvsFrame,
        depth: &mut TriangleDepth,
        use_zb: bool,
        pts: [(i32, i32, f32); 3],
        colour: u32,
        mode: AvsBlendMode,
        adjust: i32,
    ) {
        let mut s = pts;
        s.sort_by_key(|p| p.1);
        let (p0, p1, p2) = (s[0], s[1], s[2]);
        let total_h = p2.1 - p0.1;
        if total_h == 0 {
            return;
        }
        let w = frame.width() as i32;
        let h = frame.height() as i32;
        let y0 = p0.1.max(0);
        let y1 = p2.1.min(h - 1);
        for y in y0..=y1 {
            let second = y > p1.1 || p1.1 == p0.1;
            let seg_h = if second { p2.1 - p1.1 } else { p1.1 - p0.1 };
            if seg_h == 0 {
                continue;
            }
            let alpha = (y - p0.1) as f32 / total_h as f32;
            let beta = (y - if second { p1.1 } else { p0.1 }) as f32 / seg_h as f32;
            let mut xa = p0.0 + ((p2.0 - p0.0) as f32 * alpha) as i32;
            let mut za = p0.2 + (p2.2 - p0.2) * alpha;
            let (mut xb, mut zb) = if second {
                (
                    p1.0 + ((p2.0 - p1.0) as f32 * beta) as i32,
                    p1.2 + (p2.2 - p1.2) * beta,
                )
            } else {
                (
                    p0.0 + ((p1.0 - p0.0) as f32 * beta) as i32,
                    p0.2 + (p1.2 - p0.2) * beta,
                )
            };
            if xa > xb {
                std::mem::swap(&mut xa, &mut xb);
                std::mem::swap(&mut za, &mut zb);
            }
            let span = (xb - xa).max(1) as f32;
            let xs = xa.max(0);
            let xe = xb.min(w - 1);
            for x in xs..=xe {
                let t = (x - xa) as f32 / span;
                let z = za + (zb - za) * t;
                if !use_zb || depth.test_and_set(x as usize, y as usize, z) {
                    let out = if mode == AvsBlendMode::Replace {
                        colour
                    } else {
                        AvsBlend::pixel(mode, colour, frame.get(x as usize, y as usize), adjust)
                    };
                    frame.set(x as usize, y as usize, out);
                }
            }
        }
    }
}

impl AvsComponentRenderer for TriangleRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let w = frame.width();
        let h = frame.height();
        let wf = w as f64;
        let hf = h as f64;
        Eel::hear(audio);

        self.eel.set(self.v_w, wf);
        self.eel.set(self.v_h, hf);
        self.eel.set(self.v_b, if state.beat { 1.0 } else { 0.0 });
        if !self.initialized {
            self.initialized = true;
            self.eel.set(self.v_n, 1.0);
            self.eel.set(self.v_red, 1.0);
            self.eel.set(self.v_green, 1.0);
            self.eel.set(self.v_blue, 1.0);
            self.eel.set(self.v_zb, 0.0);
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

        let count = (self.eel.get(self.v_n) as usize).min(Self::MAX_TRIANGLES);
        let use_zb = self.eel.get(self.v_zb) > 0.5;
        if use_zb {
            state.triangle_depth.prepare(w, h, state.frame_number());
        }
        let mode = state.render_blend();
        let adjust = state.render_adjust();
        let denom = count.saturating_sub(1).max(1) as f64;

        for idx in 0..count {
            self.eel.set(self.v_i, (idx as f64) / denom);
            self.eel.set(self.v_skip, 0.0);
            if let Some(code) = self.per_point_code {
                self.eel.run(code);
            }
            if self.eel.get(self.v_skip) > 0.5 {
                continue;
            }
            let to_x = |v: f64| (f64::midpoint(v, 1.0) * wf) as i32;
            let to_y = |v: f64| (f64::midpoint(v, 1.0) * hf) as i32;
            let pts = [
                (
                    to_x(self.eel.get(self.v_x1)),
                    to_y(self.eel.get(self.v_y1)),
                    self.eel.get(self.v_z1) as f32,
                ),
                (
                    to_x(self.eel.get(self.v_x2)),
                    to_y(self.eel.get(self.v_y2)),
                    self.eel.get(self.v_z2) as f32,
                ),
                (
                    to_x(self.eel.get(self.v_x3)),
                    to_y(self.eel.get(self.v_y3)),
                    self.eel.get(self.v_z3) as f32,
                ),
            ];
            let r = (self.eel.get(self.v_red).clamp(0.0, 1.0) * 255.0) as i32;
            let g = (self.eel.get(self.v_green).clamp(0.0, 1.0) * 255.0) as i32;
            let b = (self.eel.get(self.v_blue).clamp(0.0, 1.0) * 255.0) as i32;
            let colour = OPAQUE | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            Self::rasterize(
                frame,
                &mut state.triangle_depth,
                use_zb,
                pts,
                colour,
                mode,
                adjust,
            );
        }
    }

    fn errors(&self) -> &[String] {
        &self.errors
    }
}
