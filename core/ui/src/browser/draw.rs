// SPDX-License-Identifier: GPL-3.0-or-later

//! A browser as shapes: its frame and title, the field, the four lists, the line at the
//! bottom with the buttons, and the corner it is sized by.

use super::{
    Browser, Menu, Pane, Rows, Spot, BACK, BOTTOM, COMPACT_HEAD_COVER, GAP, GRIP, HEAD_PAD,
    HEAD_PICTURE, MAX_CHIPS, MAX_MENU_ITEMS, NAV, PAD, SIDES, SIDE_W, TOP,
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

/// Scales `color`'s alpha channel by `alpha` (`0.0..=1.0`).
fn fade(color: Color, alpha: f32) -> Color {
    let a = ((color.a() as f32) * alpha.clamp(0.0, 1.0) + 0.5) as u32;
    Color((a << 24) | (color.0 & 0x00ff_ffff))
}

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
        self.draw_compact_chips(&mut out);
        self.draw_lists(&mut out, active, rows);
        self.draw_note(&mut out);
        if self.front == Pane::Tracks {
            self.draw_head(&mut out, rows.cover.clone());
        }
        self.draw_compact_menu(&mut out);
        out.shapes
    }

    /// Top navigation bar in compact mode: Source switcher pill on root views (or Back + title
    /// when drilled in), and Search (⌕), Overflow (⋮), and Close (×) on the right.
    fn draw_compact_nav(&self, out: &mut Pen) {
        let p = self.palette;
        let has_back = !self.at_root();
        let has_source = !has_back && !self.sources.is_empty();
        let cy = NAV as f32 / 2.0;

        // Back button (left arrow with shaft + chevron), visible when drilled in
        let back_r = self.back_rect();
        let back_bg = if has_back && self.pressed == Some(Spot::Back) {
            p.control_lit
        } else if has_back {
            p.control
        } else {
            Color(0)
        };
        let back_ink = if has_back { p.text } else { Color(0) };
        out.fill(
            (SIDES - 4) as f32,
            ((NAV - BACK) / 2) as f32,
            BACK as f32,
            BACK as f32,
            BACK as f32 / 2.0,
            back_bg,
        );
        let bcx = (SIDES - 4 + BACK / 2) as f32;
        out.line(
            &[
                (bcx + 1.0, cy - 6.0),
                (bcx - 5.0, cy),
                (bcx + 1.0, cy + 6.0),
            ],
            1.9,
            back_ink,
        );
        out.line(&[(bcx - 4.5, cy), (bcx + 6.5, cy)], 1.9, back_ink);

        // Source switcher pill on root views (This Phone ▾)
        let src_r = self.source_rect();
        let src_bg = if has_source
            && (self.pressed == Some(Spot::Source) || self.menu == Some(Menu::Sources))
        {
            p.control_lit
        } else if has_source {
            p.control
        } else {
            Color(0)
        };
        out.fill(
            src_r.left as f32,
            src_r.top as f32,
            src_r.width as f32,
            src_r.height as f32,
            src_r.height as f32 / 2.0,
            src_bg,
        );
        let src_ink = if has_source { p.text } else { Color(0) };
        let src_label = if has_source {
            self.active_source_label()
        } else {
            ""
        };
        let src_room = (src_r.width as f32 - 34.0).max(0.0);
        out.text(
            src_label,
            src_r.left as f32 + 14.0,
            cy,
            13.5,
            true,
            src_ink,
            src_room,
            Cut::End,
        );
        let chx = src_r.right() as f32 - 14.0;
        let chev_ink = if has_source { p.dim } else { Color(0) };
        out.line(
            &[
                (chx - 3.5, cy - 1.5),
                (chx, cy + 2.0),
                (chx + 3.5, cy - 1.5),
            ],
            1.5,
            chev_ink,
        );

        // Screen title (shown when drilled in, or on root when no source switcher is present)
        let show_title = has_back || !has_source;
        let title = match (show_title, has_back) {
            (false, _) => "",
            (true, false) => self.title.as_str(),
            (true, true) => match self.front {
                Pane::Side => self.title.as_str(),
                Pane::Artists => "Browse",
                Pane::Albums => "Albums",
                Pane::Tracks => self.head.as_ref().map_or("Tracks", |h| h.title.as_str()),
            },
        };
        let title_size = if has_back {
            COMPACT_SUB_TITLE - 1.0
        } else {
            COMPACT_ROOT_TITLE
        };
        let title_x = if has_back {
            (back_r.right() + 8) as f32
        } else {
            SIDES as f32
        };
        let search_r = self.search_toggle_rect();
        let title_room = (search_r.left as f32 - title_x - 10.0).max(0.0);
        out.text(
            title,
            title_x,
            cy,
            title_size,
            true,
            if show_title { p.text } else { Color(0) },
            title_room,
            Cut::End,
        );

        self.draw_compact_nav_actions(out);
    }

    /// Top-right action buttons in the compact navigation bar: Search toggle, Overflow, Close.
    fn draw_compact_nav_actions(&self, out: &mut Pen) {
        let p = self.palette;
        let search_r = self.search_toggle_rect();
        let search_bg = if self.pressed == Some(Spot::SearchToggle) || self.search_open {
            p.control_lit
        } else {
            p.control
        };
        out.fill(
            search_r.left as f32,
            search_r.top as f32,
            search_r.width as f32,
            search_r.height as f32,
            search_r.width as f32 / 2.0,
            search_bg,
        );
        let scx = search_r.left as f32 + search_r.width as f32 / 2.0 - 1.0;
        let scy = search_r.top as f32 + search_r.height as f32 / 2.0 - 1.0;
        let search_ink = if self.search_open { p.accent } else { p.text };
        out.ring(scx - 4.8, scy - 4.8, 9.6, 9.6, 4.8, search_ink);
        out.line(
            &[(scx + 3.4, scy + 3.4), (scx + 6.8, scy + 6.8)],
            1.7,
            search_ink,
        );

        // Overflow (⋮) menu button, left of Close
        let overflow_r = self.overflow_rect();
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
        for dy in [-5.0, 0.0, 5.0] {
            out.fill(ocx - 1.5, ocy + dy - 1.5, 3.0, 3.0, 1.5, p.text);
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
                &[(ccx - 4.6, ccy - 4.6 * side), (ccx + 4.6, ccy + 4.6 * side)],
                1.8,
                p.text,
            );
        }
    }

    /// Collapsible pill search bar underneath the nav bar (animated via `search_progress`).
    fn draw_compact_search(&mut self, out: &mut Pen, active: bool) {
        let p = self.palette;
        let t = self.search_progress;
        let open = t > 0.01;
        let wide = (self.size.0 - 2 * SIDES).max(0);
        let x = SIDES as f32;
        let slide = (1.0 - t) * 14.0;
        let y = (NAV + (super::SEARCH - super::BAR_FIELD) / 2) as f32 - slide;
        let w = if open { wide as f32 } else { 0.0 };
        let h = if open { super::BAR_FIELD as f32 } else { 0.0 };
        let radius = h / 2.0;
        let focused = self.search_open && open && active && self.searching;
        out.fill(
            x,
            y,
            w,
            h,
            radius,
            if open { fade(p.card, t) } else { Color(0) },
        );
        out.ring(
            x,
            y,
            w,
            h,
            radius,
            if !open {
                Color(0)
            } else if focused {
                fade(p.accent, t)
            } else {
                fade(p.edge, t)
            },
        );
        let cy = y + h / 2.0;
        let gx = x + 17.5;
        let gy = cy - 1.0;
        let icon_ink = if open { fade(p.dim, t) } else { Color(0) };
        out.ring(gx - 5.0, gy - 5.0, 10.0, 10.0, 5.0, icon_ink);
        out.line(&[(gx + 3.5, gy + 3.5), (gx + 7.2, gy + 7.2)], 1.6, icon_ink);

        let raw = self.field.text();
        let clear_r = self.clear_search_rect();
        let right_pad = if clear_r.width > 0 {
            clear_r.width as f32
        } else {
            14.0
        };
        let text_left = x + 36.0;
        let room = (x + w - right_pad - text_left).max(0.0);
        let (said, color) = if !open {
            ("", Color(0))
        } else if raw.is_empty() {
            (self.placeholder.as_str(), fade(p.dim, t))
        } else {
            (raw, fade(p.text, t))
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

        let caret_x = if raw.is_empty() {
            text_left
        } else {
            (text_left + drawn + 1.0).min(text_left + room)
        };
        let caret_color = if focused && self.caret_shown {
            fade(p.text, t)
        } else {
            Color(0)
        };
        out.fill(caret_x, y + 9.0, 1.5, (h - 18.0).max(0.0), 0.5, caret_color);

        let clear_ink = if open && clear_r.width > 0 {
            fade(p.dim, t)
        } else {
            Color(0)
        };
        let cx = clear_r.left as f32 + clear_r.width as f32 / 2.0;
        let ccy = clear_r.top as f32 + clear_r.height as f32 / 2.0 - slide;
        for side in [1.0, -1.0] {
            out.line(
                &[(cx - 4.2, ccy - 4.2 * side), (cx + 4.2, ccy + 4.2 * side)],
                1.6,
                clear_ink,
            );
        }
    }

    /// Horizontally scrollable filter chip strip on compact root views.
    fn draw_compact_chips(&self, out: &mut Pen) {
        let p = self.palette;
        let alpha = (1.0 - self.search_progress).clamp(0.0, 1.0);
        let strip = self.chips_rect();
        let visible = self.has_root_chips() && strip.width > 0 && alpha > 0.01;
        out.clip(Some((
            strip.left as f32,
            strip.top as f32,
            strip.width as f32,
            strip.height as f32,
        )));
        let chosen = self.side.chosen();
        // 1. Draw all inactive chip pill backgrounds
        for i in 0..MAX_CHIPS {
            let chip = visible.then(|| self.chips.get(i)).flatten();
            let r = if chip.is_some() {
                self.chip_rect(i)
            } else {
                crate::Rect::default()
            };
            let bg = match (chip.is_some(), self.pressed == Some(Spot::Chip(i))) {
                (false, _) => Color(0),
                (true, true) => fade(p.control_lit, alpha),
                (true, false) => fade(p.control, alpha),
            };
            out.fill(
                r.left as f32,
                r.top as f32,
                r.width as f32,
                r.height as f32,
                r.height as f32 / 2.0,
                bg,
            );
        }
        // 2. Draw the gliding active accent pill on top of the chip backgrounds
        let active_idx = visible
            .then(|| self.chips.iter().position(|c| Some(c.row) == chosen))
            .flatten();
        let (pill_x, pill_w, pill_bg) = if let Some(anim) = self.chip_pill_anim.filter(|_| visible)
        {
            (anim.x - self.chip_scroll, anim.w, fade(p.accent, alpha))
        } else if let Some(idx) = active_idx {
            let r = self.chip_rect(idx);
            (r.left as f32, r.width as f32, fade(p.accent, alpha))
        } else {
            (0.0, 0.0, Color(0))
        };
        let pill_top = (NAV + (super::CHIPS_H - super::CHIP_H) / 2) as f32;
        let pill_h = super::CHIP_H as f32;
        out.fill(pill_x, pill_top, pill_w, pill_h, pill_h / 2.0, pill_bg);
        // 3. Draw chip labels above the gliding accent pill
        for i in 0..MAX_CHIPS {
            let chip = visible.then(|| self.chips.get(i)).flatten();
            let r = if chip.is_some() {
                self.chip_rect(i)
            } else {
                crate::Rect::default()
            };
            let active = active_idx == Some(i);
            let ink = match (chip.is_some(), active) {
                (false, _) => Color(0),
                (true, true) => fade(p.knob, alpha),
                (true, false) => fade(p.text, alpha),
            };
            let label = chip.map_or("", |c| c.label.as_str());
            let wide = out.width(label, TEXT, active).min(r.width as f32);
            let tx = r.left as f32 + (r.width as f32 - wide) / 2.0;
            let ty = r.top as f32 + r.height as f32 / 2.0;
            out.text(label, tx, ty, TEXT, active, ink, r.width as f32, Cut::End);
        }
        out.clip(None);
    }

    /// Dropdown overflow / source switcher menu in compact mode.
    /// Always emits a constant number of shapes (`MAX_MENU_ITEMS`) for damage-diffing.
    fn draw_compact_menu(&self, out: &mut Pen) {
        let p = self.palette;
        let kind = self.menu.or(self.menu_shown);
        let t = self.menu_progress;
        let menu = self.menu_rect_for(kind);
        let open = kind.is_some() && menu.width > 0 && t > 0.01;
        let scale = 0.93 + 0.07 * t;
        let mw = menu.width as f32 * scale;
        let mh = menu.height as f32 * scale;
        let left_anchor = matches!(kind, Some(Menu::Sources));
        let mx = if left_anchor {
            menu.left as f32
        } else {
            menu.right() as f32 - mw
        };
        let slide = (1.0 - t) * 8.0;
        let my = menu.top as f32 - slide;
        let bg = if open { fade(p.card, t) } else { Color(0) };
        let ring = if open { fade(p.edge, t) } else { Color(0) };
        out.fill(mx, my, mw, mh, COMPACT_RADIUS, bg);
        out.ring(mx, my, mw, mh, COMPACT_RADIUS, ring);
        for i in 0..MAX_MENU_ITEMS {
            let item = self.menu_item_rect_for(kind, i);
            let visible = open && item.width > 0;
            let label = match (kind, i) {
                (Some(Menu::Track { .. }), 0) => "Play",
                (Some(Menu::Track { .. }), 1) => "Enqueue",
                (Some(Menu::Bar), 0) => "Play All",
                (Some(Menu::Bar), 1) => "Enqueue All",
                (Some(Menu::Bar), 2) => self.extra.as_deref().unwrap_or(""),
                (Some(Menu::Sources), idx) => {
                    self.sources.get(idx).map_or("", |s| s.label.as_str())
                }
                _ => "",
            };
            let row_bg = if visible && self.pressed == Some(Spot::MenuItem(i)) {
                fade(p.control_lit, t)
            } else {
                Color(0)
            };
            let item_y = item.top as f32 - slide;
            out.fill(
                mx + 6.0,
                item_y + 2.0,
                (mw - 12.0).max(0.0),
                (item.height as f32 - 4.0).max(0.0),
                8.0,
                row_bg,
            );
            let ink = if visible { fade(p.text, t) } else { Color(0) };
            let text = if visible { label } else { "" };
            let room = (mw - 32.0).max(0.0);
            out.text(
                text,
                mx + 16.0,
                item_y + item.height as f32 / 2.0,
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
            let shift = self.transition_offset();
            r.left += shift;
            self.draw_compact_head(out, head, r, shift, cover);
            return;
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
        let play_rect = self.head_button_rect(true);
        let room = (play_rect.left as f32 - 12.0 - from).max(0.0);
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
        self.draw_head_buttons(out);
    }

    /// Play and `+ Queue` buttons on the right side of the desktop header card.
    fn draw_head_buttons(&self, out: &mut Pen) {
        let p = self.palette;
        let play_confirmed = matches!(self.head_confirm, Some((true, _)));
        let queue_confirmed = matches!(self.head_confirm, Some((false, _)));
        for (spot, label, play) in [
            (Spot::HeadPlay, "Play", true),
            (
                Spot::HeadEnqueue,
                if queue_confirmed {
                    "✓ Queued"
                } else {
                    "+ Queue"
                },
                false,
            ),
        ] {
            let r = self.head_button_rect(play);
            let over = self.over(spot);
            let face = match (play, over) {
                (true, _) => p.accent,
                (false, _) if queue_confirmed => p.accent.alpha(42),
                (false, true) => p.control_lit,
                (false, false) => p.control,
            };
            let (bx, by) = (r.left as f32, r.top as f32);
            let (bw, bh) = (r.width as f32, r.height as f32);
            out.fill(bx, by, bw, bh, SMALL_RADIUS, face);
            let shine = if play && (over || play_confirmed) {
                p.hover
            } else {
                Color(0)
            };
            out.fill(bx, by, bw, bh, SMALL_RADIUS, shine);
            let ink = if play {
                p.knob
            } else if queue_confirmed {
                p.accent
            } else {
                p.text
            };
            let mid_y = by + bh / 2.0;
            if play {
                let tw = out.width(label, TEXT, false);
                let start = bx + (bw - (11.0 + tw)) / 2.0;
                out.line(
                    &[
                        (start, mid_y - 3.6),
                        (start + 6.2, mid_y),
                        (start, mid_y + 3.6),
                        (start, mid_y - 3.6),
                    ],
                    1.6,
                    ink,
                );
                out.line(
                    &[
                        (start + 1.0, mid_y - 1.8),
                        (start + 3.8, mid_y),
                        (start + 1.0, mid_y + 1.8),
                        (start + 1.0, mid_y - 1.8),
                    ],
                    1.8,
                    ink,
                );
                out.text(label, start + 11.0, mid_y, TEXT, false, ink, bw, Cut::End);
            } else {
                let tw = out.width(label, TEXT, false);
                out.text(
                    label,
                    bx + (bw - tw) / 2.0,
                    mid_y,
                    TEXT,
                    false,
                    ink,
                    bw,
                    Cut::End,
                );
            }
        }
    }

    /// Editorial split album header in compact mode: 84dp rounded cover on the left,
    /// title, metadata, and Play / + Queue pills on the right, over a hairline divider.
    fn draw_compact_head(
        &self,
        out: &mut Pen,
        head: &super::Head,
        r: crate::Rect,
        shift: i32,
        cover: Option<std::sync::Arc<crate::paint::Picture>>,
    ) {
        let p = self.palette;
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = (r.width as f32, r.height as f32);
        let side = if head.pictured {
            COMPACT_HEAD_COVER as f32
        } else {
            0.0
        };
        let (cx, cy) = (x + SIDES as f32, y + 14.0);
        match cover {
            None if head.pictured => {
                let tint = crate::tint::of(&head.title, crate::tint::dark(p.card));
                out.gradient((cx, cy, side, side), COMPACT_RADIUS, tint);
            }
            cover => out.image(cx, cy, side, side, COMPACT_RADIUS, cover, p.control),
        }
        let from = cx + if head.pictured { side + 14.0 } else { 0.0 };
        let room = (x + w - SIDES as f32 - from).max(0.0);
        out.text(
            &head.title,
            from,
            cy + 14.0,
            17.5,
            true,
            p.text,
            room,
            Cut::End,
        );
        out.text(
            &head.detail,
            from,
            cy + 34.0,
            TEXT,
            false,
            p.dim,
            room,
            Cut::End,
        );
        // Play & + Queue pills inside the header
        for (spot, label, play) in [
            (Spot::Play, "Play", true),
            (Spot::Enqueue, "+ Queue", false),
        ] {
            let mut br = self.button_rect(play);
            br.left += shift;
            let (bx, by) = (br.left as f32, br.top as f32);
            let (bw, bh) = (br.width as f32, br.height as f32);
            let bg = match (play, self.pressed == Some(spot)) {
                (true, _) => p.accent,
                (false, true) => p.control_lit,
                (false, false) => p.control,
            };
            let ink = if play { p.knob } else { p.text };
            out.fill(bx, by, bw, bh, bh / 2.0, bg);
            let mid_y = by + bh / 2.0;
            if play {
                let tw = out.width(label, TEXT, true);
                let start = bx + (bw - (8.0 + 6.0 + tw)) / 2.0;
                out.line(
                    &[
                        (start, mid_y - 4.2),
                        (start + 7.0, mid_y),
                        (start, mid_y + 4.2),
                        (start, mid_y - 4.2),
                    ],
                    1.8,
                    ink,
                );
                out.line(
                    &[
                        (start + 1.2, mid_y - 2.0),
                        (start + 4.5, mid_y),
                        (start + 1.2, mid_y + 2.0),
                        (start + 1.2, mid_y - 2.0),
                    ],
                    2.0,
                    ink,
                );
                out.text(label, start + 13.0, mid_y, TEXT, true, ink, bw, Cut::End);
            } else {
                let tw = out.width(label, TEXT, false);
                out.text(
                    label,
                    bx + (bw - tw) / 2.0,
                    mid_y,
                    TEXT,
                    false,
                    ink,
                    bw,
                    Cut::End,
                );
            }
        }
        out.line(&[(x, y + h - 1.0), (x + w, y + h - 1.0)], 1.0, p.edge);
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
