// SPDX-License-Identifier: GPL-3.0-or-later

//! Recurring AVS component body field decoders, transcribed from `grandchild/AVS-File-Decoder`
//! (MIT; see `NOTICE.md`).

use crate::blend::AvsBlendMode;
use crate::frame::{AvsFrame, OPAQUE};
use crate::reader::BodyReader;

const MAX_COLOURS: i32 = 16;
const INT_SIZE: usize = 4;
const WHITE: u32 = 0x00FF_FFFF;

/// Decodes AVS's 4-byte `Map4` blend field (`0` Replace, `1` Additive, `2` `FiftyFifty`).
pub(crate) fn short_blend(code: i32) -> AvsBlendMode {
    match code {
        1 => AvsBlendMode::Additive,
        2 => AvsBlendMode::FiftyFifty,
        _ => AvsBlendMode::Replace,
    }
}

/// Decodes the 4-value form of [`short_blend`], where `3` means the preset's current render mode
/// (`None`, resolved against `AvsRenderState::render_blend` at draw time).
pub(crate) fn short_blend_or_default(code: i32) -> Option<AvsBlendMode> {
    if code == 3 {
        None
    } else {
        Some(short_blend(code))
    }
}

/// Decodes AVS's 8-byte `Map8` blend pair (two `i32`s; `None` represents the current render mode).
#[expect(
    dead_code,
    reason = "used by ClearScreen, Mosaic, Interleave, Timescope, and Starfield in PR 2"
)]
pub(crate) fn pair_blend(reader: &mut BodyReader<'_>, when_missing: i32) -> Option<AvsBlendMode> {
    let low = reader.int32_or(when_missing);
    let high = reader.int32_or(0);
    if high == 1 {
        Some(AvsBlendMode::FiftyFifty)
    } else if low == 1 {
        Some(AvsBlendMode::Additive)
    } else if low == 2 {
        None
    } else {
        Some(AvsBlendMode::Replace)
    }
}

/// Reads a `count`-prefixed color palette (`0..=16` entries) as `vis_avs` loads one.
pub(crate) fn colour_list_or(reader: &mut BodyReader<'_>, when_too_many: usize) -> Vec<u32> {
    let white = AvsFrame::from_config(WHITE);
    if !reader.has(INT_SIZE) {
        return vec![white];
    }
    let count = reader.int32();
    if count > MAX_COLOURS {
        vec![white; when_too_many]
    } else if count < 0 {
        vec![white]
    } else {
        let len = count as usize;
        (0..len)
            .map(|idx| {
                if reader.has(INT_SIZE) {
                    AvsFrame::from_config(reader.int32() as u32)
                } else if idx == 0 {
                    white
                } else {
                    OPAQUE
                }
            })
            .collect()
    }
}

/// Cycling palette helper used by `Simple` and other non-interpolating multi-color components.
#[derive(Debug, Clone)]
pub(crate) struct ColourCycle {
    colours: Vec<u32>,
    pos: usize,
}

impl ColourCycle {
    pub(crate) fn new(colours: Vec<u32>) -> Self {
        Self { colours, pos: 0 }
    }

    /// Advances by one step (`64` frames per color, matching `e_simple.cpp` `color_pos`),
    /// returning opaque white when the palette is empty.
    pub(crate) fn next(&mut self) -> u32 {
        if self.colours.is_empty() {
            return AvsFrame::from_config(WHITE);
        }
        self.pos += 1;
        if self.pos >= self.colours.len() * 64 {
            self.pos = 0;
        }
        let at = self.pos / 64;
        let mix = (self.pos % 64) as u32;
        let from = self.colours[at];
        let to = if at + 1 < self.colours.len() {
            self.colours[at + 1]
        } else {
            self.colours[0]
        };
        let interp = |shift: u32| {
            let a = (from >> shift) & 0xFF;
            let b = (to >> shift) & 0xFF;
            (a * (63 - mix) + b * mix) / 64
        };
        OPAQUE | (interp(16) << 16) | (interp(8) << 8) | interp(0)
    }
}
