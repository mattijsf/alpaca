// SPDX-License-Identifier: GPL-3.0-or-later

//! Component renderer trait and shared per-frame render state.

use std::sync::Arc;

use crate::audio::AvsAudioFrame;
use crate::blend::AvsBlendMode;
use crate::buffers::AvsBuffers;
use crate::builtins::delay::MultiDelayBank;
use crate::builtins::render::TriangleDepth;
use crate::frame::AvsFrame;
use crate::images::{AvsImages, NoAvsImages};
use crate::text::{AvsTextPainter, NoAvsTextPainter};

const FULL: i32 = 255;
const MAX_LINE_SIZE: i32 = 255;

/// Runtime renderer for a single component instance inside an [`crate::AvsEngine`].
pub trait AvsComponentRenderer: Send {
    /// Renders one frame in place onto `frame` using `audio` and shared `state`.
    fn render(&mut self, frame: &mut AvsFrame, audio: &AvsAudioFrame, state: &mut AvsRenderState);

    /// Code sections that failed to compile (`"init"`, `"per frame"`, `"on beat"`, `"per point"`).
    fn errors(&self) -> &[String] {
        &[]
    }

    /// Binds external image assets on preset load, returning the missing filename on failure.
    fn attach_images(&mut self, _images: &dyn AvsImages) -> Option<String> {
        None
    }
}

/// Scoped Effect List render mode and beat snapshot saved on entry and restored on exit.
#[derive(Debug, Clone, Copy)]
pub struct SavedRenderState {
    blend: AvsBlendMode,
    adjust: i32,
    line_size: i32,
    beat: bool,
}

/// Per-frame state shared across components of a loaded preset.
pub struct AvsRenderState {
    /// Global 8-slot framebuffer bank.
    pub buffers: AvsBuffers,
    /// Host image loader.
    pub images: Arc<dyn AvsImages>,
    /// Host text rasterizer.
    pub text: Arc<dyn AvsTextPainter>,
    /// Active beat flag as seen by subsequent components (`Custom BPM` may rewrite this).
    pub beat: bool,
    pub(crate) multi_delay: MultiDelayBank,
    pub(crate) triangle_depth: TriangleDepth,
    render_blend: AvsBlendMode,
    render_adjust: i32,
    line_size: i32,
    frame_number: u64,
}

impl AvsRenderState {
    /// Creates a new state around `buffers` with default render mode and no-op asset providers.
    pub fn new(buffers: AvsBuffers) -> Self {
        Self {
            buffers,
            images: Arc::new(NoAvsImages),
            text: Arc::new(NoAvsTextPainter),
            beat: false,
            multi_delay: MultiDelayBank::default(),
            triangle_depth: TriangleDepth::default(),
            render_blend: AvsBlendMode::Replace,
            render_adjust: FULL,
            line_size: 1,
            frame_number: 0,
        }
    }

    /// Current line/dot blend mode set by `Set Render Mode`.
    #[inline]
    pub fn render_blend(&self) -> AvsBlendMode {
        self.render_blend
    }

    /// Current adjustable blend weight (`0..=255`) set by `Set Render Mode`.
    #[inline]
    pub fn render_adjust(&self) -> i32 {
        self.render_adjust
    }

    /// Current stroke width (`1..=255`) set by `Set Render Mode`.
    #[inline]
    pub fn line_size(&self) -> i32 {
        self.line_size
    }

    /// Monotonically increasing 1-based frame counter for shared-bank components.
    #[inline]
    pub fn frame_number(&self) -> u64 {
        self.frame_number
    }

    /// Updates the active render mode (`Set Render Mode`).
    pub fn set_render_mode(&mut self, blend: AvsBlendMode, adjust: i32, line_size: i32) {
        self.render_blend = blend;
        self.render_adjust = adjust.clamp(0, FULL);
        self.line_size = line_size.clamp(1, MAX_LINE_SIZE);
    }

    /// Resets per-frame render mode to AVS defaults and advances `frame_number`.
    pub fn reset(&mut self, beat: bool) {
        self.frame_number += 1;
        self.beat = beat;
        self.zero_render_mode();
    }

    /// Snapshots the active render mode and beat flag before entering an Effect List.
    pub fn save(&self) -> SavedRenderState {
        SavedRenderState {
            blend: self.render_blend,
            adjust: self.render_adjust,
            line_size: self.line_size,
            beat: self.beat,
        }
    }

    /// Resets only the render mode (preserving `beat`) for an Effect List's children.
    pub fn zero_render_mode(&mut self) {
        self.render_blend = AvsBlendMode::Replace;
        self.render_adjust = FULL;
        self.line_size = 1;
    }

    /// Restores a snapshot captured by [`Self::save`] upon leaving an Effect List.
    pub fn restore(&mut self, saved: SavedRenderState) {
        self.render_blend = saved.blend;
        self.render_adjust = saved.adjust;
        self.line_size = saved.line_size;
        self.beat = saved.beat;
    }
}
