// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS's fourteen blend modes and whole-frame / per-pixel blending arithmetic.
//!
//! Mode numbering is transcribed from `grandchild/AVS-File-Decoder` (MIT) and `vis_avs`
//! `e_effectlist.cpp`, `e_buffersave.cpp`, and `blend.h` (BSD 3-clause). Per-pixel math is
//! transcribed from `vis_avs` `blend.cpp` (BSD 3-clause; see `NOTICE.md`).

use crate::frame::{blue_of, green_of, red_of, AvsFrame, OPAQUE};

const CHANNELS: u32 = 0x00FF_FFFF;
const FULL: i32 = 255;

/// How an Effect List, Buffer Save, or Render component folds pixels into a destination frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsBlendMode {
    /// Keep destination unchanged; discard source.
    Ignore,
    /// Overwrite destination with source.
    Replace,
    /// Fast MMX half-sum `(s >> 1) + (d >> 1)` per channel.
    FiftyFifty,
    /// Brightest channel of source and destination.
    Maximum,
    /// Clamped sum `min(255, s + d)` per channel.
    Additive,
    /// `max(0, d - s)` per channel.
    SubDestSrc,
    /// `max(0, s - d)` per channel.
    SubSrcDest,
    /// Source on even rows, destination on odd rows.
    EveryOtherLine,
    /// Checkerboard: source owns `(0, 0)`, shifted by one column on odd rows.
    EveryOtherPixel,
    /// Bitwise XOR of RGB channels.
    Xor,
    /// `(s * d) / 255` per channel.
    Multiply,
    /// Darkest channel of source and destination.
    Minimum,
    /// Weighted blend `(s * adjust) / 255 + (d * (255 - adjust)) / 255`.
    Adjustable,
    /// Per-pixel adjustable blend weighted by a global buffer's brightest channel.
    Buffer,
}

impl AvsBlendMode {
    /// All 14 AVS blend modes in Effect List incoming order.
    pub const ALL: [Self; 14] = [
        Self::Ignore,
        Self::Replace,
        Self::FiftyFifty,
        Self::Maximum,
        Self::Additive,
        Self::SubDestSrc,
        Self::SubSrcDest,
        Self::EveryOtherLine,
        Self::EveryOtherPixel,
        Self::Xor,
        Self::Adjustable,
        Self::Multiply,
        Self::Buffer,
        Self::Minimum,
    ];

    const IN_LIST: [Self; 14] = Self::ALL;

    const BUFFER_LIST: [Self; 12] = [
        Self::Replace,
        Self::FiftyFifty,
        Self::Additive,
        Self::EveryOtherPixel,
        Self::SubDestSrc,
        Self::EveryOtherLine,
        Self::Xor,
        Self::Maximum,
        Self::Minimum,
        Self::SubSrcDest,
        Self::Multiply,
        Self::Adjustable,
    ];

    const RENDER_LIST: [Self; 10] = [
        Self::Replace,
        Self::Additive,
        Self::Maximum,
        Self::FiftyFifty,
        Self::SubDestSrc,
        Self::SubSrcDest,
        Self::Multiply,
        Self::Adjustable,
        Self::Xor,
        Self::Minimum,
    ];

    /// Decodes an Effect List incoming blend code (`e_effectlist.h` `LIST_BLEND_*`).
    pub fn incoming(code: i32) -> Self {
        usize::try_from(code)
            .ok()
            .and_then(|i| Self::IN_LIST.get(i).copied())
            .unwrap_or(Self::Ignore)
    }

    /// Decodes an Effect List outgoing blend code (`(code ^ 1)` into [`Self::incoming`]).
    pub fn outgoing(code: i32) -> Self {
        if code < 0 {
            return Self::Ignore;
        }
        Self::incoming(code ^ 1)
    }

    /// Encodes a mode into its Effect List incoming code (`0..14`).
    pub fn incoming_code(self) -> u8 {
        Self::IN_LIST.iter().position(|&m| m == self).unwrap_or(0) as u8
    }

    /// Decodes Buffer Save's blend mode numbering (`e_buffersave.cpp`).
    pub fn buffered(code: i32) -> Self {
        usize::try_from(code)
            .ok()
            .and_then(|i| Self::BUFFER_LIST.get(i).copied())
            .unwrap_or(Self::Replace)
    }

    /// Decodes Set Render Mode's line blend numbering (`blend.h` `blend_default_1px`).
    pub fn rendering(code: i32) -> Self {
        usize::try_from(code)
            .ok()
            .and_then(|i| Self::RENDER_LIST.get(i).copied())
            .unwrap_or(Self::Replace)
    }
}

/// Whole-frame and per-pixel blending operations transcribed from `vis_avs` `blend.cpp`.
pub struct AvsBlend;

impl AvsBlend {
    /// Folds `source` into `destination` in place under `mode`, clamping `adjust` to `0..=255`.
    ///
    /// # Panics
    /// Panics if `source` and `destination` do not have identical dimensions.
    pub fn blend(mode: AvsBlendMode, source: &AvsFrame, destination: &mut AvsFrame, adjust: i32) {
        assert!(
            source.same_size_as(destination),
            "cannot blend frames of different sizes"
        );
        let adjust = adjust.clamp(0, FULL);
        match mode {
            AvsBlendMode::Ignore => {}
            AvsBlendMode::Replace | AvsBlendMode::Buffer => destination.copy_from(source),
            AvsBlendMode::EveryOtherLine => by_line(source, destination),
            AvsBlendMode::EveryOtherPixel => by_pixel(source, destination),
            _ => {
                for (dst, &src) in destination
                    .pixels_mut()
                    .iter_mut()
                    .zip(source.pixels().iter())
                {
                    *dst = Self::pixel(mode, src, *dst, adjust);
                }
            }
        }
    }

    /// Masked `BUFFER` blend (`blend.cpp` `blend_buffer_rgb0_8_c`), weighting each pixel by
    /// `mask`'s brightest channel (flipped when `invert` is true).
    ///
    /// # Panics
    /// Panics if `source`, `destination`, and `mask` do not all share the same size.
    pub fn buffer_blend(
        source: &AvsFrame,
        destination: &mut AvsFrame,
        mask: &AvsFrame,
        invert: bool,
    ) {
        assert!(
            source.same_size_as(destination) && mask.same_size_as(destination),
            "cannot blend frames of different sizes"
        );
        for ((dst, &src), &msk) in destination
            .pixels_mut()
            .iter_mut()
            .zip(source.pixels().iter())
            .zip(mask.pixels().iter())
        {
            *dst = Self::buffer_pixel(src, *dst, msk, invert);
        }
    }

    /// Single-pixel masked `BUFFER` blend.
    #[inline]
    pub fn buffer_pixel(source: u32, destination: u32, mask: u32, invert: bool) -> u32 {
        let mut v = red_of(mask).max(green_of(mask)).max(blue_of(mask));
        let mut iv = FULL - v;
        if invert {
            iv = v;
            v = FULL - v;
        }
        let r = ((red_of(source) * v) / FULL + (red_of(destination) * iv) / FULL) as u32;
        let g = ((green_of(source) * v) / FULL + (green_of(destination) * iv) / FULL) as u32;
        let b = ((blue_of(source) * v) / FULL + (blue_of(destination) * iv) / FULL) as u32;
        OPAQUE | (r << 16) | (g << 8) | b
    }

    /// Blends one `source` pixel over `destination` for per-pixel modes.
    #[inline]
    pub fn pixel(mode: AvsBlendMode, source: u32, destination: u32, adjust: i32) -> u32 {
        let adjust = adjust.clamp(0, FULL);
        match mode {
            AvsBlendMode::Ignore => destination,
            AvsBlendMode::Replace
            | AvsBlendMode::Buffer
            | AvsBlendMode::EveryOtherLine
            | AvsBlendMode::EveryOtherPixel => source,
            AvsBlendMode::Xor => OPAQUE | ((source ^ destination) & CHANNELS),
            _ => {
                let r = channel(mode, red_of(source), red_of(destination), adjust) as u32;
                let g = channel(mode, green_of(source), green_of(destination), adjust) as u32;
                let b = channel(mode, blue_of(source), blue_of(destination), adjust) as u32;
                OPAQUE | (r << 16) | (g << 8) | b
            }
        }
    }
}

#[inline]
fn channel(mode: AvsBlendMode, s: i32, d: i32, adjust: i32) -> i32 {
    match mode {
        AvsBlendMode::FiftyFifty => (s >> 1) + (d >> 1),
        AvsBlendMode::Maximum => s.max(d),
        AvsBlendMode::Minimum => s.min(d),
        AvsBlendMode::Additive => FULL.min(s + d),
        AvsBlendMode::SubDestSrc => 0.max(d - s),
        AvsBlendMode::SubSrcDest => 0.max(s - d),
        AvsBlendMode::Multiply => (s * d) / FULL,
        AvsBlendMode::Adjustable => (s * adjust) / FULL + (d * (FULL - adjust)) / FULL,
        _ => s,
    }
}

fn by_line(source: &AvsFrame, destination: &mut AvsFrame) {
    let w = destination.width();
    let h = destination.height();
    let src = source.pixels();
    let dst = destination.pixels_mut();
    let mut y = 0;
    while y < h {
        let row = y * w;
        dst[row..row + w].copy_from_slice(&src[row..row + w]);
        y += 2;
    }
}

fn by_pixel(source: &AvsFrame, destination: &mut AvsFrame) {
    let w = destination.width();
    let h = destination.height();
    let src = source.pixels();
    let dst = destination.pixels_mut();
    for y in 0..h {
        let row = y * w;
        let mut x = y & 1;
        while x < w {
            dst[row + x] = src[row + x];
            x += 2;
        }
    }
}
