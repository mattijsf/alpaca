// SPDX-License-Identifier: GPL-3.0-or-later

//! Host-supplied image assets (`Picture`, `Picture II`, `Texer`, `Texer II`).

use crate::frame::OPAQUE;

const WEIGHT_BITS: u32 = 8;
const FIXED_BITS: u32 = 16;
const FIXED_ONE: f64 = 65_536.0;
const WEIGHTS: u32 = 1 << WEIGHT_BITS;

/// An opaque `0xAARRGGBB` image asset loaded from a preset pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsImage {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl AvsImage {
    /// Creates an image from row-major `0xAARRGGBB` `pixels`.
    ///
    /// # Panics
    /// Panics if `width == 0`, `height == 0`, or `pixels.len() != width * height`.
    pub fn new(width: usize, height: usize, pixels: Vec<u32>) -> Self {
        assert!(
            width > 0 && height > 0 && pixels.len() == width * height,
            "a {width}x{height} image cannot hold {} pixels",
            pixels.len()
        );
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Image width in pixels.
    #[inline]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Image height in pixels.
    #[inline]
    pub fn height(&self) -> usize {
        self.height
    }

    /// Row-major `0xAARRGGBB` pixels.
    #[inline]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// Nearest pixel at `(x, y)`, clamping out-of-range coordinates to the image border.
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> u32 {
        let cx = x.clamp(0, (self.width - 1) as i32) as usize;
        let cy = y.clamp(0, (self.height - 1) as i32) as usize;
        self.pixels[cy * self.width + cx]
    }

    /// Bilinearly interpolated pixel at 16.16 fixed-point coordinates `(x, y)`.
    pub fn between_fixed(&self, x: i32, y: i32) -> u32 {
        let left = x >> FIXED_BITS;
        let top = y >> FIXED_BITS;
        let across = ((x >> (FIXED_BITS - WEIGHT_BITS)) as u32) & (WEIGHTS - 1);
        let down = ((y >> (FIXED_BITS - WEIGHT_BITS)) as u32) & (WEIGHTS - 1);
        let max_x = (self.width - 1) as i32;
        let max_y = (self.height - 1) as i32;
        let x0 = left.clamp(0, max_x) as usize;
        let x1 = (left + 1).clamp(0, max_x) as usize;
        let row0 = (top.clamp(0, max_y) as usize) * self.width;
        let row1 = ((top + 1).clamp(0, max_y) as usize) * self.width;
        let a = self.pixels[row0 + x0];
        let b = self.pixels[row0 + x1];
        let c = self.pixels[row1 + x0];
        let d = self.pixels[row1 + x1];
        let keep = WEIGHTS - across;
        let stay = WEIGHTS - down;
        let interp = |shift: u32| {
            let ca = (a >> shift) & 0xFF;
            let cb = (b >> shift) & 0xFF;
            let cc = (c >> shift) & 0xFF;
            let cd = (d >> shift) & 0xFF;
            ((ca * keep + cb * across) * stay + (cc * keep + cd * across) * down)
                >> (2 * WEIGHT_BITS)
        };
        OPAQUE | (interp(16) << 16) | (interp(8) << 8) | interp(0)
    }

    /// Bilinearly interpolated pixel at floating-point pixel coordinates `(x, y)`.
    pub fn between(&self, x: f64, y: f64) -> u32 {
        self.between_fixed((x * FIXED_ONE) as i32, (y * FIXED_ONE) as i32)
    }
}

/// Resolves image filenames requested by a preset (`Picture`, `Texer`, etc.) against its pack.
pub trait AvsImages: Send + Sync {
    /// Loads the image named `name`, or returns `None` when absent or unreadable.
    fn load(&self, name: &str) -> Option<AvsImage>;
}

/// Empty [`AvsImages`] provider that always returns `None`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAvsImages;

impl AvsImages for NoAvsImages {
    fn load(&self, _name: &str) -> Option<AvsImage> {
        None
    }
}
