// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel as shapes: its frame, the list of pages, the rows and their controls.

use super::{
    fader, layout_columns, slider_track, Kind, Panel, Row, Spot, CLOSE, COMPACT_SLIDER_W, INSET,
    KNOB, OFF_WASH, PAD, RADIUS, SIDE_W, SMALL, SWITCH_H, SWITCH_W, TEXT, TITLE, TOP, TRACK_X,
    VALUE_W,
};
use crate::paint::{Color, Shape};
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;
use crate::Rect;

impl Panel {
    /// What the panel shows now, as shapes for a canvas of [`Panel::pixels`] at `scale`
    /// pixels a unit. `active` says whether it is the window the keys go to: its title shows
    /// it. The page shown always gives as many shapes, whatever the mouse is on, so that
    /// only what changed is drawn again ([`crate::paint::damage`]).
    pub fn draw(&self, fonts: &mut UiFonts, active: bool, scale: f32) -> Vec<Shape> {
        let p = self.palette;
        let (w_i, h_i) = self.size();
        let (w, h) = (w_i as f32, h_i as f32);
        let cw_i = self.content_w();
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
            let room = cw_i as f32 - 2.0 * PAD as f32 - CLOSE as f32;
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
        self.draw_tabs(&mut out, side, h);

        // Content area (clipped only when the page scrolls vertically, keeping standard panels
        // shape-for-shape identical).
        let content_scrolls = self.max_scroll_y() > 0;
        if content_scrolls {
            out.clip(Some((side, TOP as f32, cw_i as f32, h - TOP as f32)));
        }

        // the rows, in groups: the rows between headings / group headers / columns share a card
        let rows = self.rows();
        let rects = self.scrolled_rects();
        let mut at = 0;
        while at < rows.len() {
            if matches!(rows[at].kind, Kind::Heading | Kind::Columns(_)) {
                at += 1;
                continue;
            }
            let end = ((at + 1)..rows.len())
                .find(|i| {
                    matches!(
                        rows[*i].kind,
                        Kind::Heading | Kind::GroupHeader { .. } | Kind::Columns(_)
                    )
                })
                .unwrap_or(rows.len());
            draw_card(&mut out, p, &rows[at..end], &rects[at..end]);
            at = end;
        }
        for (i, row) in rows.iter().enumerate() {
            self.draw_row(&mut out, i, row, rects[i], None);
            if row.off && !matches!(row.kind, Kind::Columns(_)) {
                // a row switched off shows through its box's color
                let (x, y) = (rects[i].left as f32 + 1.0, rects[i].top as f32 + 1.0);
                let (rw, rh) = (rects[i].width as f32 - 2.0, rects[i].height as f32 - 2.0);
                out.fill(x, y, rw, rh, 8.0, p.card.alpha(OFF_WASH));
            }
        }

        if content_scrolls {
            out.clip(None);
            self.draw_vscroll(&mut out);
        }

        self.draw_focus_ring(&mut out, active, rows, &rects);
        // the line around the panel, over all of it
        out.ring(0.0, 0.0, w, h, radius, p.edge);
        out.shapes
    }

    fn draw_tabs(&self, out: &mut Pen<'_>, side: f32, h: f32) {
        let p = self.palette;
        let side_scrolls = self.max_side_scroll_y() > 0;
        if side_scrolls {
            out.clip(Some((0.0, TOP as f32, side, h - TOP as f32)));
        }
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
        if side_scrolls {
            out.clip(None);
        }
    }

    fn draw_vscroll(&self, out: &mut Pen<'_>) {
        let p = self.palette;
        if let (Some(track), Some(thumb)) = (self.vscroll_track(), self.vscroll_thumb()) {
            let over = self.over(Spot::Scroll);
            out.fill(
                track.left as f32,
                track.top as f32,
                track.width as f32,
                track.height as f32,
                track.width as f32 / 2.0,
                p.track.alpha(90),
            );
            out.fill(
                thumb.left as f32,
                thumb.top as f32,
                thumb.width as f32,
                thumb.height as f32,
                thumb.width as f32 / 2.0,
                if over { p.accent } else { p.dim.alpha(160) },
            );
        }
    }

    fn draw_focus_ring(&self, out: &mut Pen<'_>, active: bool, rows: &[Row], rects: &[Rect]) {
        let p = self.palette;
        let marked = self.focus.filter(|_| active).map(|focus| match focus {
            Spot::Tab(page) => self.tab_rect(page),
            Spot::Row(row) | Spot::GroupToggle(row) => {
                rects.get(row).copied().unwrap_or(Rect::new(0, 0, 0, 0))
            }
            Spot::Cell(r, c, s) | Spot::CellToggle(r, c, s) => {
                let rect = rects.get(r).copied().unwrap_or(Rect::new(0, 0, 0, 0));
                if let Some(Kind::Columns(cols)) = rows.get(r).map(|row| &row.kind) {
                    layout_columns(cols, rect)
                        .get(c)
                        .and_then(|col| col.get(s))
                        .copied()
                        .unwrap_or(Rect::new(0, 0, 0, 0))
                } else {
                    Rect::new(0, 0, 0, 0)
                }
            }
            Spot::Fader(_, _) | Spot::FaderScroll(_) | Spot::Title | Spot::Close | Spot::Scroll => {
                Rect::new(0, 0, 0, 0)
            }
        });
        let (mark, color) = match marked {
            Some(rect) => (rect, p.accent),
            None => (Rect::new(0, 0, 0, 0), Color(0)),
        };
        let (x, y) = (mark.left as f32, mark.top as f32);
        out.ring(x, y, mark.width as f32, mark.height as f32, 8.0, color);
    }

    fn draw_close(&self, out: &mut Pen<'_>, active: bool) {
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

    fn draw_row(
        &self,
        out: &mut Pen<'_>,
        index: usize,
        row: &Row,
        rect: Rect,
        cell: Option<(usize, usize)>,
    ) {
        let p = self.palette;
        let spot = match cell {
            Some((c, s)) => Spot::Cell(index, c, s),
            None => Spot::Row(index),
        };
        let lit = self.over(spot);
        let held = self.pressed == Some(spot) && lit;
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
            Kind::GroupHeader { collapsed, toggle } => {
                self.draw_group_header(out, index, row, rect, cell, *collapsed, toggle.as_ref());
            }
            Kind::Toggle(on) => {
                let (sw, _) = (SWITCH_W as f32, SWITCH_H as f32);
                let room = rect.width as f32 - 2.0 * inset - sw - 12.0;
                out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
                // while it is held it shows what letting go sets it to
                let on = *on != held;
                draw_switch(out, &p, right - inset - sw, cy, on, lit);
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
            Kind::Slider { .. } => self.draw_slider(out, index, row, rect, cell),
            Kind::FaderBank { faders, scale } => {
                let scroll_x = self.fader_scroll(index);
                fader::draw_bank(self, out, index, faders, scale, rect, scroll_x, row.off);
            }
            Kind::Columns(cols) => {
                let col_rects = layout_columns(cols, rect);
                for (c_idx, (col_rows, rects_in_col)) in cols.iter().zip(col_rects).enumerate() {
                    if col_rows.is_empty() {
                        continue;
                    }
                    draw_card(out, p, col_rows, &rects_in_col);
                    for (s_idx, (sub, sub_rect)) in col_rows.iter().zip(&rects_in_col).enumerate() {
                        self.draw_row(out, index, sub, *sub_rect, Some((c_idx, s_idx)));
                        if sub.off {
                            let (x, y) = (sub_rect.left as f32 + 1.0, sub_rect.top as f32 + 1.0);
                            let (rw, rh) =
                                (sub_rect.width as f32 - 2.0, sub_rect.height as f32 - 2.0);
                            out.fill(x, y, rw, rh, 8.0, p.card.alpha(OFF_WASH));
                        }
                    }
                }
            }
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

    #[allow(clippy::too_many_arguments)]
    fn draw_group_header(
        &self,
        out: &mut Pen<'_>,
        index: usize,
        row: &Row,
        rect: Rect,
        cell: Option<(usize, usize)>,
        collapsed: bool,
        toggle: Option<&(String, bool)>,
    ) {
        let p = self.palette;
        let spot = match cell {
            Some((c, s)) => Spot::Cell(index, c, s),
            None => Spot::Row(index),
        };
        let lit = self.over(spot);
        let toggle_spot = match cell {
            Some((c, s)) => Spot::CellToggle(index, c, s),
            None => Spot::GroupToggle(index),
        };
        let toggle_lit = self.over(toggle_spot);
        let toggle_held = self.pressed == Some(toggle_spot) && toggle_lit;
        let (left, right) = (rect.left as f32, rect.right() as f32);
        let (top, height) = (rect.top as f32, rect.height as f32);
        let inset = INSET as f32;
        let cy = top + height / 2.0;
        let label_x = left + inset;
        let hover_bg = if lit && !row.id.is_empty() {
            p.hover
        } else {
            Color(0)
        };
        out.fill(
            left + 2.0,
            top + 2.0,
            rect.width as f32 - 4.0,
            height - 4.0,
            7.0,
            hover_bg,
        );
        let cx = label_x + 4.0;
        let chev_color = if lit { p.text } else { p.dim };
        let chev = if collapsed {
            [(cx - 2.0, cy - 4.0), (cx + 2.5, cy), (cx - 2.0, cy + 4.0)]
        } else {
            [(cx - 4.0, cy - 2.0), (cx, cy + 2.5), (cx + 4.0, cy - 2.0)]
        };
        out.line(&chev, 1.5, chev_color);
        let sw_space = if toggle.is_some() {
            SWITCH_W as f32 + 12.0
        } else {
            0.0
        };
        let title_x = label_x + 15.0;
        let room = (rect.width as f32 - (title_x - left) - inset - sw_space).max(0.0);
        out.text(&row.label, title_x, cy, TEXT, true, p.text, room, Cut::End);
        if let Some((_, on)) = toggle {
            let on = *on != toggle_held;
            draw_switch(out, &p, right - inset - SWITCH_W as f32, cy, on, toggle_lit);
        }
    }

    /// A slider's row: its label, its track up to where it stands, its knob and its value.
    fn draw_slider(
        &self,
        out: &mut Pen<'_>,
        index: usize,
        row: &Row,
        rect: Rect,
        cell: Option<(usize, usize)>,
    ) {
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
        let spot = match cell {
            Some((c, s)) => Spot::Cell(index, c, s),
            None => Spot::Row(index),
        };
        let lit = self.over(spot);
        let inset = INSET as f32;
        let right = rect.right() as f32;
        let label_x = rect.left as f32 + inset;
        let (value, moving) = match cell {
            Some((c, s)) => self.cell_slider_value(index, c, s, *value),
            None => self.slider_value(index, *value),
        };
        let said = if text.is_empty() {
            format!("{value}{unit}")
        } else {
            text.clone()
        };
        let track = slider_track(rect);
        let (x, tw) = (track.left as f32, track.width as f32);
        let span = (max - min).max(1);
        let part = (value - min).clamp(0, span) as f32 / span as f32;
        let at = x + (tw - 1.0) * part;
        let knob = KNOB as f32 + if moving || lit { 2.0 } else { 0.0 };
        if rect.width < COMPACT_SLIDER_W {
            let label_cy = rect.top as f32 + 14.0;
            let track_cy = track.top as f32 + track.height as f32 / 2.0;
            let room = (rect.width as f32 - 2.0 * inset - VALUE_W as f32 - 8.0).max(20.0);
            out.text(
                &row.label,
                label_x,
                label_cy,
                TEXT,
                false,
                p.text,
                room,
                Cut::End,
            );
            out.text_right(&said, right - inset, label_cy, SMALL, p.dim, VALUE_W as f32);
            out.fill(x, track_cy - 2.0, tw, 4.0, 2.0, p.track);
            out.fill(x, track_cy - 2.0, at - x, 4.0, 2.0, p.accent);
            out.knob(at - knob / 2.0, track_cy - knob / 2.0, knob, p.knob);
        } else {
            let cy = rect.top as f32 + rect.height as f32 / 2.0;
            let room = TRACK_X as f32 - inset - 10.0;
            out.text(&row.label, label_x, cy, TEXT, false, p.text, room, Cut::End);
            out.fill(x, cy - 2.0, tw, 4.0, 2.0, p.track);
            out.fill(x, cy - 2.0, at - x, 4.0, 2.0, p.accent);
            out.knob(at - knob / 2.0, cy - knob / 2.0, knob, p.knob);
            out.text_right(&said, right - inset, cy, SMALL, p.dim, VALUE_W as f32);
        }
    }
}

fn draw_card(out: &mut Pen<'_>, p: super::Palette, rows: &[Row], rects: &[Rect]) {
    let (Some(first), Some(last)) = (rects.first(), rects.last()) else {
        return;
    };
    let (x, y) = (first.left as f32, first.top as f32);
    let (cw, ch) = (first.width as f32, (last.bottom() - first.top) as f32);
    out.fill(x, y, cw, ch, 9.0, p.card);
    out.ring(x, y, cw, ch, 9.0, p.line);
    for (idx, r) in rects.iter().enumerate().skip(1) {
        // Full-width hairline under a group header, inset hairline between ordinary rows.
        let full = matches!(rows[idx - 1].kind, Kind::GroupHeader { .. });
        let (hx, hw) = if full {
            (r.left as f32 + 1.0, (r.width - 2) as f32)
        } else {
            ((r.left + INSET) as f32, (r.width - INSET) as f32)
        };
        out.hair(hx, r.top as f32, hw, 0.0, p.line);
    }
}

fn draw_switch(out: &mut Pen<'_>, p: &super::Palette, x: f32, cy: f32, on: bool, lit: bool) {
    let (sw, sh, knob) = (SWITCH_W as f32, SWITCH_H as f32, KNOB as f32);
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
