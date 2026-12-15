// SPDX-License-Identifier: GPL-3.0-or-later

//! Host-supplied text rasterization interface for AVS's `Text` component.

/// Font specification requested by an AVS `Text` component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsFont {
    /// Font family name from the preset (e.g. `"Arial"`), or empty for the default face.
    pub face: String,
    /// Requested pixel height.
    pub height: i32,
    /// Bold weight flag.
    pub bold: bool,
    /// Italic slant flag.
    pub italic: bool,
}

impl Default for AvsFont {
    fn default() -> Self {
        Self {
            face: String::new(),
            height: 16,
            bold: false,
            italic: false,
        }
    }
}

/// Tightly cropped boolean coverage mask for one rasterized line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsTextMask {
    /// Bounding box width in pixels.
    pub width: usize,
    /// Bounding box height in pixels.
    pub height: usize,
    /// Row-major `width * height` coverage values (`true` where a glyph covers the pixel).
    pub covered: Vec<bool>,
}

impl AvsTextMask {
    /// Creates a coverage mask of `width * height` booleans.
    ///
    /// # Panics
    /// Panics if `covered.len() != width * height`.
    pub fn new(width: usize, height: usize, covered: Vec<bool>) -> Self {
        assert_eq!(
            covered.len(),
            width * height,
            "expected {} mask entries, got {}",
            width * height,
            covered.len()
        );
        Self {
            width,
            height,
            covered,
        }
    }
}

/// Rasterizes a single line of text for AVS's `Text` component.
pub trait AvsTextPainter: Send + Sync {
    /// Rasterizes `text` in `font`, returning `None` when empty or unsupported.
    fn paint(&self, text: &str, font: &AvsFont) -> Option<AvsTextMask>;
}

/// No-op [`AvsTextPainter`] used when the host has not configured font rendering.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAvsTextPainter;

impl AvsTextPainter for NoAvsTextPainter {
    fn paint(&self, _text: &str, _font: &AvsFont) -> Option<AvsTextMask> {
        None
    }
}
