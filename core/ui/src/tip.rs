// SPDX-License-Identifier: GPL-3.0-or-later

//! A tooltip: a line of text in a small box with round corners.

use crate::paint::{Bounds, Shape};
use crate::panel::Palette;
use crate::text::UiFonts;
use crate::Rect;

/// The size of the text, in units.
const TEXT: f32 = 12.0;
/// The room beside the text and the room over and under it, in units.
const PAD: (f32, f32) = (8.0, 4.0);
/// How round the corners are, in units.
const RADIUS: f32 = 6.0;

/// A tooltip saying `text` at `scale` pixels a unit: its width and height in pixels, and
/// the shapes for a canvas of that size.
pub fn tip(
    fonts: &mut UiFonts,
    text: &str,
    palette: &Palette,
    scale: f32,
) -> (i32, i32, Vec<Shape>) {
    let px = TEXT * scale;
    let x = (PAD.0 * scale).round() as i32;
    let w = fonts.width(text, px, false) + 2 * x;
    let h = ((TEXT * 1.3 + 2.0 * PAD.1) * scale).round() as i32;
    let cap = fonts.cap_height(px, false);
    let at = Bounds::new(0.0, 0.0, w as f32, h as f32);
    let radius = RADIUS * scale;
    let shapes = vec![
        Shape::Box {
            at,
            radius,
            color: palette.card,
        },
        Shape::Ring {
            at,
            radius,
            width: scale.max(1.0),
            color: palette.edge,
        },
        Shape::Text {
            text: text.to_string(),
            x,
            baseline: ((h + cap) as f32 / 2.0).round() as i32,
            px,
            bold: false,
            color: palette.text,
            clip: Rect::new(0, 0, w, h),
        },
    ];
    (w, h, shapes)
}
