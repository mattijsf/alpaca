// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS's bank of 8 global framebuffers, shared across all Effect Lists and Buffer Save
//! components in a preset and allocated lazily on first write.

use crate::frame::AvsFrame;

/// Number of global buffer slots in AVS (`0..8` in file encoding).
pub const BUFFER_COUNT: usize = 8;

/// Lazy bank of global [`AvsFrame`] buffers for one preset run.
#[derive(Debug, Clone)]
pub struct AvsBuffers {
    width: usize,
    height: usize,
    frames: Vec<Option<AvsFrame>>,
}

impl AvsBuffers {
    /// Creates an unallocated bank of [`BUFFER_COUNT`] slots for `width` by `height` frames.
    ///
    /// # Panics
    /// Panics if `width == 0` or `height == 0`.
    pub fn new(width: usize, height: usize) -> Self {
        Self::with_count(width, height, BUFFER_COUNT)
    }

    /// Creates an unallocated bank with `count` slots.
    ///
    /// # Panics
    /// Panics if `width == 0` or `height == 0`.
    pub fn with_count(width: usize, height: usize, count: usize) -> Self {
        assert!(
            width > 0 && height > 0,
            "buffer dimensions must be positive"
        );
        Self {
            width,
            height,
            frames: vec![None; count],
        }
    }

    /// Total number of slots in this bank.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether this bank has zero slots.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Number of slots that have been allocated so far.
    pub fn allocated(&self) -> usize {
        self.frames.iter().filter(|slot| slot.is_some()).count()
    }

    /// Returns a mutable reference to buffer `index`, allocating an opaque black frame on first
    /// use, or `None` if `index` is out of range.
    pub fn get_or_alloc(&mut self, index: usize) -> Option<&mut AvsFrame> {
        let (w, h) = (self.width, self.height);
        let slot = self.frames.get_mut(index)?;
        Some(slot.get_or_insert_with(|| AvsFrame::new(w, h)))
    }

    /// Returns buffer `index` only if it has already been allocated; never creates a buffer.
    pub fn peek(&self, index: usize) -> Option<&AvsFrame> {
        self.frames.get(index)?.as_ref()
    }

    /// Resizes this bank to `(width, height)`, discarding allocated buffers only when the
    /// dimensions actually change. Returns `true` if buffers were reset.
    ///
    /// # Panics
    /// Panics if `width == 0` or `height == 0`.
    pub fn resize(&mut self, width: usize, height: usize) -> bool {
        if self.width == width && self.height == height {
            return false;
        }
        assert!(
            width > 0 && height > 0,
            "buffer dimensions must be positive"
        );
        self.width = width;
        self.height = height;
        self.frames.fill(None);
        true
    }
}
