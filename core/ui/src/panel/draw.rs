// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel as shapes: its frame, the list of pages, the rows and their controls.

use super::{
    layout, Kind, Panel, Row, Spot, CLOSE, CONTENT_W, INSET, KNOB, PAD, RADIUS, SIDE_W, SMALL,
    SWITCH_H, SWITCH_W, TEXT, TITLE, TOP, TRACK_X, VALUE_W,
};
use crate::paint::{Bounds, Color, Shape};
use crate::text::UiFonts;
use crate::Rect;

impl Panel {
    /// What the panel shows now, as shapes for a canvas of [`Panel::pixels`] at `scale`
    /// pixels a unit. `active` says whether it is the window the keys go to: its title shows
    /// it. The page shown always gives as many shapes, whatever the mouse is on, so that
    /// only what changed is drawn again ([`crate::paint::damage`]).
    pub fn draw(&self, fonts: &mut UiFonts, active: bool, scale: f32) -> Vec<Shape> {
        let p = self.palette;
        let (w, h) = self.size();
        let (w, h) = (w as f32, h as f32);
        let (side, radius) = (SIDE_W as f32, RADIUS as f32);
        let mut out = Pen {
            shapes: Vec::new(),
            fonts,
            scale,
        };
        // the page, with the list of pages over its left part
        out.fill(0.0, 0.0, w, h, radius, p.window);
        out.fill(0.0, 0.0, side + radius, h, radius, p.side);
        out.fill(side, 0.0, radius, h, 0.0, p.window);
        out.hair(side, 0.0, 0.0, h, p.line);

        self.draw_close(&mut out, active);
        let top = TOP as f32 / 2.0;
        let title_x = if self.close_left { 40.0 } else { 18.0 };
        let title = if active { p.text } else { p.dim };
        let room = side - title_x - 8.0;
        out.text(
            &self.title,
            title_x,
            top,
            SMALL,
            true,
            title,
            room,
            Cut::End,
        );
        if let Some(page) = self.pages.get(self.page) {
            let x = side + PAD as f32 + 2.0;
            let room = CONTENT_W as f32 - 2.0 * PAD as f32 - CLOSE as f32;
            out.text(
                &page.title,
                x,
                top + 1.0,
                TITLE,
                true,
                p.text,
                room,
                Cut::End,
            );
        }

        // the pages' names: the one shown is marked, and one whose page is on has a dot
        for (i, page) in self.pages.iter().enumerate() {
            let r = self.tab_rect(i);
            let shown = i == self.page;
            let over = self.over(Spot::Tab(i));
            let back = match (shown, over) {
                (true, _) => p.select,
                (false, true) => p.hover,
                (false, false) => Color(0),
            };
            let (x, y) = (r.left as f32, r.top as f32);
            let (rw, rh) = (r.width as f32, r.height as f32);
            out.fill(x, y, rw, rh, 7.0, back);
            let color = if shown || over { p.text } else { p.dim };
            let cy = y + rh / 2.0;
            out.text(
                &page.title,
                x + 10.0,
                cy,
                TEXT,
                false,
                color,
                rw - 34.0,
                Cut::End,
            );
            let dot = if page.lit { p.accent } else { Color(0) };
            out.fill(x + rw - 17.0, cy - 3.0, 6.0, 6.0, 3.0, dot);
        }

        // the rows, in groups: the rows between two headings share a box
        let rows = self.rows();
        let rects = layout(rows);
        let mut at = 0;
        while at < rows.len() {
            if rows[at].kind == Kind::Heading {
                at += 1;
                continue;
            }
            let end = (at..rows.len())
                .find(|i| rows[*i].kind == Kind::Heading)
                .unwrap_or(rows.len());
            let (first, last) = (rects[at], rects[end - 1]);
            let (x, y) = (first.left as f32, first.top as f32);
            let (cw, ch) = (first.width as f32, (last.bottom() - first.top) as f32);
            out.fill(x, y, cw, ch, 9.0, p.card);
            out.ring(x, y, cw, ch, 9.0, p.line);
            for r in &rects[at + 1..end] {
                let (x, w) = ((r.left + INSET) as f32, (r.width - INSET) as f32);
                out.hair(x, r.top as f32, w, 0.0, p.line);
            }
            at = end;
        }
        for (i, row) in rows.iter().enumerate() {
            self.draw_row(&mut out, i, row, rects[i]);
        }
        // the line around the panel, over all of it
        out.ring(0.0, 0.0, w, h, radius, p.edge);
        out.shapes
    }

    fn draw_close(&self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let r = self.close_rect();
        let over = self.over(Spot::Close);
        let (x, y, size) = (r.left as f32, r.top as f32, r.width as f32);
        let (cx, cy) = (x + size / 2.0, y + size / 2.0);
        let (back, cross, reach, width) = if self.close_left {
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
        let round = if self.close_left { size / 2.0 } else { 7.0 };
        out.fill(x, y, size, size, round, back);
        out.line(
            &[(cx - reach, cy - reach), (cx + reach, cy + reach)],
            width,
            cross,
        );
        out.line(
            &[(cx + reach, cy - reach), (cx - reach, cy + reach)],
            width,
            cross,
        );
    }

    fn draw_row(&self, out: &mut Pen, index: usize, row: &Row, rect: Rect) {
        let p = self.palette;
        let lit = self.over(Spot::Row(index));
        let held = self.pressed == Some(Spot::Row(index)) && lit;
        let (left, right) = (rect.left as f32, rect.right() as f32);
        let (top, height) = (rect.top as f32, rect.height as f32);
        let inset = INSET as f32;
        let cy = top + height / 2.0;
        let label_x = left + inset;
        match &row.kind {
            Kind::Heading => {
                let room = rect.width as f32 - 4.0;
                let y = top + height - 12.0;
                out.text(
                    &row.label,
                    left + 2.0,
                    y,
                    SMALL,
                    true,
                    p.dim,
                    room,
                    Cut::End,
                );
            }
            Kind::Toggle(on) => {
                let (sw, sh, knob) = (SWITCH_W as f32, SWITCH_H as f32, KNOB as f32);
                let room = rect.width as f32 - 2.0 * inset - sw - 12.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                // while it is held it shows what letting go sets it to
                let on = *on != held;
                let x = right - inset - sw;
                let back = match (on, lit) {
                    (true, _) => p.accent,
                    (false, true) => p.control_lit,
                    (false, false) => p.track,
                };
                out.fill(x, cy - sh / 2.0, sw, sh, sh / 2.0, back);
                let gap = (sh - knob) / 2.0;
                let kx = if on { x + sw - knob - gap } else { x + gap };
                out.knob(kx, cy - knob / 2.0, knob, p.knob);
            }
            Kind::Choice { value, options } => {
                let c = Panel::choice_rect(rect);
                let room = (c.left - rect.left) as f32 - inset - 12.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                let (x, y) = (c.left as f32, c.top as f32);
                let (cw, ch) = (c.width as f32, c.height as f32);
                let back = if lit { p.control_lit } else { p.control };
                out.fill(x, y, cw, ch, 7.0, back);
                out.ring(x, y, cw, ch, 7.0, p.line);
                // a value that is none of the options shows as it is
                let name = options
                    .iter()
                    .find(|(_, v)| v == value)
                    .map_or(value.as_str(), |(name, _)| name.as_str());
                out.text(name, x + 10.0, cy, TEXT, false, p.text, cw - 36.0, Cut::End);
                // an arrow up over an arrow down
                let ax = x + cw - 14.0;
                for way in [-1.0, 1.0] {
                    let points = [
                        (ax - 3.5, cy + way * 2.5),
                        (ax, cy + way * 6.0),
                        (ax + 3.5, cy + way * 2.5),
                    ];
                    out.line(&points, 1.4, p.dim);
                }
            }
            Kind::Slider { .. } => self.draw_slider(out, index, row, rect),
            Kind::Action => {
                let back = match (held, lit) {
                    (true, _) => p.select,
                    (false, true) => p.hover,
                    (false, false) => Color(0),
                };
                let w = rect.width as f32;
                out.fill(left + 4.0, top + 4.0, w - 8.0, height - 8.0, 6.0, back);
                let room = w - 2.0 * inset;
                out.text(
                    &row.label,
                    label_x,
                    cy,
                    TEXT,
                    false,
                    p.accent,
                    room,
                    Cut::End,
                );
            }
            Kind::Text(value) => {
                let label = out.width(&row.label, TEXT, false);
                let room = rect.width as f32 - 2.0 * inset;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                // a long path shows its end
                out.text_right(value, right - inset, cy, TEXT, p.dim, room - label - 16.0);
            }
        }
    }

    /// A slider's row: its label, its track up to where it stands, its knob and its value.
    fn draw_slider(&self, out: &mut Pen, index: usize, row: &Row, rect: Rect) {
        let Kind::Slider {
            value,
            min,
            max,
            unit,
            text,
            ..
        } = &row.kind
        else {
            return;
        };
        let p = self.palette;
        let lit = self.over(Spot::Row(index));
        let inset = INSET as f32;
        let right = rect.right() as f32;
        let cy = rect.top as f32 + rect.height as f32 / 2.0;
        let label_x = rect.left as f32 + inset;
        let room = TRACK_X as f32 - inset - 10.0;
        out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
        let moving = matches!(self.dragged, Some((dragged, _)) if dragged == index);
        let value = match self.dragged {
            Some((dragged, value)) if dragged == index => value,
            _ => *value,
        };
        let track = self.track(rect);
        let (x, tw) = (track.left as f32, track.width as f32);
        let span = (max - min).max(1);
        let part = (value - min).clamp(0, span) as f32 / span as f32;
        let at = x + (tw - 1.0) * part;
        out.fill(x, cy - 2.0, tw, 4.0, 2.0, p.track);
        out.fill(x, cy - 2.0, at - x, 4.0, 2.0, p.accent);
        let knob = KNOB as f32 + if moving || lit { 2.0 } else { 0.0 };
        out.knob(at - knob / 2.0, cy - knob / 2.0, knob, p.knob);
        let said = if text.is_empty() {
            format!("{value}{unit}")
        } else {
            text.clone()
        };
        let room = VALUE_W as f32;
        out.text_right(&said, right - inset, cy, SMALL, p.dim, room);
    }
}

/// Which end of a text that does not fit is left out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// Its end.
    End,
    /// Its start: for a path, whose end says most.
    Start,
}

/// Collects a panel's shapes: takes places in units and gives them in pixels, with the fonts
/// to measure text by.
struct Pen<'a> {
    shapes: Vec<Shape>,
    fonts: &'a mut UiFonts,
    scale: f32,
}

impl Pen<'_> {
    /// A place in units as a whole pixel: edges are sharp at any scale.
    fn px(&self, v: f32) -> f32 {
        (v * self.scale).round()
    }

    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds {
        let (left, top) = (self.px(x), self.px(y));
        Bounds::new(left, top, self.px(x + w) - left, self.px(y + h) - top)
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Box {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            color,
        });
    }

    /// A line of one pixel along the inside of a box's edge.
    fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shapes.push(Shape::Ring {
            at: self.bounds(x, y, w, h),
            radius: radius * self.scale,
            width: 1.0,
            color,
        });
    }

    /// A line of one pixel from `x`, `y`: `w` to the right, or `h` down.
    fn hair(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let (left, top) = (self.px(x), self.px(y));
        let at = if h == 0.0 {
            Bounds::new(left, top, self.px(x + w) - left, 1.0)
        } else {
            Bounds::new(left, top, 1.0, self.px(y + h) - top)
        };
        self.shapes.push(Shape::Box {
            at,
            radius: 0.0,
            color,
        });
    }

    fn line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        let s = self.scale;
        self.shapes.push(Shape::Line {
            points: points.iter().map(|(x, y)| (x * s, y * s)).collect(),
            width: width * s,
            color,
        });
    }

    /// A round knob of `size` at `x`, `y`, with its shadow under it and a line round it.
    fn knob(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let s = self.scale;
        let at = Bounds::new(x * s, y * s, size * s, size * s);
        self.shapes.push(Shape::Shadow {
            at: Bounds::new(at.x, at.y + s, at.w, at.h),
            radius: at.w / 2.0,
            blur: 2.5 * s,
            color: Color::rgb(0).alpha(90),
        });
        self.shapes.push(Shape::Box {
            at,
            radius: at.w / 2.0,
            color,
        });
        self.shapes.push(Shape::Ring {
            at,
            radius: at.w / 2.0,
            width: 1.0,
            color: Color::rgb(0).alpha(36),
        });
    }

    /// How wide `text` draws, in units.
    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.fonts.width(text, size * self.scale, bold) as f32 / self.scale
    }

    /// `text` from `x` to the right, the middle of its capitals at `cy`, in at most `room`.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
        cut: Cut,
    ) {
        self.write(text, x, cy, size, bold, color, room, cut, false);
    }

    /// `text` ending at `x`, in at most `room`; what does not fit is cut from its start.
    fn text_right(&mut self, text: &str, x: f32, cy: f32, size: f32, color: Color, room: f32) {
        self.write(text, x, cy, size, false, color, room, Cut::Start, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        text: &str,
        x: f32,
        cy: f32,
        size: f32,
        bold: bool,
        color: Color,
        room: f32,
        cut: Cut,
        right: bool,
    ) {
        let px = size * self.scale;
        let room = (room * self.scale).max(0.0) as i32;
        let (text, width) = fitted(self.fonts, text, px, bold, room, cut);
        let cap = self.fonts.cap_height(px, bold);
        let baseline = (cy * self.scale + cap as f32 / 2.0).round() as i32;
        let x = self.px(x) as i32 - if right { width } else { 0 };
        let over = (px * 1.25).ceil() as i32;
        let under = (px * 0.45).ceil() as i32;
        self.shapes.push(Shape::Text {
            text,
            x,
            baseline,
            px,
            bold,
            color,
            clip: Rect::new(x - 1, baseline - over, width + 3, over + under),
        });
    }
}

/// `text` as it fits in `room` pixels, with how wide it then is: all of it, or with an
/// ellipsis where the `cut` end is left out.
fn fitted(
    fonts: &mut UiFonts,
    text: &str,
    px: f32,
    bold: bool,
    room: i32,
    cut: Cut,
) -> (String, i32) {
    let width = fonts.width(text, px, bold);
    if width <= room {
        return (text.to_string(), width);
    }
    let letters: Vec<char> = text.chars().collect();
    for keep in (1..letters.len()).rev() {
        let short: String = match cut {
            Cut::End => {
                let kept: String = letters[..keep].iter().collect();
                format!("{}…", kept.trim_end())
            }
            Cut::Start => {
                let kept: String = letters[letters.len() - keep..].iter().collect();
                format!("…{}", kept.trim_start())
            }
        };
        let width = fonts.width(&short, px, bold);
        if width <= room {
            return (short, width);
        }
    }
    (String::new(), 0)
}
