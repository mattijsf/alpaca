// SPDX-License-Identifier: GPL-3.0-or-later

//! Core Trans and Misc components: `Invert`, `FadeOut`, `Blur`, `Buffer Save`, `Comment`, and
//! `Set Render Mode`.
//!
//! Field layouts transcribed from `grandchild/AVS-File-Decoder` (MIT) and pixel arithmetic from
//! `vis_avs` `e_blur.cpp`, `e_buffersave.cpp`, and `r_linemode.cpp` (BSD 3-clause; see
//! `NOTICE.md`).

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::frame::{blue_of, green_of, red_of, AvsFrame, OPAQUE};
use crate::reader::BodyReader;
use crate::renderer::{AvsComponentRenderer, AvsRenderState};

const CHANNELS: u32 = 0x00FF_FFFF;

/// Flips every RGB channel of every pixel (`pixel ^ 0x00FF_FFFF`).
#[derive(Debug, Clone)]
pub struct InvertRenderer {
    enabled: bool,
}

impl InvertRenderer {
    /// Creates an `Invert` renderer.
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    /// Decodes an `Invert` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        Self::new(reader.int32_or(1) != 0)
    }
}

impl AvsComponentRenderer for InvertRenderer {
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
            *pixel ^= CHANNELS;
        }
    }
}

/// Walks every RGB channel towards a target color by `speed` steps per frame (`0..=92`).
#[derive(Debug, Clone)]
pub struct FadeOutRenderer {
    speed: i32,
    target: u32,
}

impl FadeOutRenderer {
    const MAX_SPEED: i32 = 92;
    const DEFAULT_SPEED: i32 = 16;

    /// Creates a `FadeOut` renderer (`target` is an opaque `0xFFRRGGBB` color).
    pub fn new(speed: i32, target: u32) -> Self {
        Self {
            speed: speed.clamp(0, Self::MAX_SPEED),
            target: AvsFrame::from_config(target),
        }
    }

    /// Decodes a `FadeOut` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let speed = reader.int32_or(Self::DEFAULT_SPEED);
        let colour = AvsFrame::from_config(reader.int32_or(0) as u32);
        Self::new(speed, colour)
    }

    #[inline]
    fn step(&self, from: i32, to: i32) -> u32 {
        match from.cmp(&to) {
            std::cmp::Ordering::Greater => to.max(from - self.speed) as u32,
            std::cmp::Ordering::Less => to.min(from + self.speed) as u32,
            std::cmp::Ordering::Equal => from as u32,
        }
    }
}

impl AvsComponentRenderer for FadeOutRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if self.speed <= 0 {
            return;
        }
        let tr = red_of(self.target);
        let tg = green_of(self.target);
        let tb = blue_of(self.target);
        for pixel in frame.pixels_mut() {
            let p = *pixel;
            *pixel = OPAQUE
                | (self.step(red_of(p), tr) << 16)
                | (self.step(green_of(p), tg) << 8)
                | self.step(blue_of(p), tb);
        }
    }
}

/// Cross-kernel strength for [`BlurRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsBlurLevel {
    /// Disabled (`0` in file).
    None,
    /// `3/4` center + `1/16` each cardinal neighbor (`2` in file).
    Light,
    /// `1/2` center + `1/8` each cardinal neighbor (`1` in file).
    Medium,
    /// `1/4` each cardinal neighbor (`3` in file).
    Heavy,
}

/// AVS cross-shaped box blur (`e_blur.cpp`), with optional per-channel round-up bias.
#[derive(Debug, Clone)]
pub struct BlurRenderer {
    level: AvsBlurLevel,
    round_up: bool,
    scratch: Vec<u32>,
}

impl BlurRenderer {
    const LIGHT_BIAS: u32 = 0x0005_0505;
    const MEDIUM_BIAS: u32 = 0x0004_0404;
    const HEAVY_BIAS: u32 = 0x0002_0202;

    const LEVELS: [AvsBlurLevel; 4] = [
        AvsBlurLevel::None,
        AvsBlurLevel::Medium,
        AvsBlurLevel::Light,
        AvsBlurLevel::Heavy,
    ];

    /// Creates a `Blur` renderer.
    pub fn new(level: AvsBlurLevel, round_up: bool) -> Self {
        Self {
            level,
            round_up,
            scratch: Vec::new(),
        }
    }

    /// Decodes a `Blur` component body (`0` None, `1` Medium, `2` Light, `3` Heavy).
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let raw = reader.int32_or(1);
        let level = usize::try_from(raw)
            .ok()
            .and_then(|idx| Self::LEVELS.get(idx).copied())
            .unwrap_or(AvsBlurLevel::Medium);
        let round_up = reader.int32_or(0) != 0;
        Self::new(level, round_up)
    }

    #[inline]
    fn div2(p: u32) -> u32 {
        (p >> 1) & 0x007F_7F7F
    }

    #[inline]
    fn div4(p: u32) -> u32 {
        (p >> 2) & 0x003F_3F3F
    }

    #[inline]
    fn div8(p: u32) -> u32 {
        (p >> 3) & 0x001F_1F1F
    }

    #[inline]
    fn div16(p: u32) -> u32 {
        (p >> 4) & 0x000F_0F0F
    }
}

impl AvsComponentRenderer for BlurRenderer {
    fn render(
        &mut self,
        frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
        if self.level == AvsBlurLevel::None {
            return;
        }
        let width = frame.width();
        let height = frame.height();
        let total = width * height;
        if self.scratch.len() != total {
            self.scratch.resize(total, OPAQUE);
        }
        let bias = if self.round_up {
            match self.level {
                AvsBlurLevel::Light => Self::LIGHT_BIAS,
                AvsBlurLevel::Medium => Self::MEDIUM_BIAS,
                AvsBlurLevel::Heavy | AvsBlurLevel::None => Self::HEAVY_BIAS,
            }
        } else {
            0
        };
        let pixels = frame.pixels();
        for y in 0..height {
            let row = y * width;
            let up = if y > 0 { row - width } else { row };
            let down = if y + 1 < height { row + width } else { row };
            for x in 0..width {
                let c = pixels[row + x];
                let l = pixels[row + x.saturating_sub(1)];
                let r = pixels[row + if x + 1 < width { x + 1 } else { x }];
                let u = pixels[up + x];
                let d = pixels[down + x];
                let mixed = match self.level {
                    AvsBlurLevel::Light => {
                        Self::div2(c)
                            + Self::div4(c)
                            + Self::div16(l)
                            + Self::div16(r)
                            + Self::div16(u)
                            + Self::div16(d)
                    }
                    AvsBlurLevel::Medium => {
                        Self::div2(c)
                            + Self::div8(l)
                            + Self::div8(r)
                            + Self::div8(u)
                            + Self::div8(d)
                    }
                    AvsBlurLevel::Heavy | AvsBlurLevel::None => {
                        Self::div4(l) + Self::div4(r) + Self::div4(u) + Self::div4(d)
                    }
                };
                self.scratch[row + x] = OPAQUE | ((mixed + bias) & CHANNELS);
            }
        }
        frame.pixels_mut().copy_from_slice(&self.scratch);
    }
}

/// Direction of a [`BufferSaveRenderer`] operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsBufferAction {
    /// Save current frame into the slot every frame.
    Save,
    /// Restore the slot over the current frame every frame.
    Restore,
    /// Save on odd frames (1st, 3rd, ...), restore on even frames.
    AlternateSaveRestore,
    /// Restore on odd frames (1st, 3rd, ...), save on even frames.
    AlternateRestoreSave,
}

/// Saves into or restores from one of AVS's 8 global buffers (`e_buffersave.cpp`).
#[derive(Debug, Clone)]
pub struct BufferSaveRenderer {
    action: AvsBufferAction,
    buffer: usize,
    blend: AvsBlendMode,
    adjust: i32,
    flipped: bool,
}

impl BufferSaveRenderer {
    const LAST_BUFFER: i32 = 7;
    const DEFAULT_ADJUST: i32 = 128;
    const ACTIONS: [AvsBufferAction; 4] = [
        AvsBufferAction::Save,
        AvsBufferAction::Restore,
        AvsBufferAction::AlternateSaveRestore,
        AvsBufferAction::AlternateRestoreSave,
    ];

    /// Creates a `Buffer Save` renderer (`buffer` clamped to `0..=7`).
    pub fn new(action: AvsBufferAction, buffer: usize, blend: AvsBlendMode, adjust: i32) -> Self {
        Self {
            action,
            buffer: buffer.min(Self::LAST_BUFFER as usize),
            blend,
            adjust,
            flipped: false,
        }
    }

    /// Decodes a `Buffer Save` component body.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let action = usize::try_from(reader.int32_or(0))
            .ok()
            .and_then(|i| Self::ACTIONS.get(i).copied())
            .unwrap_or(AvsBufferAction::Save);
        let buffer = reader.int32_or(0).clamp(0, Self::LAST_BUFFER) as usize;
        let blend = AvsBlendMode::buffered(reader.int32_or(0));
        let adjust = reader.int32_or(Self::DEFAULT_ADJUST);
        Self::new(action, buffer, blend, adjust)
    }
}

impl AvsComponentRenderer for BufferSaveRenderer {
    fn render(&mut self, frame: &mut AvsFrame, _audio: &AvsAudioFrame, state: &mut AvsRenderState) {
        let saving = match self.action {
            AvsBufferAction::Save => true,
            AvsBufferAction::Restore => false,
            AvsBufferAction::AlternateSaveRestore => !self.flipped,
            AvsBufferAction::AlternateRestoreSave => self.flipped,
        };
        self.flipped = !self.flipped;
        if saving {
            let Some(target) = state.buffers.get_or_alloc(self.buffer) else {
                return;
            };
            if target.same_size_as(frame) {
                AvsBlend::blend(self.blend, frame, target, self.adjust);
            }
        } else {
            let Some(source) = state.buffers.peek(self.buffer) else {
                return;
            };
            if source.same_size_as(frame) {
                AvsBlend::blend(self.blend, source, frame, self.adjust);
            }
        }
    }
}

/// Author note component (`Comment`): draws nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct CommentRenderer;

impl AvsComponentRenderer for CommentRenderer {
    fn render(
        &mut self,
        _frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        _state: &mut AvsRenderState,
    ) {
    }
}

/// Updates the shared render blend mode, adjustable weight, and stroke width (`r_linemode.cpp`).
#[derive(Debug, Clone)]
pub struct SetRenderModeRenderer {
    enabled: bool,
    blend: AvsBlendMode,
    adjust: i32,
    line_size: i32,
}

impl SetRenderModeRenderer {
    #[expect(
        clippy::cast_possible_wrap,
        reason = "AVS stores 0x8001_0000 as a signed 32-bit mode field"
    )]
    const DEFAULT_MODE: i32 = 0x8001_0000_u32 as i32;
    const ENABLED_BIT: u32 = 0x80;

    /// Creates a `Set Render Mode` renderer.
    pub fn new(enabled: bool, blend: AvsBlendMode, adjust: i32, line_size: i32) -> Self {
        Self {
            enabled,
            blend,
            adjust,
            line_size,
        }
    }

    /// Decodes a `Set Render Mode` packed 32-bit mode field.
    pub fn read(body: &[u8]) -> Self {
        let mut reader = BodyReader::new(body);
        let mode = reader.int32_or(Self::DEFAULT_MODE) as u32;
        Self::new(
            ((mode >> 24) & Self::ENABLED_BIT) != 0,
            AvsBlendMode::rendering((mode & 0xFF) as i32),
            ((mode >> 8) & 0xFF) as i32,
            ((mode >> 16) & 0xFF) as i32,
        )
    }
}

impl AvsComponentRenderer for SetRenderModeRenderer {
    fn render(
        &mut self,
        _frame: &mut AvsFrame,
        _audio: &AvsAudioFrame,
        state: &mut AvsRenderState,
    ) {
        if self.enabled {
            state.set_render_mode(self.blend, self.adjust, self.line_size);
        }
    }
}
