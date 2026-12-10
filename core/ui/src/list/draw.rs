// SPDX-License-Identifier: GPL-3.0-or-later

//! A list as shapes: its rows in their columns under the titles, or its tiles side by
//! side, and the handle it is scrolled by.

use std::sync::Arc;

use super::{Hit, Link, List, BAR_W, FOLD_W, HEAD_H, INSET, MORE_W, THUMB, TILE_PAD};
use crate::icon::{self, Icon};
use crate::paint::{Color, Picture};
use crate::panel::Palette;
use crate::pen::{Cut, Pen};
use crate::Rect;

/// How far under the middle of a row's text the line of what leads somewhere is.
const UNDER: f32 = 7.0;

impl List {
    /// The list as shapes in its box `at`. `lit` says whether the keys go to it, which
    /// shows in the color of the row chosen, `over` what the mouse is on, and `row` gives
    /// a row's cells, one for each column; `picture` gives a row's picture, where rows
    /// have one. A list of one size always gives as many shapes.
    ///
    /// What a row says in a column that leads somewhere ([`Column::link`]) is kept with
    /// where it was drawn: the mouse is on it there ([`Hit::Link`]), and under the mouse
    /// it shows with a line under it.
    ///
    /// [`Column::link`]: super::Column::link
    pub(crate) fn draw(
        &mut self,
        out: &mut Pen,
        at: Rect,
        p: &Palette,
        (lit, over): (bool, Option<Hit>),
        row: &dyn Fn(usize) -> Vec<String>,
        picture: &dyn Fn(usize) -> Option<Arc<Picture>>,
    ) {
        let high = self.row_height();
        let (x, y) = (at.left as f32, at.top as f32);
        let (w, h) = (at.width as f32, at.height as f32);
        // On touch screens, lists are full-bleed on the window surface (no outer card box).
        let card_bg = if self.touch { Color(0) } else { p.card };
        out.fill(x, y, w, h, 6.0, card_bg);
        let spans = self.spans(at.width);
        if self.titled() {
            self.draw_head(out, at, p, over, &spans);
        }
        let rows = self.rows_rect(at);
        let (first, showing) = self.shown(at.height);
        let (_, nudge) = self.top(at.height);
        // rows taken part of a line past show only where the rows go
        let room = (rows.left as f32, rows.top as f32, w, rows.height as f32);
        out.clip(Some(room));
        if self.tiles {
            self.draw_tiles(out, at, p, (lit, over), row, picture);
            out.clip(None);
            self.draw_bar(out, at, p, over);
            // a tile is pressed whole
            self.links.clear();
            return;
        }
        let mut links = Vec::new();
        // the column that shares what is left is the one that names the row
        let sharing = self.columns.iter().position(|column| column.width == 0);
        let main = sharing.unwrap_or(0);
        for n in 0..self.drawn(at.height) {
            let (index, there) = (first + n, n < showing);
            let cells = if there { row(index) } else { Vec::new() };
            let top = (rows.top + n as i32 * high) as f32 - nudge;
            let head = there && self.is_head(index);
            let chosen = there && self.is_picked(index);
            let under = there && over.and_then(Hit::row) == Some(index);
            let marked = there && self.marked.contains(&index);
            let back = match (chosen, lit, under) {
                (true, true, _) => p.accent,
                (true, false, _) => p.select,
                (false, _, true) => p.hover,
                (false, _, false) if self.touch && marked => p.accent.alpha(32),
                (false, _, false) => Color(0),
            };
            self.draw_row_back(out, (x, top, w, high as f32), back);
            let bright = !self.touch && chosen && lit;
            // the picture, or the place of one
            let has = self.pictured() && there;
            let like = self.pictured_as(index);
            let shown = if has { picture(like) } else { None };
            let own = (like != index).then(|| row(like));
            let name = self.tint_name(own.as_deref().unwrap_or(&cells));
            self.draw_picture(out, p, (x, top), (has, shown), name);
            // or the icon, and the mark at the row's end
            if !self.icons.is_empty() {
                let row = (x, top, w, high as f32);
                self.draw_marks(out, p, row, (index, there, bright), over);
            }
            if self.stacked() {
                let row = (x, top, w, high as f32);
                self.draw_stacked(out, p, row, &cells, (there, bright, marked, main));
                continue;
            }
            for (place, (column, (left, wide))) in self.columns.iter().zip(&spans).enumerate() {
                let said = cells.get(place).map_or("", String::as_str);
                // one column says what the row is; the others say more of it
                let names = place == main;
                // what leads somewhere, under the mouse
                let leads = there && over == Some(Hit::Link(index, place));
                let ink = match (bright, names) {
                    _ if head => p.dim,
                    (true, _) => p.knob,
                    (false, true) if marked => p.accent,
                    (false, true) => p.text,
                    (false, false) if leads => p.text,
                    (false, false) => p.dim,
                };
                let cy = top + high as f32 / 2.0;
                // the first column starts after the picture or the icon; a heading
                // has neither
                let taken = if place == 0 && !head {
                    self.lead() + self.nest(index)
                } else {
                    0
                };
                // what names a row ends before the mark at the row's end
                let mark = if names && self.fold(index).is_some() {
                    FOLD_W - INSET
                } else {
                    0
                };
                let inset = if self.touch { 14 } else { INSET };
                let room = (*wide - 2 * inset - taken - mark).max(0) as f32;
                let from = x + (*left + inset + taken) as f32;
                // a column that is left out says nothing
                let said = if *wide > 0 { said } else { "" };
                let (start, drawn) = if head {
                    // lower in its row, over the rows it names
                    let small = self.small();
                    let drawn =
                        out.text(said, from + 2.0, cy + 3.0, small, true, ink, room, Cut::End);
                    (from + 2.0, drawn)
                } else if column.right {
                    let drawn = out.text_right(said, from + room, cy, self.text(), ink, room);
                    (from + room - drawn, drawn)
                } else {
                    let bold = marked && names;
                    let drawn = out.text(said, from, cy, self.text(), bold, ink, room, Cut::End);
                    (from, drawn)
                };
                if !column.link {
                    continue;
                }
                // the line under it, and where the mouse finds it
                let line = if leads { ink } else { Color(0) };
                out.hair(start, cy + UNDER, drawn, 0.0, line);
                if there && !head && drawn > 0.0 {
                    let left = (start - x).floor() as i32;
                    links.push(Link {
                        row: index,
                        column: place,
                        left,
                        right: (start - x + drawn).ceil() as i32,
                    });
                }
            }
        }
        out.clip(None);
        self.links = links;
        self.draw_bar(out, at, p, over);
    }

    /// Background pill behind a row.
    fn draw_row_back(&self, out: &mut Pen, (x, top, w, high): (f32, f32, f32, f32), back: Color) {
        if self.touch {
            out.fill(x + 8.0, top + 2.0, w - 16.0, high - 4.0, 10.0, back);
        } else {
            out.fill(
                x + 3.0,
                top + 1.0,
                w - 6.0 - BAR_W as f32,
                high - 2.0,
                4.0,
                back,
            );
        }
    }

    /// A row's picture at its start, the row's left edge and top at `at`: whether the row
    /// has a place for one, and the picture, or nothing yet. Always one shape.
    fn draw_picture(
        &self,
        out: &mut Pen,
        p: &Palette,
        (x, top): (f32, f32),
        (has, shown): (bool, Option<Arc<Picture>>),
        name: Option<&str>,
    ) {
        let side = self.side() as f32;
        let edge = (self.row_height() as f32 - side) / 2.0;
        let round = if self.side() > THUMB { 4.0 } else { 3.0 };
        let inset = if self.touch { 16 } else { INSET };
        let at = (x + inset as f32, top + edge);
        Self::draw_cover(out, p, (at.0, at.1, side, round), (has, shown), name);
    }

    /// The text that picks the colors of what stands for a row's picture: the row's
    /// name for a tile, else what the column the list is tinted by says.
    fn tint_name<'c>(&self, cells: &'c [String]) -> Option<&'c str> {
        let column = if self.tiles { Some(0) } else { self.tint_by };
        Some(cells.get(column?).map_or("", String::as_str))
    }

    /// A cover in the square at `x`, `y`, `side` units a side with corners round by
    /// `round`: `shown`, or with none two soft colors picked by `name` ([`crate::tint`]),
    /// or a gray square without a name; nothing for a row that is not there (`has`
    /// false). One shape.
    fn draw_cover(
        out: &mut Pen,
        p: &Palette,
        (x, y, side, round): (f32, f32, f32, f32),
        (has, shown): (bool, Option<Arc<Picture>>),
        name: Option<&str>,
    ) {
        if let Some(name) = name.filter(|_| has && shown.is_none()) {
            let tint = crate::tint::of(name, crate::tint::dark(p.card));
            out.gradient((x, y, side, side), round, tint);
        } else {
            let blank = if has { p.control } else { Color(0) };
            out.image(x, y, side, side, round, shown, blank);
        }
    }

    /// A row for a finger ([`List::set_touch`]): what names it, `main` of its `cells`, with
    /// a number before it where a column at the right stands before it (a track's on its
    /// album), the last column at the right that is never left out at its end (a track's
    /// length), and the other columns at the left that are never left out in a line under
    /// it. `row` is the row's left edge, its top, the list's width and the row's height.
    /// Always as many shapes.
    fn draw_stacked(
        &self,
        out: &mut Pen,
        p: &Palette,
        (x, top, w, high): (f32, f32, f32, f32),
        cells: &[String],
        (there, bright, marked, main): (bool, bool, bool, usize),
    ) {
        let said = |at: usize| cells.get(at).map_or("", String::as_str);
        let inset = if self.touch { 16 } else { INSET };
        let from = x + (inset + self.lead()) as f32;
        let end = if self.touch && self.more {
            x + w - MORE_W as f32 - 2.0
        } else if self.touch {
            x + w - inset as f32
        } else {
            x + w - (BAR_W + INSET) as f32
        };
        let (ink, dim) = match (bright, marked) {
            (true, _) => (p.knob, p.knob),
            (false, true) => (p.accent, p.dim),
            (false, false) => (p.text, p.dim),
        };
        let kept = |column: &super::Column| column.spare == 0;
        let columns = self.columns.iter().enumerate();
        let under: Vec<&str> = columns
            .filter(|(at, column)| *at != main && !column.right && kept(column))
            .map(|(at, _)| said(at))
            .filter(|cell| !cell.is_empty())
            .collect();
        let under = under.join("  ·  ");
        let middle = top + high / 2.0;
        let (first, second) = if under.is_empty() {
            (middle, middle)
        } else {
            (middle - 9.5, middle + 10.5)
        };
        let last = self.columns.iter().rposition(|c| c.right && kept(c));
        let names = said(main);
        let (size, small) = (self.text(), self.small());
        let room = (end - from).max(0.0);
        let tail = out.text_right(last.map_or("", said), end, middle, size, dim, room / 3.0);
        let left = (room - tail - INSET as f32).max(0.0);
        // 3-bar playing equalizer indicator right in front of the playing track's title
        let viz_color = if there && marked { ink } else { Color(0) };
        let (bar_w, bar_gap, max_h, min_h) = (2.2_f32, 1.6_f32, 11.0_f32, 3.0_f32);
        let base_y = first + 5.0;
        let levels = if self.viz_phase == 0.0 {
            [0.65_f32, 1.0, 0.45]
        } else {
            let t = self.viz_phase;
            [
                0.5 + 0.5 * (t * 5.2).sin(),
                0.5 + 0.5 * (t * 6.8 + 1.9).sin(),
                0.5 + 0.5 * (t * 4.4 + 3.7).sin(),
            ]
        };
        for (i, level) in levels.iter().enumerate() {
            let bh = min_h + (max_h - min_h) * level;
            let bx = from + i as f32 * (bar_w + bar_gap);
            out.fill(bx, base_y - bh, bar_w, bh, 1.0, viz_color);
        }
        let viz_shift = if there && marked { 15.0 } else { 0.0 };
        let title_left = (left - viz_shift).max(0.0);
        out.text(
            names,
            from + viz_shift,
            first,
            size,
            marked,
            ink,
            title_left,
            Cut::End,
        );
        out.text(&under, from, second, small, false, dim, left, Cut::End);
        if self.more {
            let dot_ink = if there { dim } else { Color(0) };
            let mx = x + w - MORE_W as f32 / 2.0 - 2.0;
            for dy in [-4.5, 0.0, 4.5] {
                out.fill(mx - 1.4, middle + dy - 1.4, 2.8, 2.8, 1.4, dot_ink);
            }
        }
    }

    /// What a row of a list with icons starts and ends with: its icon, and the mark that
    /// shows or hides the rows under it, an arrow head that points down while they show.
    /// `row` is the row's left edge, its top, the list's width and the row's height.
    /// Always as many shapes.
    fn draw_marks(
        &self,
        out: &mut Pen,
        p: &Palette,
        (x, top, w, high): (f32, f32, f32, f32),
        (index, there, bright): (usize, bool, bool),
        over: Option<Hit>,
    ) {
        let ink = if bright { p.knob } else { p.dim };
        let edge = (high - icon::SIDE) / 2.0;
        let inset = if self.touch { 14 } else { INSET };
        let from = x + (inset + self.nest(index)) as f32 + 2.0;
        match self.icons.get(index).copied().flatten().filter(|_| there) {
            Some(icon) => icon.draw(out, from, top + edge, ink),
            None => Icon::blank(out),
        }
        let fold = self.fold(index).filter(|_| there);
        let lit = over == Some(Hit::Fold(index));
        let ink = match (fold, bright, lit) {
            (None, ..) => Color(0),
            (_, true, _) => p.knob,
            (_, false, true) => p.text,
            (_, false, false) => p.dim,
        };
        let mx = x + w - (BAR_W + FOLD_W / 2) as f32;
        let my = top + high / 2.0;
        let points = if fold == Some(true) {
            [(mx - 3.5, my - 1.5), (mx, my + 2.0), (mx + 3.5, my - 1.5)]
        } else {
            [(mx - 1.5, my - 3.5), (mx + 2.0, my), (mx - 1.5, my + 3.5)]
        };
        out.line(&points, 1.3, ink);
    }

    /// Where the rows shown are in the whole list: the handle it is scrolled by.
    fn draw_bar(&self, out: &mut Pen, at: Rect, p: &Palette, over: Option<Hit>) {
        let rows = self.rows_rect(at);
        let (top, tall) = self.handle(at).unwrap_or((rows.top, 0));
        let held = self.held.is_some() || over == Some(Hit::Bar);
        let bar = match (tall > 0, held) {
            (false, _) => Color(0),
            (true, true) => p.dim.alpha(190),
            (true, false) => p.dim.alpha(110),
        };
        let right = (at.left + at.width) as f32;
        if self.touch {
            let touch_bar = if tall > 0 { p.dim.alpha(80) } else { Color(0) };
            out.fill(right - 5.0, top as f32, 3.0, tall as f32, 1.5, touch_bar);
        } else {
            out.fill(right - 8.0, top as f32, 4.0, tall as f32, 2.0, bar);
        }
    }

    /// The rows as tiles: each a picture, or the place of one, with the row's first cell
    /// under it and its second under that. A list of one size always gives as many
    /// shapes.
    fn draw_tiles(
        &self,
        out: &mut Pen,
        at: Rect,
        p: &Palette,
        (lit, over): (bool, Option<Hit>),
        row: &dyn Fn(usize) -> Vec<String>,
        picture: &dyn Fn(usize) -> Option<Arc<Picture>>,
    ) {
        let rows = self.rows_rect(at);
        let (first, showing) = self.shown(at.height);
        let (_, nudge) = self.top(at.height);
        let (across, wide, high) = (self.across(), self.tile_width(), self.row_height());
        let side = self.tile_picture() as f32;
        let tile_edge = if self.touch { 8 } else { 0 };
        for n in 0..self.drawn(at.height) {
            let (index, there) = (first + n, n < showing);
            let cells = if there { row(index) } else { Vec::new() };
            let left = (rows.left + tile_edge + (n % across) as i32 * wide) as f32;
            let top = (rows.top + (n / across) as i32 * high) as f32 - nudge;
            let chosen = there && self.is_picked(index);
            let under = there && over.and_then(Hit::row) == Some(index);
            let back = if self.touch {
                Color(0)
            } else {
                match (chosen, lit, under) {
                    (true, true, _) => p.accent,
                    (true, false, _) => p.select,
                    (false, _, true) => p.hover,
                    (false, _, false) => Color(0),
                }
            };
            let (w, h) = (wide as f32 - 4.0, high as f32 - 4.0);
            out.fill(left + 2.0, top + 2.0, w, h, 6.0, back);
            let like = self.pictured_as(index);
            let shown = there.then(|| picture(like));
            let own = (like != index).then(|| row(like));
            let pad = TILE_PAD as f32;
            // a tile with no picture, or none yet, has a record in its place
            let bare = shown.as_ref().is_some_and(Option::is_none);
            let round = if self.touch { 12.0 } else { 5.0 };
            let square = (left + pad, top + pad, side, round);
            Self::draw_cover(
                out,
                p,
                square,
                (there, shown.flatten()),
                self.tint_name(own.as_deref().unwrap_or(&cells)),
            );
            let mark = (side * 0.34).round();
            let middle = (side - mark) / 2.0;
            if bare {
                // faint over the colors, as a record pressed into the sleeve
                let ink = if crate::tint::dark(p.card) {
                    Color::rgb(0x00ff_ffff).alpha(70)
                } else {
                    Color::rgb(0).alpha(45)
                };
                Icon::Album.draw_sized(out, (left + pad + middle, top + pad + middle), mark, ink);
            } else {
                Icon::blank(out);
            }
            let bright = !self.touch && chosen && lit;
            let said = |cell: usize| cells.get(cell).map_or("", String::as_str);
            let (ink, dim) = if bright {
                (p.knob, p.knob)
            } else {
                (p.text, p.dim)
            };
            let under_it = top + pad + side;
            out.text(
                said(0),
                left + pad,
                under_it + 12.0,
                self.text(),
                false,
                ink,
                side,
                Cut::End,
            );
            out.text(
                said(1),
                left + pad,
                under_it + 27.0,
                self.small(),
                false,
                dim,
                side,
                Cut::End,
            );
        }
    }

    /// The titles of the columns, with a mark at the one the rows are sorted by.
    fn draw_head(
        &self,
        out: &mut Pen,
        at: Rect,
        p: &Palette,
        over: Option<Hit>,
        spans: &[(i32, i32)],
    ) {
        let (x, y) = (at.left as f32, at.top as f32);
        let cy = y + HEAD_H as f32 / 2.0 + 1.0;
        for (place, (column, (left, wide))) in self.columns.iter().zip(spans).enumerate() {
            let ink = if over == Some(Hit::Head(place)) {
                p.text
            } else {
                p.dim
            };
            // the mark takes room only in the column that has it
            let marked = matches!(self.sorted, Some((sorted, _)) if sorted == place);
            let marked = marked && *wide > 0;
            let whole = (*wide - 2 * INSET).max(0) as f32;
            let room = whole - if marked { 10.0 } else { 0.0 };
            let from = x + (*left + INSET) as f32;
            let said = out.width(&column.title, self.small(), true).min(room);
            let start = if column.right {
                from + whole - said
            } else {
                from
            };
            out.text(
                &column.title,
                start,
                cy,
                self.small(),
                true,
                ink,
                room,
                Cut::End,
            );
            // the mark: a small arrow head, up for the usual order
            let mark = if marked { p.dim } else { Color(0) };
            let turned = self.sorted.is_some_and(|(_, turned)| turned);
            let tip = if turned { 2.0 } else { -2.0 };
            let mx = if column.right {
                start - 8.0
            } else {
                start + said + 7.0
            };
            let points = [(mx - 3.0, cy - tip), (mx, cy + tip), (mx + 3.0, cy - tip)];
            out.line(&points, 1.2, mark);
        }
        out.hair(
            x + 6.0,
            y + HEAD_H as f32 - 1.0,
            at.width as f32 - 12.0,
            0.0,
            p.line,
        );
    }
}
