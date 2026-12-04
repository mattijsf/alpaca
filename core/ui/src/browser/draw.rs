// SPDX-License-Identifier: GPL-3.0-or-later

//! A browser as shapes: its frame and title, the field, the four lists, the line at the
//! bottom with the buttons, and the corner it is sized by.

use super::{
    Browser, Menu, Pane, Rows, Spot, BACK, BOTTOM, FOOT_BOTTOM, GAP, GRIP, HEAD_PAD, HEAD_PICTURE,
    NAV, PAD, SIDES, SIDE_W, STATUS, TOP,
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
/// The size of the text of the compact layout's buttons and titles, for a finger.
const COMPACT_TEXT: f32 = 15.0;
const COMPACT_ROOT_TITLE: f32 = 20.0;
const COMPACT_SUB_TITLE: f32 = 18.0;
/// Corner radius of compact search bar, cards, and action buttons.
const COMPACT_RADIUS: f32 = 12.0;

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
            let mut at = self.rect(pane);
            if self.compact {
                at.left += self.transition_offset();
            }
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

    /// The compact layout as shapes: navigation bar (Back, screen title, Close), search bar
    /// underneath, the active list (gliding horizontally during a transition), and a separated
    /// bottom action bar with status and touch-sized buttons.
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
        self.draw_compact_nav(&mut out);
        self.draw_compact_search(&mut out, active);
        self.draw_lists(&mut out, active, rows);
        self.draw_note(&mut out);
        if self.front == Pane::Tracks {
            self.draw_head(&mut out, rows.cover.clone());
        }
        // Slim status footer along the bottom (no action buttons — those live in the overflow menu)
        let line = h - FOOT_BOTTOM as f32 - STATUS as f32 / 2.0;
        let room = w - 2.0 * SIDES as f32;
        let from = SIDES as f32;
        out.text(&self.status, from, line, TEXT, false, p.dim, room, Cut::End);
        self.draw_compact_menu(&mut out);
        out.shapes
    }

    /// Top navigation bar in compact mode: Back arrow (when drilled in), screen title, and Close.
    fn draw_compact_nav(&self, out: &mut Pen) {
        let p = self.palette;
        let has_back = self.front != Pane::Side;
        let cy = NAV as f32 / 2.0;

        // Back button (left arrow with shaft + chevron)
        let back_r = self.back_rect();
        let back_bg = if has_back && self.pressed == Some(Spot::Back) {
            p.control_lit
        } else {
            Color(0)
        };
        let back_ink = if has_back { p.text } else { Color(0) };
        out.fill(
            (SIDES - 6) as f32,
            ((NAV - BACK) / 2) as f32,
            BACK as f32,
            BACK as f32,
            COMPACT_RADIUS,
            back_bg,
        );
        let bcx = (SIDES - 6 + BACK / 2) as f32;
        out.line(
            &[
                (bcx + 1.0, cy - 6.5),
                (bcx - 5.5, cy),
                (bcx + 1.0, cy + 6.5),
            ],
            2.0,
            back_ink,
        );
        out.line(&[(bcx - 5.0, cy), (bcx + 7.0, cy)], 2.0, back_ink);

        // Screen title
        let title = match self.front {
            Pane::Side => self.title.as_str(),
            Pane::Artists => "Browse",
            Pane::Albums => "Albums",
            Pane::Tracks => self.head.as_ref().map_or("Tracks", |h| h.title.as_str()),
        };
        let title_size = if has_back {
            COMPACT_SUB_TITLE
        } else {
            COMPACT_ROOT_TITLE
        };
        let title_x = if has_back {
            (back_r.right() + 4) as f32
        } else {
            SIDES as f32
        };
        let overflow_r = self.overflow_rect();
        let title_room = (overflow_r.left as f32 - title_x - 10.0).max(0.0);
        out.text(
            title,
            title_x,
            cy,
            title_size,
            true,
            p.text,
            title_room,
            Cut::End,
        );

        // Overflow (⋮) menu button, left of Close
        let ov_bg = if self.pressed == Some(Spot::Overflow) || self.menu == Some(Menu::Bar) {
            p.control_lit
        } else {
            p.control
        };
        out.fill(
            overflow_r.left as f32,
            overflow_r.top as f32,
            overflow_r.width as f32,
            overflow_r.height as f32,
            overflow_r.width as f32 / 2.0,
            ov_bg,
        );
        let ocx = overflow_r.left as f32 + overflow_r.width as f32 / 2.0;
        let ocy = overflow_r.top as f32 + overflow_r.height as f32 / 2.0;
        for dy in [-5.5, 0.0, 5.5] {
            out.fill(ocx - 1.6, ocy + dy - 1.6, 3.2, 3.2, 1.6, p.text);
        }

        // Close button (always visible on top-right)
        let close_r = self.close_rect();
        let close_bg = if self.pressed == Some(Spot::Close) {
            p.control_lit
        } else {
            p.control
        };
        out.fill(
            close_r.left as f32,
            close_r.top as f32,
            close_r.width as f32,
            close_r.height as f32,
            close_r.width as f32 / 2.0,
            close_bg,
        );
        let ccx = close_r.left as f32 + close_r.width as f32 / 2.0;
        let ccy = close_r.top as f32 + close_r.height as f32 / 2.0;
        for side in [1.0, -1.0] {
            out.line(
                &[(ccx - 4.8, ccy - 4.8 * side), (ccx + 4.8, ccy + 4.8 * side)],
                1.8,
                p.text,
            );
        }
    }

    /// Compact search bar underneath the nav bar: magnifying glass icon, rounded surface,
    /// subtle border (accent only while actively searching), and a clear (×) button when non-empty.
    fn draw_compact_search(&mut self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let r = self.field_rect();
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = (r.width as f32, r.height as f32);
        let focused = active && self.searching;
        out.fill(x, y, w, h, COMPACT_RADIUS, p.card);
        out.ring(
            x,
            y,
            w,
            h,
            COMPACT_RADIUS,
            if focused { p.accent } else { p.edge },
        );
        // Magnifying glass icon on the left
        let cy = y + h / 2.0;
        let gx = x + 17.5;
        let gy = cy - 1.0;
        out.ring(gx - 5.0, gy - 5.0, 10.0, 10.0, 5.0, p.dim);
        out.line(&[(gx + 3.5, gy + 3.5), (gx + 7.2, gy + 7.2)], 1.6, p.dim);

        // Text or placeholder with generous padding after the icon and before the clear button
        let raw = self.field.text();
        let clear_r = self.clear_search_rect();
        let right_pad = if clear_r.width > 0 {
            clear_r.width as f32
        } else {
            14.0
        };
        let text_left = x + 36.0;
        let room = (x + w - right_pad - text_left).max(0.0);
        let (said, color) = if raw.is_empty() {
            (self.placeholder.as_str(), p.dim)
        } else {
            (raw, p.text)
        };
        let drawn = out.text(
            said,
            text_left,
            cy,
            COMPACT_TEXT - 1.0,
            false,
            color,
            room,
            Cut::End,
        );

        // Caret only while actively searching and on the visible half of its blink cycle
        let caret_x = if raw.is_empty() {
            text_left
        } else {
            (text_left + drawn + 1.0).min(text_left + room)
        };
        let caret_color = if focused && self.caret_shown {
            p.text
        } else {
            Color(0)
        };
        out.fill(caret_x, y + 9.0, 1.5, h - 18.0, 0.5, caret_color);

        // Clear (×) button on the right when non-empty
        let clear_ink = if clear_r.width > 0 { p.dim } else { Color(0) };
        let cx = clear_r.left as f32 + clear_r.width as f32 / 2.0;
        let ccy = clear_r.top as f32 + clear_r.height as f32 / 2.0;
        for side in [1.0, -1.0] {
            out.line(
                &[(cx - 4.2, ccy - 4.2 * side), (cx + 4.2, ccy + 4.2 * side)],
                1.6,
                clear_ink,
            );
        }
    }

    /// Dropdown overflow menu in compact mode (top bar: Play All / Enqueue All / Extra;
    /// per-track: Play / Enqueue). Always emits a constant number of shapes for damage-diffing.
    fn draw_compact_menu(&self, out: &mut Pen) {
        let p = self.palette;
        let menu = self.menu_rect();
        let open = self.menu.is_some() && menu.width > 0;
        let bg = if open { p.card } else { Color(0) };
        let ring = if open { p.edge } else { Color(0) };
        out.fill(
            menu.left as f32,
            menu.top as f32,
            menu.width as f32,
            menu.height as f32,
            COMPACT_RADIUS,
            bg,
        );
        out.ring(
            menu.left as f32,
            menu.top as f32,
            menu.width as f32,
            menu.height as f32,
            COMPACT_RADIUS,
            ring,
        );
        let labels = match self.menu {
            Some(Menu::Track { .. }) => ["Play", "Enqueue", ""],
            _ => [
                "Play All",
                "Enqueue All",
                self.extra.as_deref().unwrap_or(""),
            ],
        };
        for (i, label) in labels.iter().enumerate() {
            let item = self.menu_item_rect(i);
            let visible = open && item.width > 0;
            let row_bg = if visible && self.pressed == Some(Spot::MenuItem(i)) {
                p.control_lit
            } else {
                Color(0)
            };
            out.fill(
                item.left as f32 + 6.0,
                item.top as f32 + 2.0,
                (item.width as f32 - 12.0).max(0.0),
                (item.height as f32 - 4.0).max(0.0),
                8.0,
                row_bg,
            );
            let ink = if visible { p.text } else { Color(0) };
            let text = if visible { *label } else { "" };
            let room = (item.width as f32 - 32.0).max(0.0);
            out.text(
                text,
                item.left as f32 + 16.0,
                item.top as f32 + item.height as f32 / 2.0,
                COMPACT_TEXT,
                false,
                ink,
                room,
                Cut::End,
            );
        }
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
        let (p, mut r) = (self.palette, self.head_rect());
        if self.compact {
            r.left += self.transition_offset();
        }
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = (r.width as f32, r.height as f32);
        let radius = if self.compact {
            COMPACT_RADIUS
        } else {
            SMALL_RADIUS
        };
        out.fill(x, y, w, h, radius, p.card);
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
