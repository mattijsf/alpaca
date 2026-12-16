// SPDX-License-Identifier: GPL-3.0-or-later

//! What Alpaca draws its own windows with, the same on every system.
//!
//! - [`panel`] is a window of controls: pages of rows, laid out, drawn and answered. What a
//!   row means is the app's; a panel only says which row the listener set to what.
//! - [`paint`] draws smooth shapes into a [`Canvas`] at the screen's own pixels, and says
//!   which part of a window two lists of shapes differ in.
//! - [`text`] has the fonts and lays the letters.
//! - [`tip`] is a tooltip: a line of text in a small box.
//! - [`menu`] is a popup menu, for a system that has none of its own to show.
//! - [`dialog`] is a small window that asks for a line of text or a row of a list, and
//!   [`field`] the line being typed.
//!
//! This crate depends on no other crate of Alpaca. It opens no file and no window: it is
//! handed the fonts' bytes and the mouse's places, and gives pixels.
//!
//! A panel with one switch, pressed and drawn:
//!
//! ```
//! use alpaca_ui::paint::draw;
//! use alpaca_ui::panel::{Change, Kind, Outcome, Page, Palette, Panel, Row};
//! use alpaca_ui::text::UiFonts;
//! use alpaca_ui::Canvas;
//!
//! let (kind, help) = (Kind::Toggle(false), String::new());
//! let row = Row { id: "loud".into(), label: "Loud".into(), kind, off: false, help };
//! let page = Page { title: "Sound".into(), lit: false, rows: vec![row] };
//! let mut panel = Panel::new("Things", vec![page], Palette::dark());
//!
//! // a press and a release in the row turn the switch
//! let at = panel.row_rect(0);
//! let (x, y) = (at.left + 5, at.top + at.height / 2);
//! panel.press(x, y);
//! let asked = panel.release(x, y);
//! assert_eq!(asked, Outcome::Changed(Change { id: "loud".into(), value: "1".into() }));
//!
//! // drawn for a screen of the usual sharpness; with no font given there is no text
//! let (w, h) = panel.pixels(1.0);
//! let mut canvas = Canvas::new(w, h);
//! let mut fonts = UiFonts::new(None, None);
//! let shapes = panel.draw(&mut fonts, true, 1.0);
//! draw(&mut canvas, &mut fonts, &shapes, None);
//! assert_eq!(canvas.pixels[(h / 2 * w + w / 2) as usize] >> 24, 0xff);
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod browser;
pub mod dialog;
pub mod field;
pub mod icon;
pub mod info;
pub mod list;
pub mod menu;
pub mod paint;
pub mod panel;
mod parts;
mod pen;
pub mod settings;
pub mod text;
pub mod tint;
pub mod tip;

include!(concat!(env!("OUT_DIR"), "/tokens.rs"));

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
