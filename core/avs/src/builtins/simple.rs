// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS's fixed oscilloscope and spectrum analyzer (`Simple`, `e_simple.cpp`).

use crate::audio::{AvsAudioFrame, AvsAudioSource};
use crate::draw::{AvsDraw, LineStyle};
use crate::fields::{colour_list_or, ColourCycle};
use crate::frame::AvsFrame;
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

const DEFAULT_EFFECT: i32 = (2 << 2) | (2 << 4);
const DOTS_BIT: i32 = 1 << 6;
const WAVEFORM_BIT: i32 = 2;

/// Unsigned byte view over a waveform sample (`fa_data[i] ^ 128`, silence at `128`).
#[inline]
pub(crate) fn wave_byte(audio: &AvsAudioFrame, index: usize) -> i32 {
    let samples = audio.waveform();
    if samples.is_empty() {
        return 128;
    }
    let s = samples[index.min(samples.len() - 1)];
    (((s * 128.0) as i32) + 128).clamp(0, 255)
}

/// Unsigned byte view over a spectrum magnitude (`0..=255`).
#[inline]
pub(crate) fn spec_byte(audio: &AvsAudioFrame, index: usize) -> i32 {
    let samples = audio.spectrum();
    if samples.is_empty() {
        return 0;
    }
    let s = samples[index.min(samples.len() - 1)];
    ((s * 255.0) as i32).clamp(0, 255)
}

/// Screen placement of fixed Render components (`Simple`, `Ring`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsPosition {
    /// Upper half / top edge.
    Top,
    /// Lower half / bottom edge.
    Bottom,
    /// Centered vertically / horizontally.
    Center,
    /// Left half.
    Left,
    /// Right half.
    Right,
}

/// Stroke style for [`SimpleRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsRenderType {
    /// Unblended single pixels per column.
    Dots,
    /// Connected polyline through [`AvsDraw::line`].
    Lines,
    /// Filled vertical bars from baseline through [`AvsDraw::line`].
    Solid,
}

/// AVS's fixed scope and spectrum analyzer (`Simple`, `e_simple.cpp`).
#[derive(Debug, Clone)]
pub struct SimpleRenderer {
    source: AvsAudioSource,
    render_type: AvsRenderType,
    position: AvsPosition,
    has_colours: bool,
    cycle: ColourCycle,
}

impl SimpleRenderer {
    const POSITIONS: [AvsPosition; 3] =
        [AvsPosition::Top, AvsPosition::Bottom, AvsPosition::Center];

    /// Creates a `Simple` renderer.
    pub fn new(
        source: AvsAudioSource,
        render_type: AvsRenderType,
        position: AvsPosition,
        colours: Vec<u32>,
    ) -> Self {
        Self {
            source,
            render_type,
            position,
            has_colours: !colours.is_empty(),
            cycle: ColourCycle::new(colours),
        }
    }

    /// Decodes a `Simple` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let effect = reader.int32_or(DEFAULT_EFFECT);
        let colours = colour_list_or(&mut reader, 0);

        let dots = (effect & DOTS_BIT) != 0;
        let source = if dots {
            if (effect & WAVEFORM_BIT) != 0 {
                AvsAudioSource::Waveform
            } else {
                AvsAudioSource::Spectrum
            }
        } else if (effect & 3) >= 2 {
            AvsAudioSource::Waveform
        } else {
            AvsAudioSource::Spectrum
        };

        let render_type = if dots {
            AvsRenderType::Dots
        } else if (effect & 3) == 1 || (effect & 3) == 2 {
            AvsRenderType::Lines
        } else {
            AvsRenderType::Solid
        };

        let pos_idx = ((effect >> 4) & 3) as usize;
        let position = Self::POSITIONS
            .get(pos_idx)
            .copied()
            .unwrap_or(AvsPosition::Center);
        Self::new(source, render_type, position, colours)
    }

    #[inline]
    fn band_top(y_pos: i32, h: i32) -> i32 {
        if y_pos == 2 {
            h / 4
        } else {
            y_pos * h / 2
        }
    }

    fn dot_scope(frame: &mut AvsFrame, audio: &AvsAudioFrame, colour: u32, y_pos: i32) {
        let w = frame.width();
        let h = frame.height() as i32;
        let yh = Self::band_top(y_pos, h);
        let yscale = f64::from(h) / 2.0 / 256.0;
        let xscale = 288.0 / (w as f64);
        for x in 0..w {
            let r = (x as f64) * xscale;
            let i = r as usize;
            let s1 = r - (i as f64);
            let yr = f64::from(wave_byte(audio, i)) * (1.0 - s1)
                + f64::from(wave_byte(audio, i + 1)) * s1;
            let y = yh + (yr * yscale) as i32;
            if y >= 0 && y < h {
                frame.set(x, y as usize, colour);
            }
        }
    }

    fn dot_analyzer(frame: &mut AvsFrame, audio: &AvsAudioFrame, colour: u32, y_pos: i32) {
        let w = frame.width();
        let h = frame.height() as i32;
        let mut h2 = h / 2;
        let mut ys = f64::from(h) / 2.0 / 256.0;
        let xs = 200.0 / (w as f64);
        let mut adj = 1;
        if y_pos != 1 {
            ys = -ys;
            adj = 0;
        }
        if y_pos == 2 {
            h2 -= (ys * 256.0 / 2.0) as i32;
        }
        for x in 0..w {
            let r = (x as f64) * xs;
            let i = r as usize;
            let s1 = r - (i as f64);
            let yr = f64::from(spec_byte(audio, i)) * (1.0 - s1)
                + f64::from(spec_byte(audio, i + 1)) * s1;
            let y = h2 + adj + (yr * ys - 1.0) as i32;
            if y >= 0 && y < h {
                frame.set(x, y as usize, colour);
            }
        }
    }

    fn line_scope(
        frame: &mut AvsFrame,
        audio: &AvsAudioFrame,
        state: &AvsRenderState,
        colour: u32,
        y_pos: i32,
    ) {
        let h = frame.height() as i32;
        let yh = Self::band_top(y_pos, h);
        let yscale = f64::from(h) / 2.0 / 256.0;
        let xs = (frame.width() as f64) / 288.0;
        let mut lx = 0;
        let mut ly = yh + (f64::from(wave_byte(audio, 0)) * yscale) as i32;
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        for x in 1..288 {
            let ox = ((x as f64) * xs) as i32;
            let oy = yh + (f64::from(wave_byte(audio, x)) * yscale) as i32;
            AvsDraw::line(frame, (lx, ly), (ox, oy), style);
            lx = ox;
            ly = oy;
        }
    }

    fn line_analyzer(
        frame: &mut AvsFrame,
        audio: &AvsAudioFrame,
        state: &AvsRenderState,
        colour: u32,
        y_pos: i32,
    ) {
        let h = frame.height() as i32;
        let mut h2 = h / 2;
        let xs = (frame.width() as f64) / 200.0;
        let mut ys = f64::from(h) / 2.0 / 256.0;
        if y_pos != 1 {
            ys = -ys;
        }
        if y_pos == 2 {
            h2 -= (ys * 256.0 / 2.0) as i32;
        }
        let mut lx = 0;
        let mut ly = h2 + (f64::from(spec_byte(audio, 0)) * ys) as i32;
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        for x in 1..200 {
            let ox = ((x as f64) * xs) as i32;
            let oy = h2 + (f64::from(spec_byte(audio, x)) * ys) as i32;
            AvsDraw::line(frame, (lx, ly), (ox, oy), style);
            lx = ox;
            ly = oy;
        }
    }

    fn solid_scope(
        frame: &mut AvsFrame,
        audio: &AvsAudioFrame,
        state: &AvsRenderState,
        colour: u32,
        y_pos: i32,
    ) {
        let w = frame.width();
        let h = frame.height() as i32;
        let yh = Self::band_top(y_pos, h);
        let yscale = f64::from(h) / 2.0 / 256.0;
        let xscale = 288.0 / (w as f64);
        let base = yh + (yscale * 128.0) as i32;
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        for x in 0..w {
            let r = (x as f64) * xscale;
            let i = r as usize;
            let s1 = r - (i as f64);
            let yr = f64::from(wave_byte(audio, i)) * (1.0 - s1)
                + f64::from(wave_byte(audio, i + 1)) * s1;
            let bottom = yh + (yr * yscale) as i32;
            let xi = x as i32;
            AvsDraw::line(frame, (xi, base - 1), (xi, bottom), style);
        }
    }

    fn solid_analyzer(
        frame: &mut AvsFrame,
        audio: &AvsAudioFrame,
        state: &AvsRenderState,
        colour: u32,
        y_pos: i32,
    ) {
        let w = frame.width();
        let h = frame.height() as i32;
        let mut h2 = h / 2;
        let mut ys = f64::from(h) / 2.0 / 256.0;
        let xs = 200.0 / (w as f64);
        let mut adj = 1;
        if y_pos != 1 {
            ys = -ys;
            adj = 0;
        }
        if y_pos == 2 {
            h2 -= (ys * 256.0 / 2.0) as i32;
        }
        let style = LineStyle {
            colour,
            thickness: state.line_size(),
            mode: state.render_blend(),
            adjust: state.render_adjust(),
        };
        for x in 0..w {
            let r = (x as f64) * xs;
            let i = r as usize;
            let s1 = r - (i as f64);
            let yr = f64::from(spec_byte(audio, i)) * (1.0 - s1)
                + f64::from(spec_byte(audio, i + 1)) * s1;
            let top = h2 + adj + (yr * ys - 1.0) as i32;
            let xi = x as i32;
            AvsDraw::line(frame, (xi, h2 - adj), (xi, top), style);
        }
    }
}

impl AvsComponentRenderer for SimpleRenderer {
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        if !self.has_colours {
            return;
        }
        let colour = self.cycle.next();
        let y_pos = match self.position {
            AvsPosition::Top => 0,
            AvsPosition::Bottom => 1,
            AvsPosition::Center | AvsPosition::Left | AvsPosition::Right => 2,
        };
        let is_wave = self.source == AvsAudioSource::Waveform;
        match self.render_type {
            AvsRenderType::Dots => {
                if is_wave {
                    Self::dot_scope(frame, audio, colour, y_pos);
                } else {
                    Self::dot_analyzer(frame, audio, colour, y_pos);
                }
            }
            AvsRenderType::Lines => {
                if is_wave {
                    Self::line_scope(frame, audio, state, colour, y_pos);
                } else {
                    Self::line_analyzer(frame, audio, state, colour, y_pos);
                }
            }
            AvsRenderType::Solid => {
                if is_wave {
                    Self::solid_scope(frame, audio, state, colour, y_pos);
                } else {
                    Self::solid_analyzer(frame, audio, state, colour, y_pos);
                }
            }
        }
    }
}
