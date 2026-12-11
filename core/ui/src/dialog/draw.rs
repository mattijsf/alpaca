// SPDX-License-Identifier: GPL-3.0-or-later

//! A dialog as shapes: its frame and title, the field with its caret and selection, the
//! list and the buttons.

use super::{
    Dialog, Entry, Spot, HINT_H, INSET, LABEL_H, PAD, RADIUS, ROWS, ROW_H, SMALL_RADIUS, STATUS_H,
    TEXT, TITLE, TOP, WIDTH,
};
use crate::paint::{Color, Shape};
use crate::parts;
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;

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
        if self.inputs.is_empty() {
            self.draw_field(&mut out, active);
            if self.rows.is_some() {
                self.draw_list(&mut out, row);
            }
        } else {
            self.draw_inputs(&mut out, active);
        }
        self.draw_buttons(&mut out);
        // the line around the dialog, over all of it
        out.ring(0.0, 0.0, w, h, RADIUS, p.edge);
        out.shapes
    }

    fn draw_close(&self, out: &mut Pen, active: bool) {
        let over = self.over(Spot::Close);
        parts::close(
            out,
            self.close_rect(),
            self.close_left,
            over,
            active,
            &self.palette,
        );
    }

    /// The field: its box, the selection, the text or what an empty field shows, and the
    /// caret. A text longer than the field is moved left as far as the caret needs.
    fn draw_field(&mut self, out: &mut Pen, active: bool) {
        let shown = parts::Shown {
            field: &self.field,
            placeholder: &self.placeholder,
            active,
            masked: false,
        };
        parts::field(
            out,
            Dialog::field_rect(),
            &shown,
            &mut self.scroll,
            &self.palette,
        );
    }

    /// Labeled form inputs and the status line under them.
    fn draw_inputs(&mut self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let room = (WIDTH - 2 * PAD) as f32;
        let focus = self.active_input;
        for (index, input) in self.inputs.iter_mut().enumerate() {
            let label_y = Dialog::input_label_top(index) as f32 + LABEL_H as f32 / 2.0 - 1.0;
            out.text(
                &input.label,
                PAD as f32,
                label_y,
                TEXT,
                false,
                p.text,
                room,
                Cut::End,
            );
            let shown = parts::Shown {
                field: &input.field,
                placeholder: &input.placeholder,
                active: active && index == focus && !self.busy,
                masked: input.secret,
            };
            parts::field(
                out,
                Dialog::input_rect(index),
                &shown,
                &mut input.scroll,
                &p,
            );
        }
        let status_y = self.status_top() as f32 + STATUS_H as f32 / 2.0;
        out.text(
            &self.status,
            PAD as f32,
            status_y,
            TEXT,
            false,
            p.dim,
            room,
            Cut::End,
        );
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
            if !done && !self.cancel {
                continue;
            }
            let r = self.button_rect(done);
            let spot = if done { Spot::Done } else { Spot::Cancel };
            let over = self.over(spot) && !(done && self.busy);
            let face = match (done, self.busy, over) {
                (true, true, _) => p.control,
                (true, false, _) => p.accent,
                (false, _, true) => p.control_lit,
                (false, _, false) => p.control,
            };
            let (x, y) = (r.left as f32, r.top as f32);
            let (w, h) = (r.width as f32, r.height as f32);
            out.fill(x, y, w, h, SMALL_RADIUS, face);
            // the button that takes the answer lightens under the mouse
            let shine = if done && over { p.hover } else { Color(0) };
            out.fill(x, y, w, h, SMALL_RADIUS, shine);
            let wide = out.width(says, TEXT, false);
            let ink = match (done, self.busy) {
                (true, true) => p.dim,
                (true, false) => p.knob,
                (false, _) => p.text,
            };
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
