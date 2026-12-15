// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS 2D CPU framebuffer (`0xAARRGGBB` pixels, alpha always opaque `0xFF00_0000`).

/// Opaque black pixel (`0xFF00_0000`), what a cleared AVS frame holds.
pub const OPAQUE: u32 = 0xFF00_0000;

/// One framebuffer of `width * height` pixels in `0xAARRGGBB` channel order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsFrame {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl AvsFrame {
    /// Allocates an opaque black frame of `width` by `height` pixels.
    ///
    /// # Panics
    /// Panics if `width == 0` or `height == 0`.
    pub fn new(width: usize, height: usize) -> Self {
        assert!(
            width > 0 && height > 0,
            "a frame is at least one pixel: got {width}x{height}"
        );
        Self {
            width,
            height,
            pixels: vec![OPAQUE; width * height],
        }
    }

    /// Builds a frame from existing `pixels`.
    ///
    /// # Panics
    /// Panics if `width == 0`, `height == 0`, or `pixels.len() != width * height`.
    pub fn with_pixels(width: usize, height: usize, pixels: Vec<u32>) -> Self {
        assert!(
            width > 0 && height > 0,
            "a frame is at least one pixel: got {width}x{height}"
        );
        assert_eq!(
            pixels.len(),
            width * height,
            "expected {} pixels, got {}",
            width * height,
            pixels.len()
        );
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Converts an AVS config color (`0x00RRGGBB`) into an opaque `0xFFRRGGBB` pixel.
    ///
    /// Transcribed from `AVS-File-Decoder` `get.ts` `Color` (MIT; see `NOTICE.md`).
    #[inline]
    pub const fn from_config(rgb: u32) -> u32 {
        OPAQUE | (rgb & 0x00FF_FFFF)
    }

    /// Frame width in pixels.
    #[inline]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Frame height in pixels.
    #[inline]
    pub fn height(&self) -> usize {
        self.height
    }

    /// Underlying row-major `0xAARRGGBB` pixel slice.
    #[inline]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// Mutable row-major `0xAARRGGBB` pixel slice.
    #[inline]
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// Reads the pixel at `(x, y)`.
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * self.width + x]
    }

    /// Writes `colour` to `(x, y)`.
    #[inline]
    pub fn set(&mut self, x: usize, y: usize, colour: u32) {
        self.pixels[y * self.width + x] = colour;
    }

    /// Clears every pixel to opaque black ([`OPAQUE`]).
    pub fn clear(&mut self) {
        self.pixels.fill(OPAQUE);
    }

    /// Whether `self` and `other` have identical dimensions.
    #[inline]
    pub fn same_size_as(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height
    }

    /// Copies every pixel from `other` into `self`.
    ///
    /// # Panics
    /// Panics if `self` and `other` do not have identical dimensions.
    pub fn copy_from(&mut self, other: &Self) {
        assert!(
            self.same_size_as(other),
            "cannot copy a {}x{} frame into a {}x{} one",
            other.width,
            other.height,
            self.width,
            self.height
        );
        self.pixels.copy_from_slice(&other.pixels);
    }

    /// Bilinearly samples this frame at 16.16 fixed-point coordinates `(x16, y16)`, clamping or
    /// wrapping coordinates at frame edges according to `wrap`.
    pub fn sample_bilinear_fixed(&self, x16: i32, y16: i32, wrap: bool) -> u32 {
        const FIXED_BITS: u32 = 16;
        const WEIGHT_BITS: u32 = 8;
        const WEIGHTS: u32 = 1 << WEIGHT_BITS;

        let w = self.width as i32;
        let h = self.height as i32;
        let left = x16 >> FIXED_BITS;
        let top = y16 >> FIXED_BITS;
        let across = ((x16 >> (FIXED_BITS - WEIGHT_BITS)) as u32) & (WEIGHTS - 1);
        let down = ((y16 >> (FIXED_BITS - WEIGHT_BITS)) as u32) & (WEIGHTS - 1);

        let (x0, x1) = if wrap {
            (
                left.rem_euclid(w) as usize,
                (left + 1).rem_euclid(w) as usize,
            )
        } else {
            (
                left.clamp(0, w - 1) as usize,
                (left + 1).clamp(0, w - 1) as usize,
            )
        };
        let (y0, y1) = if wrap {
            (top.rem_euclid(h) as usize, (top + 1).rem_euclid(h) as usize)
        } else {
            (
                top.clamp(0, h - 1) as usize,
                (top + 1).clamp(0, h - 1) as usize,
            )
        };

        let row0 = y0 * self.width;
        let row1 = y1 * self.width;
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
}

#[inline]
pub(crate) const fn red_of(pixel: u32) -> i32 {
    ((pixel >> 16) & 0xFF) as i32
}

#[inline]
pub(crate) const fn green_of(pixel: u32) -> i32 {
    ((pixel >> 8) & 0xFF) as i32
}

#[inline]
pub(crate) const fn blue_of(pixel: u32) -> i32 {
    (pixel & 0xFF) as i32
}

#[inline]
pub(crate) fn pixel_of(red: i32, green: i32, blue: i32) -> u32 {
    let r = red.clamp(0, 255) as u32;
    let g = green.clamp(0, 255) as u32;
    let b = blue.clamp(0, 255) as u32;
    OPAQUE | (r << 16) | (g << 8) | b
}
