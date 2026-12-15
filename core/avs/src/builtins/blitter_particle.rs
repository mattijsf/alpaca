// SPDX-License-Identifier: GPL-3.0-or-later

//! Feedback zoom (`Blitter Feedback`, `e_blitterfeedback.cpp`) and spring-driven disc particle
//! (`Moving Particle`, `e_movingparticle.cpp`).

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::draw::AvsDraw;
use crate::fields::short_blend_or_default;
use crate::frame::AvsFrame;
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::rng::AvsRng;

/// Fixed-point feedback zoom in/out (`e_blitterfeedback.cpp`).
#[derive(Debug, Clone)]
pub struct BlitterFeedbackRenderer {
    zoom: i32,
    beat_zoom: i32,
    on_beat: bool,
    blend: AvsBlendMode,
    bilinear: bool,
    current_zoom: i32,
    scratch: Option<AvsFrame>,
}

impl BlitterFeedbackRenderer {
    const IDENTITY: i32 = 32;
    const DECAY: i32 = 3;
    const FIXED_BITS: i32 = 16;
    const HALF_PIXEL: i32 = 32_768;
    const MAGNIFY_RANGE: i32 = 64;
    const SHRINK_ADJ: i32 = 7;
    const SHRINK_BIAS: i32 = (1 << Self::SHRINK_ADJ) - Self::IDENTITY;
    const ALIGN4: i32 = !3;
    const DEFAULT_ZOOM: i32 = 30;

    /// Creates a `Blitter Feedback` renderer (`32` is identity zoom, nearest-neighbor sampling).
    pub fn new(zoom: i32, beat_zoom: i32, on_beat: bool, blend: AvsBlendMode) -> Self {
        Self::with_bilinear(zoom, beat_zoom, on_beat, blend, false)
    }

    /// Creates a `Blitter Feedback` renderer with optional fixed-point `bilinear` sampling.
    pub fn with_bilinear(
        zoom: i32,
        beat_zoom: i32,
        on_beat: bool,
        blend: AvsBlendMode,
        bilinear: bool,
    ) -> Self {
        Self {
            zoom,
            beat_zoom,
            on_beat,
            blend,
            bilinear,
            current_zoom: zoom,
            scratch: None,
        }
    }

    /// Decodes a `Blitter Feedback` component body, preserving the trailing `bilinear` flag.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let zoom = reader.int32_or(Self::DEFAULT_ZOOM);
        let beat_zoom = reader.int32_or(Self::DEFAULT_ZOOM);
        let blend = if reader.int32_or(0) != 0 {
            AvsBlendMode::FiftyFifty
        } else {
            AvsBlendMode::Replace
        };
        let on_beat = reader.int32_or(0) != 0;
        let bilinear = reader.int32_or(0) != 0;
        Self::with_bilinear(zoom, beat_zoom, on_beat, blend, bilinear)
    }

    fn ensure_scratch(&mut self, frame: &AvsFrame) -> &mut AvsFrame {
        let needs_new = self
            .scratch
            .as_ref()
            .is_none_or(|existing| !existing.same_size_as(frame));
        if needs_new {
            self.scratch = Some(AvsFrame::new(frame.width(), frame.height()));
        }
        let scratch = self.scratch.as_mut().expect("scratch just initialized");
        scratch.copy_from(frame);
        scratch
    }

    fn blitter_normal(&mut self, frame: &mut AvsFrame, zoom: i32) {
        let w = frame.width();
        let h = frame.height();
        let wi = w as i32;
        let hi = h as i32;
        let blend = self.blend;
        let bilinear = self.bilinear;
        let source = self.ensure_scratch(frame);
        let src_px = source.pixels();
        let dst_px = frame.pixels_mut();

        let step = ((zoom + Self::IDENTITY) << Self::FIXED_BITS) / Self::MAGNIFY_RANGE;
        let start_x = ((wi << Self::FIXED_BITS) - step * wi) / 2;
        let mut sy = ((hi << Self::FIXED_BITS) - step * hi) / 2;
        let fifty = blend == AvsBlendMode::FiftyFifty;

        for y in 0..h {
            let mut sx = start_x;
            let row_sy = sy;
            let source_row = ((row_sy >> Self::FIXED_BITS).clamp(0, hi - 1) as usize) * w;
            sy += step;
            let dest_row = y * w;
            for x in 0..w {
                let pixel = if bilinear {
                    source.sample_bilinear_fixed(sx, row_sy, false)
                } else {
                    let col = (sx >> Self::FIXED_BITS).clamp(0, wi - 1) as usize;
                    src_px[source_row + col]
                };
                dst_px[dest_row + x] = if fifty {
                    AvsBlend::pixel(AvsBlendMode::FiftyFifty, pixel, src_px[dest_row + x], 255)
                } else {
                    pixel
                };
                sx += step;
            }
        }
    }

    fn blitter_out(&mut self, frame: &mut AvsFrame, zoom: i32) {
        let w = frame.width();
        let h = frame.height();
        let wi = w as i32;
        let hi = h as i32;
        let step = (zoom + Self::SHRINK_BIAS) << (Self::FIXED_BITS - Self::SHRINK_ADJ);
        if step <= 0 {
            return;
        }
        let x_len_i32 = ((wi << Self::FIXED_BITS) / step) & Self::ALIGN4;
        let y_len_i32 = (hi << Self::FIXED_BITS) / step;
        if x_len_i32 <= 0 || y_len_i32 <= 0 || x_len_i32 >= wi || y_len_i32 >= hi {
            return;
        }
        let x_len = x_len_i32 as usize;
        let y_len = y_len_i32 as usize;
        let start_x = (w - x_len) / 2;
        let start_y = (h - y_len) / 2;
        let blend = self.blend;
        let bilinear = self.bilinear;
        let source = self.ensure_scratch(frame);
        let src_px = source.pixels();
        let dst_px = frame.pixels_mut();
        let fifty = blend == AvsBlendMode::FiftyFifty;
        let mut sy = Self::HALF_PIXEL;

        for y in 0..y_len {
            let mut sx = Self::HALF_PIXEL;
            let row_sy = sy;
            let source_row = ((row_sy >> Self::FIXED_BITS).clamp(0, hi - 1) as usize) * w;
            sy += step;
            let dest_row = (start_y + y) * w + start_x;
            for x in 0..x_len {
                let pixel = if bilinear {
                    source.sample_bilinear_fixed(sx, row_sy, false)
                } else {
                    let col = (sx >> Self::FIXED_BITS).clamp(0, wi - 1) as usize;
                    src_px[source_row + col]
                };
                dst_px[dest_row + x] = if fifty {
                    AvsBlend::pixel(AvsBlendMode::FiftyFifty, pixel, src_px[dest_row + x], 255)
                } else {
                    pixel
                };
                sx += step;
            }
        }
    }
}

impl AvsComponentRenderer for BlitterFeedbackRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if state.beat && self.on_beat {
            self.current_zoom = self.beat_zoom;
        }
        let target = if self.zoom < self.beat_zoom {
            let t = self.current_zoom.max(self.zoom);
            self.current_zoom -= Self::DECAY;
            t
        } else {
            let t = self.current_zoom.min(self.zoom);
            self.current_zoom += Self::DECAY;
            t
        };
        let z = target.max(0);
        if z < Self::IDENTITY {
            self.blitter_normal(frame, z);
        } else if z > Self::IDENTITY {
            self.blitter_out(frame, z);
        }
    }
}

/// Damped spring-attracted filled disc particle (`e_movingparticle.cpp`).
#[derive(Debug, Clone)]
pub struct MovingParticleRenderer {
    enabled: bool,
    grow_on_beat: bool,
    colour: u32,
    distance: i32,
    size: i32,
    beat_size: i32,
    blend: Option<AvsBlendMode>,
    target: [f64; 2],
    velocity: [f64; 2],
    position: [f64; 2],
    cur_size: i32,
    rng: AvsRng,
}

impl MovingParticleRenderer {
    const ENABLED_BIT: i32 = 0x01;
    const ON_BEAT_BIT: i32 = 0x02;
    const SEED: u64 = 0x7061_7274;
    const WHITE: i32 = 0x00FF_FFFF;
    const DEFAULT_DISTANCE: i32 = 16;
    const DEFAULT_SIZE: i32 = 8;

    /// Creates a `Moving Particle` renderer (`blend == None` inherits the active render mode).
    pub fn new(
        enabled: bool,
        grow_on_beat: bool,
        colour: u32,
        distance: i32,
        size: i32,
        beat_size: i32,
        blend: Option<AvsBlendMode>,
    ) -> Self {
        Self {
            enabled,
            grow_on_beat,
            colour: AvsFrame::from_config(colour),
            distance,
            size,
            beat_size,
            blend,
            target: [0.0, 0.0],
            velocity: [-0.01551, 0.0],
            position: [-0.6, 0.3],
            cur_size: size,
            rng: AvsRng::new(Self::SEED),
        }
    }

    /// Decodes a `Moving Particle` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let flags = reader.int32_or(Self::ENABLED_BIT);
        let colour = AvsFrame::from_config(reader.int32_or(Self::WHITE) as u32);
        let distance = reader.int32_or(Self::DEFAULT_DISTANCE);
        let size = reader.int32_or(Self::DEFAULT_SIZE);
        let beat_size = reader.int32_or(Self::DEFAULT_SIZE);
        let blend = short_blend_or_default(reader.int32_or(1));
        Self::new(
            (flags & Self::ENABLED_BIT) != 0,
            (flags & Self::ON_BEAT_BIT) != 0,
            colour,
            distance,
            size,
            beat_size,
            blend,
        )
    }
}

impl AvsComponentRenderer for MovingParticleRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.enabled {
            return;
        }
        let w = frame.width() as i32;
        let h = frame.height() as i32;
        let ss = f64::from((h / 2).min(w * 3 / 8));

        if state.beat {
            self.target[0] = f64::from(self.rng.next_i32(33) - 16) / 48.0;
            self.target[1] = f64::from(self.rng.next_i32(33) - 16) / 48.0;
        }
        self.velocity[0] -= 0.004 * (self.position[0] - self.target[0]);
        self.velocity[1] -= 0.004 * (self.position[1] - self.target[1]);
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
        self.velocity[0] *= 0.991;
        self.velocity[1] *= 0.991;

        let scale = ss * (f64::from(self.distance) / 32.0);
        let xp = (self.position[0] * scale) as i32 + w / 2;
        let mut yp = (self.position[1] * scale) as i32 + h / 2;

        if state.beat && self.grow_on_beat {
            self.cur_size = self.beat_size;
        }
        let mut drawn = self.cur_size;
        self.cur_size = i32::midpoint(self.cur_size, self.size);
        let mode = self.blend.unwrap_or_else(|| state.render_blend());
        let adjust = state.render_adjust();

        if drawn <= 1 {
            AvsDraw::dot(frame, xp, yp, self.colour, mode, adjust);
            return;
        }
        drawn = drawn.min(128);

        let md = f64::from(drawn) * f64::from(drawn) * 0.25;
        yp -= drawn / 2;
        for y in 0..drawn {
            let row_y = yp + y;
            if row_y < 0 || row_y >= h {
                continue;
            }
            let yd = f64::from(y) - f64::from(drawn) * 0.5;
            let half = (md - yd * yd).max(0.0).sqrt();
            let xs = ((half + 0.99) as i32).max(1);
            let xe = (xp + xs).min(w);
            let mut x = (xp - xs).max(0);
            while x < xe {
                AvsDraw::dot(frame, x, row_y, self.colour, mode, adjust);
                x += 1;
            }
        }
    }
}
