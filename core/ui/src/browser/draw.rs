// SPDX-License-Identifier: GPL-3.0-or-later

//! A browser as shapes: its frame and title, the field, the four lists, the line at the
//! bottom with the buttons, and the corner it is sized by.

use super::{
    Browser, Pane, Rows, Spot, BACK, BAR, BOTTOM, FOOT, GAP, GRIP, HEAD_PAD, HEAD_PICTURE, PAD,
    SIDES, SIDE_W, STATUS, TOP,
};
use crate::paint::{Color, Shape};
use crate::parts;
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;

/// How round the window's corners are, and those of its buttons.
const RADIUS: f32 = 10.0;
const SMALL_RADIUS: f32 = 6.0;
/// The sizes of the text.
const TEXT: f32 = 13.0;
const TITLE: f32 = 14.0;
const HEAD_TITLE: f32 = 17.0;
/// How far under the top of the tracks their note stands, at most.
const NOTE_DOWN: f32 = 84.0;
/// The size of the text of the compact layout's buttons and line, for a finger.
const COMPACT_TEXT: f32 = 15.0;

/// What gives a row's picture.
type Cover<'a> = &'a dyn Fn(usize) -> Option<std::sync::Arc<crate::paint::Picture>>;

/// What gives a list's row.
type Row<'a> = &'a dyn Fn(usize) -> Vec<String>;

impl Browser {
    /// What the window shows now, as shapes for a canvas of [`Browser::pixels`] at `scale`
    /// pixels a unit. `active` says whether the keys go to it: only then the caret shows
    /// and the row chosen in the list the keys go to is lit. `rows` gives the rows of the
    /// lists, and is asked for those that show ([`Browser::shown`]). A window of one size
    /// always gives as many shapes, so that only what changed is drawn again
    /// ([`crate::paint::damage`]).
    pub fn draw(
        &mut self,
        fonts: &mut UiFonts,
        active: bool,
        scale: f32,
        rows: &Rows,
    ) -> Vec<Shape> {
        if self.compact {
            return self.draw_compact(fonts, active, scale, rows);
        }
        let p = self.palette;
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let mut out = Pen {
            shapes: Vec::new(),
            fonts,
            scale,
        };
        out.fill(0.0, 0.0, w, h, RADIUS, p.window);
        // the title over the list down the side, as that list's heading
        let ink = if active { p.text } else { p.dim };
        let from = if self.close_left {
            18.0 + 12.0 + 12.0
        } else {
            PAD as f32 + 4.0
        };
        let cy = TOP as f32 / 2.0;
        out.text(
            &self.title,
            from,
            cy,
            TITLE,
            true,
            ink,
            SIDE_W as f32,
            Cut::End,
        );
        let over = self.over(Spot::Close);
        parts::close(
            &mut out,
            self.close_rect(),
            self.close_left,
            over,
            active,
            &p,
        );
        let shown = parts::Shown {
            field: &self.field,
            placeholder: &self.placeholder,
            active,
            masked: false,
        };
        parts::field(&mut out, self.field_rect(), &shown, &mut self.scroll, &p);

        self.draw_lists(&mut out, active, rows);
        self.draw_note(&mut out);
        self.draw_head(&mut out, rows.cover.clone());
        self.draw_bottom(&mut out);
        // the line around the window, over all of it
        out.ring(0.0, 0.0, w, h, RADIUS, p.edge);
        out.shapes
    }

    /// The lists that show, each with the rows `rows` gives. The list the keys go to has a
    /// line around it on a desktop, also with no row chosen.
    fn draw_lists(&mut self, out: &mut Pen, active: bool, rows: &Rows) {
        let p = self.palette;
        let lists: [(Pane, Row); 4] = [
            (Pane::Side, rows.side),
            (Pane::Artists, rows.artists),
            (Pane::Albums, rows.albums),
            (Pane::Tracks, rows.tracks),
        ];
        for (pane, row) in lists {
            if !self.panes().contains(&pane) {
                continue;
            }
            let over = match self.hover {
                Some(Spot::In(at, hit)) if at == pane && self.pressed.is_none() => Some(hit),
                _ => None,
            };
            let lit = active && self.focus == pane;
            let none: Cover = &|_| None;
            let pictures = match pane {
                Pane::Albums => rows.covers,
                Pane::Tracks => rows.thumbs,
                _ => none,
            };
            let at = self.rect(pane);
            self.list_mut(pane)
                .draw(out, at, &p, (lit, over), row, pictures);
            let ring = if lit && !self.compact {
                p.accent.alpha(150)
            } else {
                Color(0)
            };
            let (x, y) = (at.left as f32, at.top as f32);
            out.ring(x, y, at.width as f32, at.height as f32, 6.0, ring);
        }
    }

    /// The compact layout as shapes: Back and the field along the top, the list in front
    /// under them, and the line and the buttons along the bottom. A window of one size
    /// with one list in front always gives as many shapes.
    fn draw_compact(
        &mut self,
        fonts: &mut UiFonts,
        active: bool,
        scale: f32,
        rows: &Rows,
    ) -> Vec<Shape> {
        let p = self.palette;
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let mut out = Pen {
            shapes: Vec::new(),
            fonts,
            scale,
        };
        out.fill(0.0, 0.0, w, h, 0.0, p.window);
        // Back, as a mark pointing left; not there at the places
        let ink = if self.front == Pane::Side {
            Color(0)
        } else {
            p.text
        };
        let (cx, cy) = ((SIDES + BACK / 2) as f32, BAR as f32 / 2.0);
        let mark = [(cx + 4.0, cy - 8.0), (cx - 4.0, cy), (cx + 4.0, cy + 8.0)];
        out.line(&mark, 2.0, ink);
        let shown = parts::Shown {
            field: &self.field,
            placeholder: &self.placeholder,
            active,
            masked: false,
        };
        parts::field(&mut out, self.field_rect(), &shown, &mut self.scroll, &p);
        self.draw_lists(&mut out, active, rows);
        self.draw_note(&mut out);
        if self.front == Pane::Tracks {
            self.draw_head(&mut out, rows.cover.clone());
        }
        // the line over the buttons, and the buttons sharing the width
        let line = h - (FOOT + STATUS / 2) as f32;
        let room = w - 2.0 * SIDES as f32;
        let from = SIDES as f32 + 4.0;
        out.text(&self.status, from, line, TEXT, false, p.dim, room, Cut::End);
        self.draw_buttons(&mut out, COMPACT_TEXT);
        out.shapes
    }

    /// What the place of the tracks says while there are none ([`Browser::note`]), in
    /// the middle under the titles. Always one shape.
    fn draw_note(&self, out: &mut Pen) {
        let at = self.rect(super::Pane::Tracks);
        let says = if self.tracks.count() == 0 {
            self.note.as_str()
        } else {
            ""
        };
        let room = (at.width - 2 * PAD).max(0) as f32;
        let wide = out.width(says, TEXT, false).min(room);
        let x = at.left as f32 + (at.width as f32 - wide) / 2.0;
        let y = at.top as f32 + (at.height as f32 / 2.0).min(NOTE_DOWN);
        out.text(says, x, y, TEXT, false, self.palette.dim, room, Cut::End);
    }

    /// The card over the tracks that says what they are of. Nothing without one.
    fn draw_head(&self, out: &mut Pen, cover: Option<std::sync::Arc<crate::paint::Picture>>) {
        let Some(head) = self.head.as_ref() else {
            return;
        };
        let (p, r) = (self.palette, self.head_rect());
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = (r.width as f32, r.height as f32);
        out.fill(x, y, w, h, SMALL_RADIUS, p.card);
        let pad = HEAD_PAD as f32;
        let side = if head.pictured {
            HEAD_PICTURE as f32
        } else {
            0.0
        };
        // with no cover yet, or none, two soft colors picked by what the card names
        match cover {
            None if head.pictured => {
                let tint = crate::tint::of(&head.title, crate::tint::dark(p.card));
                out.gradient((x + pad, y + pad, side, side), 5.0, tint);
            }
            cover => out.image(x + pad, y + pad, side, side, 5.0, cover, p.control),
        }
        let from = x + pad + if head.pictured { side + 12.0 } else { 6.0 };
        let room = (x + w - pad - from).max(0.0);
        let middle = y + h / 2.0;
        // the title alone stands in the middle
        let lone = head.detail.is_empty();
        let cy = if lone { middle } else { middle - 10.0 };
        out.text(
            &head.title,
            from,
            cy,
            HEAD_TITLE,
            true,
            p.text,
            room,
            Cut::End,
        );
        out.text(
            &head.detail,
            from,
            middle + 11.0,
            TEXT,
            false,
            p.dim,
            room,
            Cut::End,
        );
    }

    /// The line at the bottom, the buttons and the corner the window is sized by.
    fn draw_bottom(&self, out: &mut Pen) {
        let p = self.palette;
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let left = (PAD + SIDE_W + GAP) as f32 + 4.0;
        let cy = h - BOTTOM as f32 / 2.0;
        let extra = self.extra.as_deref();
        let first = if extra.is_some() {
            self.extra_rect()
        } else {
            self.button_rect(true)
        };
        let room = first.left as f32 - left - GAP as f32;
        out.text(&self.status, left, cy, TEXT, false, p.dim, room, Cut::End);
        self.draw_buttons(out, TEXT);
        // three short lines across the corner
        let lit = self.over(Spot::Grip) || self.pressed == Some(Spot::Grip);
        let ink = if lit { p.text } else { p.dim.alpha(150) };
        let reach = GRIP as f32 - 4.0;
        for step in [0.0, 4.0, 8.0] {
            let ends = [(w - 5.0, h - reach + step), (w - reach + step, h - 5.0)];
            out.line(&ends, 1.1, ink);
        }
    }

    /// The buttons, their words `size` large: the one the place offers, Play, Enqueue.
    fn draw_buttons(&self, out: &mut Pen, size: f32) {
        let p = self.palette;
        let extra = self.extra.as_deref();
        let buttons = [
            (Spot::Extra, extra, self.extra_rect()),
            (Spot::Play, Some("Play"), self.button_rect(true)),
            (Spot::Enqueue, Some("Enqueue"), self.button_rect(false)),
        ];
        for (spot, says, r) in buttons {
            let Some(says) = says else {
                continue;
            };
            let (play, over) = (spot == Spot::Play, self.over(spot));
            let face = match (play, over) {
                (true, _) => p.accent,
                (false, true) => p.control_lit,
                (false, false) => p.control,
            };
            let (x, y) = (r.left as f32, r.top as f32);
            let (bw, bh) = (r.width as f32, r.height as f32);
            out.fill(x, y, bw, bh, SMALL_RADIUS, face);
            // the button that plays lightens under the mouse
            let shine = if play && over { p.hover } else { Color(0) };
            out.fill(x, y, bw, bh, SMALL_RADIUS, shine);
            let wide = out.width(says, size, false);
            let ink = if play { p.knob } else { p.text };
            let at = (x + (bw - wide) / 2.0, y + bh / 2.0);
            out.text(says, at.0, at.1, size, false, ink, bw, Cut::End);
        }
    }
}
