// SPDX-License-Identifier: GPL-3.0-or-later

//! Parts more than one of the app's windows has: the close button and a field to type in,
//! as shapes.

use crate::field::Field;
use crate::paint::{Bounds, Color, Shape};
use crate::panel::Palette;
use crate::pen::Pen;
use crate::text::UiFonts;
use crate::Rect;

/// How round a field's corners are.
const RADIUS: f32 = 6.0;
/// The room left and right of a field's text.
pub(crate) const INSET: i32 = 9;
/// The size of a field's text.
pub(crate) const TEXT: f32 = 13.0;
/// The size of a Mac's close button, a dot.
pub(crate) const CLOSE_DOT: i32 = 12;

/// The close button in `r`: a Mac's red dot when it is at the `left`, a cross elsewhere.
/// `over` says whether the mouse is on it, `active` whether the window has the keys.
pub(crate) fn close(out: &mut Pen, r: Rect, left: bool, over: bool, active: bool, p: &Palette) {
    let (x, y, size) = (r.left as f32, r.top as f32, r.width as f32);
    let (cx, cy) = (x + size / 2.0, y + size / 2.0);
    let (back, cross, reach, width) = if left {
        // a Mac's red dot, gray on a window behind; the cross shows under the mouse
        let dot = if active || over {
            Color::rgb(0x00ff_5f57)
        } else {
            p.control_lit
        };
        let cross = if over {
            Color::rgb(0).alpha(150)
        } else {
            Color(0)
        };
        (dot, cross, 2.3, 1.2)
    } else {
        let back = if over { p.control_lit } else { Color(0) };
        (back, if over { p.text } else { p.dim }, 4.5, 1.3)
    };
    let round = if left { CLOSE_DOT as f32 / 2.0 } else { 7.0 };
    out.fill(x, y, size, size, round, back);
    for side in [1.0, -1.0] {
        let ends = [
            (cx - reach, cy - reach * side),
            (cx + reach, cy + reach * side),
        ];
        out.line(&ends, width, cross);
    }
}

/// A field as it is to show.
pub(crate) struct Shown<'a> {
    pub(crate) field: &'a Field,
    /// What the empty field says.
    pub(crate) placeholder: &'a str,
    /// Whether the keys go to it: only then the caret shows.
    pub(crate) active: bool,
    /// Whether each typed character is masked with a bullet, as for a password.
    pub(crate) masked: bool,
}

/// Converts a byte index in `text` to the byte index of the same character count in a
/// bullet-masked string where every character is `'•'` (3 UTF-8 bytes).
fn masked_offset(text: &str, byte_pos: usize) -> usize {
    text[..byte_pos.min(text.len())].chars().count() * '•'.len_utf8()
}

/// A field in `r`: its box, the selection, the text or what an empty field says, and the
/// caret. `scroll` is how far the text is moved left, in pixels, and is kept from one
/// drawing to the next: a text longer than the field moves as far as the caret needs.
pub(crate) fn field(out: &mut Pen, r: Rect, shown: &Shown, scroll: &mut i32, p: &Palette) {
    let s = out.scale;
    let (x, y) = (r.left as f32, r.top as f32);
    let (w, h) = (r.width as f32, r.height as f32);
    out.fill(x, y, w, h, RADIUS, p.card);
    out.ring(
        x,
        y,
        w,
        h,
        RADIUS,
        if shown.active { p.accent } else { p.edge },
    );

    let px = TEXT * s;
    let left = out.px(x + INSET as f32) as i32;
    let room = out.px(w - 2.0 * INSET as f32) as i32;
    let raw = shown.field.text();
    let display = if shown.masked {
        "•".repeat(raw.chars().count())
    } else {
        raw.to_string()
    };
    let map = |place: usize| {
        if shown.masked {
            masked_offset(raw, place)
        } else {
            place
        }
    };
    let at = |fonts: &mut UiFonts, place: usize| fonts.width(&display[..map(place)], px, false);
    let caret = at(out.fonts, shown.field.caret());
    *scroll = (*scroll).clamp((caret - room).max(0), caret);
    let start = left - *scroll;
    let (from, to) = shown.field.selection();
    let (a, b) = (at(out.fonts, from), at(out.fonts, to));
    let (top, tall) = (out.px(y + 6.0), out.px(h - 12.0));
    let lit = (start + a).max(left);
    let lit_to = (start + b).min(left + room);
    out.shapes.push(Shape::Box {
        at: Bounds::new(lit as f32, top, (lit_to - lit).max(0) as f32, tall),
        radius: 2.0 * s,
        color: p.accent.alpha(96),
    });
    let (said, color) = if display.is_empty() {
        (shown.placeholder.to_string(), p.dim)
    } else {
        (display, p.text)
    };
    let cap = out.fonts.cap_height(px, false);
    out.shapes.push(Shape::Text {
        text: said,
        x: start,
        baseline: ((y + h / 2.0) * s + cap as f32 / 2.0).round() as i32,
        px,
        bold: false,
        color,
        clip: Rect::new(left, top as i32, room, tall as i32),
    });
    // the caret, where nothing is selected
    let caret_x = (start + caret) as f32;
    let seen = shown.active && from == to;
    out.shapes.push(Shape::Box {
        at: Bounds::new(caret_x, top, s.max(1.0).round(), tall),
        radius: 0.0,
        color: if seen { p.text } else { Color(0) },
    });
}

/// The place in `field`'s text nearest the unit `x`, for a field drawn in `r` with its text
/// moved left by `scroll` pixels.
pub(crate) fn place_at(
    fonts: &mut UiFonts,
    field: &Field,
    r: Rect,
    scroll: i32,
    x: i32,
    scale: f32,
) -> usize {
    place_at_masked(fonts, field, r, scroll, x, scale, false)
}

/// Same as [`place_at`], measuring bullet glyphs when `masked` is true.
pub(crate) fn place_at_masked(
    fonts: &mut UiFonts,
    field: &Field,
    r: Rect,
    scroll: i32,
    x: i32,
    scale: f32,
    masked: bool,
) -> usize {
    let px = TEXT * scale;
    let at = ((x - r.left - INSET) as f32 * scale) as i32 + scroll;
    let text = field.text();
    let bullets = if masked {
        "•".repeat(text.chars().count())
    } else {
        String::new()
    };
    let mut best = (0, i32::MAX);
    for (idx, place) in text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .enumerate()
    {
        let width = if masked {
            fonts.width(&bullets[..idx * '•'.len_utf8()], px, false)
        } else {
            fonts.width(&text[..place], px, false)
        };
        let off = (width - at).abs();
        if off < best.1 {
            best = (place, off);
        }
    }
    best.0
}
