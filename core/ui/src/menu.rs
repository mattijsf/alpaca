// SPDX-License-Identifier: GPL-3.0-or-later

//! A popup menu: commands one under the other in a box with round corners, for a system
//! that has no menus of its own to show.
//!
//! [`Sheet::new`] lays the rows out for a screen, [`Sheet::draw`] gives the shapes with
//! one row lit, and [`Sheet::row_at`] says which row a point is on. Who shows the box, and
//! what a pick does, is the caller's.

use crate::paint::{Bounds, Shape};
use crate::panel::Palette;
use crate::text::UiFonts;
use crate::Rect;

/// The size of the text, in units.
const TEXT: f32 = 13.0;
/// How high a command is, and a line between commands, in units.
const COMMAND: f32 = 26.0;
const LINE: f32 = 9.0;
/// The room over the first row and under the last, in units.
const EDGE: f32 = 5.0;
/// The room left of the text, which a check stands in, and right of what a row ends on.
const CHECK: f32 = 28.0;
const END: f32 = 14.0;
/// The least room between a command's text and its key, and the room an arrow takes.
const GAP: f32 = 28.0;
const ARROW: f32 = 12.0;
/// The room between the box's edge and the lit row's.
const INSET: f32 = 5.0;
/// How round the box's corners are, and the lit row's, in units.
const RADIUS: f32 = 8.0;
const LIT_RADIUS: f32 = 5.0;
/// The narrowest a menu is, in units.
const NARROWEST: f32 = 120.0;

/// One row of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Something to pick.
    Command {
        /// What it says.
        text: String,
        /// The key that does the same, as it is shown; empty for none.
        key: String,
        /// Whether it shows a check.
        checked: bool,
        /// Whether it can be picked; one that cannot is gray.
        enabled: bool,
        /// Whether it opens another menu, which an arrow at its end says.
        opens: bool,
    },
    /// A line between commands.
    Line,
}

/// A menu laid out for a screen: how large it is and where each row is.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    rows: Vec<Row>,
    /// Each row's top edge and height, in pixels.
    places: Vec<(i32, i32)>,
    w: i32,
    h: i32,
    scale: f32,
}

impl Sheet {
    /// Lays `rows` out at `scale` pixels a unit: as wide as the widest row asks.
    pub fn new(fonts: &mut UiFonts, rows: Vec<Row>, scale: f32) -> Sheet {
        let px = TEXT * scale;
        let mut widest = (NARROWEST * scale) as i32;
        let mut top = (EDGE * scale).round() as i32;
        let mut places = Vec::with_capacity(rows.len());
        for row in &rows {
            let height = match row {
                Row::Command {
                    text, key, opens, ..
                } => {
                    let mut wide = fonts.width(text, px, false) as f32 + (CHECK + END) * scale;
                    if !key.is_empty() {
                        wide += fonts.width(key, px, false) as f32 + GAP * scale;
                    }
                    if *opens {
                        wide += (GAP + ARROW) * scale;
                    }
                    widest = widest.max(wide.ceil() as i32);
                    COMMAND
                }
                Row::Line => LINE,
            };
            let height = (height * scale).round() as i32;
            places.push((top, height));
            top += height;
        }
        Sheet {
            rows,
            places,
            w: widest,
            h: top + (EDGE * scale).round() as i32,
            scale,
        }
    }

    /// Its width and height in pixels.
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    /// The rows it was laid out from.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Whether row `row` is a command that can be picked.
    pub fn picks(&self, row: usize) -> bool {
        matches!(self.rows.get(row), Some(Row::Command { enabled: true, .. }))
    }

    /// The command the point `x`, `y` is on, counted from the first row; `None` on a line,
    /// on a command that cannot be picked and beside the rows.
    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || x >= self.w {
            return None;
        }
        let row = self
            .places
            .iter()
            .position(|(top, height)| y >= *top && y < top + height)?;
        self.picks(row).then_some(row)
    }

    /// Where row `row` is in the menu, in pixels: the menu's whole width.
    pub fn row_rect(&self, row: usize) -> Rect {
        let (top, height) = self.places.get(row).copied().unwrap_or_default();
        Rect::new(0, top, self.w, height)
    }

    /// The command after `from` that can be picked, or the one before it when `back`,
    /// going round at the ends; from `None` the first, or the last. `None` when no row
    /// can be picked.
    pub fn next(&self, from: Option<usize>, back: bool) -> Option<usize> {
        let count = self.rows.len();
        let start = match (from, back) {
            (Some(row), false) => row + 1,
            (Some(row), true) => row + count - 1,
            (None, false) => 0,
            (None, true) => count.saturating_sub(1),
        };
        (0..count)
            .map(|step| {
                if back {
                    (start + count - step) % count
                } else {
                    (start + step) % count
                }
            })
            .find(|row| self.picks(*row))
    }

    /// The shapes for a canvas of its size, with the row `lit` shown as the one a pick
    /// would take.
    pub fn draw(&self, fonts: &mut UiFonts, palette: &Palette, lit: Option<usize>) -> Vec<Shape> {
        let scale = self.scale;
        let px = TEXT * scale;
        let cap = fonts.cap_height(px, false);
        let at = Bounds::new(0.0, 0.0, self.w as f32, self.h as f32);
        let radius = RADIUS * scale;
        let mut shapes = vec![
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
        ];
        let clip = Rect::new(0, 0, self.w, self.h);
        for (n, (row, (top, height))) in self.rows.iter().zip(&self.places).enumerate() {
            let (top, height) = (*top as f32, *height as f32);
            let middle = top + height / 2.0;
            let Row::Command {
                text,
                key,
                checked,
                enabled,
                opens,
            } = row
            else {
                let inset = END * scale;
                shapes.push(Shape::Line {
                    points: vec![(inset, middle), (self.w as f32 - inset, middle)],
                    width: scale.max(1.0),
                    color: palette.line,
                });
                continue;
            };
            let is_lit = lit == Some(n) && *enabled;
            if is_lit {
                let inset = INSET * scale;
                shapes.push(Shape::Box {
                    at: Bounds::new(inset, top, self.w as f32 - 2.0 * inset, height),
                    radius: LIT_RADIUS * scale,
                    color: palette.accent,
                });
            }
            let (color, faint) = match (is_lit, *enabled) {
                (true, _) => (palette.knob, palette.knob),
                (false, true) => (palette.text, palette.dim),
                (false, false) => (palette.dim, palette.dim),
            };
            let baseline = (middle + cap as f32 / 2.0).round() as i32;
            let words = |text: &str, x: f32, color| Shape::Text {
                text: text.to_string(),
                x: x.round() as i32,
                baseline,
                px,
                bold: false,
                color,
                clip,
            };
            if *checked {
                // a tick: down a little, then up to the right
                let (x, s) = (CHECK * scale / 2.0, scale);
                shapes.push(Shape::Line {
                    points: vec![
                        (x - 4.0 * s, middle),
                        (x - 1.0 * s, middle + 3.0 * s),
                        (x + 4.5 * s, middle - 3.5 * s),
                    ],
                    width: 1.6 * s,
                    color,
                });
            }
            shapes.push(words(text, CHECK * scale, color));
            let end = self.w as f32 - END * scale;
            if *opens {
                // an arrow head pointing at where the other menu opens
                let s = scale;
                shapes.push(Shape::Line {
                    points: vec![
                        (end - 5.0 * s, middle - 4.0 * s),
                        (end - 1.0 * s, middle),
                        (end - 5.0 * s, middle + 4.0 * s),
                    ],
                    width: 1.4 * s,
                    color: faint,
                });
            } else if !key.is_empty() {
                let wide = fonts.width(key, px, false) as f32;
                shapes.push(words(key, end - wide, faint));
            }
        }
        shapes
    }
}
