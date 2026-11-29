// SPDX-License-Identifier: GPL-3.0-or-later

//! What Alpaca draws its own windows with, the same on every system.
//!
//! - [`panel`] is a window of controls: pages of rows, laid out, drawn and answered. What a
//!   row means is the app's; a panel only says which row the listener set to what.
//! - [`paint`] draws smooth shapes into a [`Canvas`] at the screen's own pixels, and says
//!   which part of a window two lists of shapes differ in.
//! - [`text`] has the fonts and lays the letters.
//!
//! This crate depends on no other crate of Alpaca. It opens no file and no window: it is
//! handed the fonts' bytes and the mouse's places, and gives pixels.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod paint;
pub mod panel;
pub mod text;

/// A box of whole pixels or units, by its left and top edge, its width and its height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// The left edge.
    pub left: i32,
    /// The top edge.
    pub top: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

impl Rect {
    /// The box at `left`, `top` of `width` by `height`.
    pub const fn new(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    /// The edge past its last column.
    pub const fn right(&self) -> i32 {
        self.left.wrapping_add(self.width)
    }

    /// The edge past its last row.
    pub const fn bottom(&self) -> i32 {
        self.top.wrapping_add(self.height)
    }

    /// The part of the box inside `other`; its width or height is nothing or less when they
    /// do not meet.
    #[must_use]
    pub fn cut_to(&self, other: &Rect) -> Rect {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        Rect::new(
            left,
            top,
            self.right().min(other.right()) - left,
            self.bottom().min(other.bottom()) - top,
        )
    }
}

/// A window's pixels: `w` x `h`, rows top first.
pub struct Canvas {
    /// The width in pixels.
    pub w: i32,
    /// The height in pixels.
    pub h: i32,
    /// The pixels, `0xAARRGGBB` with the color multiplied by the alpha.
    pub pixels: Vec<u32>,
}

impl Canvas {
    /// A clear canvas of `w` x `h` pixels.
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(0), h.max(0));
        Canvas {
            w,
            h,
            pixels: vec![0; (w * h) as usize],
        }
    }
}
