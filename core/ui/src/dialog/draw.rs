// SPDX-License-Identifier: GPL-3.0-or-later

//! A dialog as shapes: its frame and title, the field with its caret and selection, the
//! list and the buttons.

use super::{
    Dialog, Entry, Spot, CLOSE_DOT, FIELD_H, HINT_H, INSET, PAD, RADIUS, ROWS, ROW_H, SMALL_RADIUS,
    TEXT, TITLE, TOP, WIDTH,
};
use crate::paint::{Bounds, Color, Shape};
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;
use crate::Rect;

impl Dialog {
    /// What the dialog shows now, as shapes for a canvas of [`Dialog::pixels`] at `scale`
    /// pixels a unit. `active` says whether the keys go to it: only then the caret shows.
    /// `row` gives the list's row at a place, and is asked for the rows that show. A
    /// dialog always gives as many shapes, so that only what changed is drawn again
    /// ([`crate::paint::damage`]).
    pub fn draw(
        &mut self,
        fonts: &mut UiFonts,
        active: bool,
        scale: f32,
        row: &dyn Fn(usize) -> Entry,
    ) -> Vec<Shape> {
        let p = self.palette;
        let (w, h) = self.size();
        let (w, h) = (w as f32, h as f32);
        let mut out = Pen {
            shapes: Vec::new(),
            fonts,
            scale,
        };
        out.fill(0.0, 0.0, w, h, RADIUS, p.window);
        let title = if active { p.text } else { p.dim };
        let wide = out.width(&self.title, TITLE, true);
        let top = TOP as f32 / 2.0;
        out.text(
            &self.title,
            (w - wide) / 2.0,
            top,
            TITLE,
            true,
            title,
            w,
            Cut::End,
        );
        self.draw_close(&mut out, active);
        let room = (WIDTH - 2 * PAD) as f32;
        let hint_y = TOP as f32 + (HINT_H as f32 - 6.0) / 2.0;
        out.text(
            &self.hint,
            PAD as f32,
            hint_y,
            TEXT,
            false,
            p.dim,
            room,
            Cut::End,
        );
        self.draw_field(&mut out, active);
        if self.rows.is_some() {
            self.draw_list(&mut out, row);
        }
        self.draw_buttons(&mut out);
        // the line around the dialog, over all of it
        out.ring(0.0, 0.0, w, h, RADIUS, p.edge);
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
        let round = if self.close_left {
            CLOSE_DOT as f32 / 2.0
        } else {
            7.0
        };
        out.fill(x, y, size, size, round, back);
        for side in [1.0, -1.0] {
            let ends = [
                (cx - reach, cy - reach * side),
                (cx + reach, cy + reach * side),
            ];
            out.line(&ends, width, cross);
        }
    }

    /// The field: its box, the selection, the text or what an empty field shows, and the
    /// caret. A text longer than the field is moved left as far as the caret needs.
    fn draw_field(&mut self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let s = out.scale;
        let r = Dialog::field_rect();
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = (r.width as f32, FIELD_H as f32);
        out.fill(x, y, w, h, SMALL_RADIUS, p.card);
        out.ring(
            x,
            y,
            w,
            h,
            SMALL_RADIUS,
            if active { p.accent } else { p.edge },
        );

        let px = TEXT * s;
        let left = out.px(x + INSET as f32) as i32;
        let room = out.px(w - 2.0 * INSET as f32) as i32;
        let text = self.field.text().to_string();
        let at = |fonts: &mut UiFonts, place: usize| fonts.width(&text[..place], px, false);
        let caret = at(out.fonts, self.field.caret());
        self.scroll = self.scroll.clamp((caret - room).max(0), caret);
        let start = left - self.scroll;
        let (from, to) = self.field.selection();
        let (a, b) = (at(out.fonts, from), at(out.fonts, to));
        let (top, tall) = (out.px(y + 6.0), out.px(h - 12.0));
        let lit = (start + a).max(left);
        let lit_to = (start + b).min(left + room);
        out.shapes.push(Shape::Box {
            at: Bounds::new(lit as f32, top, (lit_to - lit).max(0) as f32, tall),
            radius: 2.0 * s,
            color: p.accent.alpha(96),
        });
        let (shown, color) = if text.is_empty() {
            (self.placeholder.clone(), p.dim)
        } else {
            (text, p.text)
        };
        let cap = out.fonts.cap_height(px, false);
        out.shapes.push(Shape::Text {
            text: shown,
            x: start,
            baseline: ((y + h / 2.0) * s + cap as f32 / 2.0).round() as i32,
            px,
            bold: false,
            color,
            clip: Rect::new(left, top as i32, room, tall as i32),
        });
        // the caret, where nothing is selected
        let caret_x = (start + caret) as f32;
        let seen = active && from == to;
        out.shapes.push(Shape::Box {
            at: Bounds::new(caret_x, top, s.max(1.0).round(), tall),
            radius: 0.0,
            color: if seen { p.text } else { Color(0) },
        });
    }

    /// The list: the rows that show, the chosen one marked, and at its right edge where
    /// they are in the whole of it.
    fn draw_list(&self, out: &mut Pen, row: &dyn Fn(usize) -> Entry) {
        let p = self.palette;
        let list = Dialog::list_rect();
        let (x, y) = (list.left as f32, list.top as f32);
        let (w, h) = (list.width as f32, list.height as f32);
        out.fill(x, y, w, h, SMALL_RADIUS, p.card);
        let count = self.rows.unwrap_or(0);
        let (first, showing) = self.shown();
        for n in 0..ROWS {
            let at = first + n;
            let there = n < showing;
            let entry = if there { row(at) } else { Entry::default() };
            let top = y + (n as i32 * ROW_H) as f32;
            let chosen = there && at == self.chosen;
            let back = match (chosen, there && self.over(Spot::Row(at))) {
                (true, _) => p.accent,
                (false, true) => p.hover,
                (false, false) => Color(0),
            };
            out.fill(x + 3.0, top + 1.0, w - 6.0, ROW_H as f32 - 2.0, 4.0, back);
            let cy = top + ROW_H as f32 / 2.0;
            let aside = out.width(&entry.aside, TEXT, false);
            let inset = INSET as f32;
            let room = w - 2.0 * inset - aside - 12.0;
            let (ink, faint) = if chosen {
                (p.knob, p.knob)
            } else {
                (p.text, p.dim)
            };
            out.text(&entry.text, x + inset, cy, TEXT, false, ink, room, Cut::End);
            out.text_right(
                &entry.aside,
                x + w - inset - 4.0,
                cy,
                TEXT,
                faint,
                aside + 2.0,
            );
        }
        // where the rows shown are in the whole list, when there are more than show
        let more = count > ROWS;
        let track = h - 8.0;
        let part = if more {
            (ROWS as f32 / count as f32 * track).max(18.0)
        } else {
            0.0
        };
        let down = if more {
            (track - part) * first as f32 / (count - ROWS) as f32
        } else {
            0.0
        };
        let bar = if more { p.dim.alpha(110) } else { Color(0) };
        out.fill(x + w - 6.0, y + 4.0 + down, 3.0, part, 1.5, bar);
    }

    fn draw_buttons(&self, out: &mut Pen) {
        let p = self.palette;
        for (done, says) in [(true, self.done.as_str()), (false, "Cancel")] {
            let r = self.button_rect(done);
            let spot = if done { Spot::Done } else { Spot::Cancel };
            let over = self.over(spot);
            let face = match (done, over) {
                (true, _) => p.accent,
                (false, true) => p.control_lit,
                (false, false) => p.control,
            };
            let (x, y) = (r.left as f32, r.top as f32);
            let (w, h) = (r.width as f32, r.height as f32);
            out.fill(x, y, w, h, SMALL_RADIUS, face);
            // the button that takes the answer lightens under the mouse
            let shine = if done && over { p.hover } else { Color(0) };
            out.fill(x, y, w, h, SMALL_RADIUS, shine);
            let wide = out.width(says, TEXT, false);
            let ink = if done { p.knob } else { p.text };
            let cy = y + h / 2.0;
            out.text(
                says,
                x + (w - wide) / 2.0,
                cy,
                TEXT,
                false,
                ink,
                w,
                Cut::End,
            );
        }
    }
}
