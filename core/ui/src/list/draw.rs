// SPDX-License-Identifier: GPL-3.0-or-later

//! A list as shapes: its rows in their columns under the titles, or its tiles side by
//! side, and the handle it is scrolled by.

use std::sync::Arc;

use super::{
    Hit, Link, List, ACTION_INSET, ACTION_W, BAR_W, FOLD_W, HEAD_H, INSET, MORE_W, PICTURE,
    SHARE_LEAST, THUMB, TILE_ACTION, TILE_ACTION_GAP, TILE_ACTION_PAD, TILE_PAD,
};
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
            let under = there && over.and_then(Hit::on_row) == Some(index);
            let marked = there && self.marked.contains(&index);
            let playing_tint = if crate::tint::dark(p.card) {
                p.accent.alpha(32)
            } else {
                p.accent.alpha(22)
            };
            let back = match (chosen, lit, under) {
                (true, true, _) => p.accent,
                (true, false, _) => p.select,
                (false, _, true) => p.hover,
                (false, _, false) if marked => playing_tint,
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
            self.draw_picture(out, p, (x, top), (has, marked, shown), name);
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
            let action_room = at.width - BAR_W >= 2 * ACTION_W + ACTION_INSET + SHARE_LEAST;
            let confirmed = self.confirmed(index);
            let action_show =
                self.has_actions() && action_room && !head && (under || confirmed.is_some());
            self.draw_cells(
                out,
                p,
                (x, top, at.width, high),
                &spans,
                &cells,
                (index, there, head, bright, marked, main, action_show),
                over,
                &mut links,
            );
            if self.has_actions() {
                Self::draw_row_actions(
                    out,
                    p,
                    (x, top, w, high as f32),
                    (index, action_show, under, bright, confirmed),
                    over,
                );
            }
        }
        out.clip(None);
        self.links = links;
        self.draw_bar(out, at, p, over);
    }

    /// The columns of one desktop row, keeping track of link hit-spans and leaving room
    /// for inline hover actions when `action_show` is true.
    #[allow(clippy::too_many_arguments)]
    fn draw_cells(
        &self,
        out: &mut Pen,
        p: &Palette,
        (x, top, width, high): (f32, f32, i32, i32),
        spans: &[(i32, i32)],
        cells: &[String],
        (index, there, head, bright, marked, main, action_show): (
            usize,
            bool,
            bool,
            bool,
            bool,
            usize,
            bool,
        ),
        over: Option<Hit>,
        links: &mut Vec<Link>,
    ) {
        let action_limit = width - BAR_W - ACTION_INSET - 2 * ACTION_W;
        for (place, (column, (left, wide))) in self.columns.iter().zip(spans).enumerate() {
            let said = cells.get(place).map_or("", String::as_str);
            let names = place == main;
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
            let taken = if place == 0 && !head {
                self.lead() + self.nest(index)
            } else {
                0
            };
            let mark = if names && self.fold(index).is_some() {
                FOLD_W - INSET
            } else {
                0
            };
            let inset = if self.touch { 14 } else { INSET };
            let eff_wide = if action_show && !column.right {
                (*wide).min((action_limit - *left).max(0))
            } else {
                *wide
            };
            let hidden = action_show && column.right && *left + *wide > action_limit;
            let room = (eff_wide - 2 * inset - taken - mark).max(0) as f32;
            let from = x + (*left + inset + taken) as f32;
            let said = if eff_wide > 0 && !hidden { said } else { "" };
            // Rows without a full album cover square show the 3-bar equalizer inline
            // before their main title (artists, folders, genres, and tracks).
            let inline_viz = names && self.side() < PICTURE;
            let show_viz = inline_viz && there && marked && !head && eff_wide > 0;
            if inline_viz {
                let viz_ink = if show_viz { ink } else { Color(0) };
                self.draw_equalizer(out, (from, cy + 5.0, 2.2, 1.6, 10.5), viz_ink);
            }
            let viz_shift = if show_viz { 14.0 } else { 0.0 };
            let text_from = from + viz_shift;
            let text_room = (room - viz_shift).max(0.0);
            let (start, drawn) = if head {
                let small = self.small();
                let drawn = out.text(said, from + 2.0, cy + 3.0, small, true, ink, room, Cut::End);
                (from + 2.0, drawn)
            } else if column.right {
                let drawn = out.text_right(said, from + room, cy, self.text(), ink, room);
                (from + room - drawn, drawn)
            } else {
                let bold = marked && names;
                let drawn = out.text(
                    said,
                    text_from,
                    cy,
                    self.text(),
                    bold,
                    ink,
                    text_room,
                    Cut::End,
                );
                (text_from, drawn)
            };
            if !column.link {
                continue;
            }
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

    /// Inline play (`▶`) and enqueue (`+` / `✓`) buttons at the right end of a hovered or
    /// just-confirmed row. Always seven shapes per row slot.
    fn draw_row_actions(
        out: &mut Pen,
        p: &Palette,
        (x, top, w, high): (f32, f32, f32, f32),
        (index, show, under, bright, confirmed): (usize, bool, bool, bool, Option<(bool, f32)>),
        over: Option<Hit>,
    ) {
        let end = x + w - (BAR_W + ACTION_INSET) as f32;
        let cy = top + high / 2.0;
        let side = 18.0_f32;
        let px_c = end - 1.5 * ACTION_W as f32;
        let qx_c = end - 0.5 * ACTION_W as f32;
        Self::draw_action_pair(
            out,
            p,
            ((px_c, cy), (qx_c, cy), side),
            (
                show,
                under,
                bright,
                over == Some(Hit::Play(index)),
                over == Some(Hit::Enqueue(index)),
                confirmed,
            ),
        );
    }

    /// Linearly blends two premultiplied-alpha-like RGBA colors by `t` in `0.0..=1.0`.
    fn blend_color(from: Color, to: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        let a = lerp((from.0 >> 24) as u8, (to.0 >> 24) as u8);
        let r = lerp((from.0 >> 16) as u8, (to.0 >> 16) as u8);
        let g = lerp((from.0 >> 8) as u8, (to.0 >> 8) as u8);
        let b = lerp(from.0 as u8, to.0 as u8);
        Color((u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
    }

    /// Smoothstep progress `0.0..=1.0` for settling a confirmation back to its resting look
    /// starting at `start`.
    fn confirm_settle(t: f32, start: f32) -> f32 {
        if t <= start {
            0.0
        } else {
            let u = ((t - start) / (1.0 - start)).clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        }
    }

    /// Elastic pop scale (`1.0 -> 1.20 -> 1.0`) during the first quarter of confirmation.
    fn confirm_pop(t: f32) -> f32 {
        if t < 0.24 {
            1.0 + 0.20 * (t / 0.24 * std::f32::consts::PI).sin()
        } else {
            1.0
        }
    }

    /// Draws the unboxed `▶` and `+` icon pair centered at `play` and `queue` with
    /// hit-plate `side`: calm `dim` icons on row hover, a subtle `4px`-rounded plate on
    /// the hovered icon, and a pop + expanding ripple + smooth settle back to resting
    /// state when `confirmed` is set. Always seven shapes.
    fn draw_action_pair(
        out: &mut Pen,
        p: &Palette,
        (play, queue, side): ((f32, f32), (f32, f32), f32),
        (show, under, bright, over_play, over_queue, confirmed): (
            bool,
            bool,
            bool,
            bool,
            bool,
            Option<(bool, f32)>,
        ),
    ) {
        let play_t = confirmed.and_then(|(is_play, t)| is_play.then_some(t));
        let queue_t = confirmed.and_then(|(is_play, t)| (!is_play).then_some(t));
        let (rest_play_bg, rest_play_ink) = if !under {
            (Color(0), Color(0))
        } else if bright {
            if over_play {
                (p.knob.alpha(48), p.knob)
            } else {
                (Color(0), p.knob.alpha(200))
            }
        } else if over_play {
            (p.control_lit, p.accent)
        } else {
            (Color(0), p.dim)
        };
        let (play_bg, play_ink) = if !show {
            (Color(0), Color(0))
        } else if let Some(t) = play_t {
            let s = Self::confirm_settle(t, 0.45);
            let (bg, ink) = if bright {
                (p.knob, p.accent)
            } else {
                (p.accent, p.knob)
            };
            (
                Self::blend_color(bg, rest_play_bg, s),
                Self::blend_color(ink, rest_play_ink, s),
            )
        } else {
            (rest_play_bg, rest_play_ink)
        };
        let (rest_queue_bg, rest_queue_ink) = if !under {
            (Color(0), Color(0))
        } else if bright {
            if over_queue {
                (p.knob.alpha(48), p.knob)
            } else {
                (Color(0), p.knob.alpha(200))
            }
        } else if over_queue {
            (p.control_lit, p.text)
        } else {
            (Color(0), p.dim)
        };
        let (queue_bg, queue_ink) = if !show {
            (Color(0), Color(0))
        } else if let Some(t) = queue_t {
            let s = Self::confirm_settle(t, 0.70);
            let (bg, ink) = if bright {
                (p.knob.alpha(64), p.knob)
            } else {
                (p.accent.alpha(48), p.accent)
            };
            (
                Self::blend_color(bg, rest_queue_bg, s),
                Self::blend_color(ink, Color(0), s),
            )
        } else {
            (rest_queue_bg, rest_queue_ink)
        };
        let play_scale = play_t.map_or(1.0, Self::confirm_pop);
        let queue_scale = queue_t.map_or(1.0, Self::confirm_pop);
        let play_side = side * play_scale;
        let queue_side = side * queue_scale;
        let play_s = play_side / 18.0;
        let queue_s = queue_side / 18.0;
        let radius = 4.0;
        out.fill(
            play.0 - play_side / 2.0,
            play.1 - play_side / 2.0,
            play_side,
            play_side,
            radius,
            play_bg,
        );
        out.line(
            &[
                (play.0 - 2.2 * play_s, play.1 - 3.6 * play_s),
                (play.0 + 3.6 * play_s, play.1),
                (play.0 - 2.2 * play_s, play.1 + 3.6 * play_s),
                (play.0 - 2.2 * play_s, play.1 - 3.6 * play_s),
            ],
            1.3 * play_s,
            play_ink,
        );
        out.line(
            &[
                (play.0 - 1.1 * play_s, play.1 - 1.7 * play_s),
                (play.0 + 1.5 * play_s, play.1),
                (play.0 - 1.1 * play_s, play.1 + 1.7 * play_s),
                (play.0 - 1.1 * play_s, play.1 - 1.7 * play_s),
            ],
            1.5 * play_s,
            play_ink,
        );

        out.fill(
            queue.0 - queue_side / 2.0,
            queue.1 - queue_side / 2.0,
            queue_side,
            queue_side,
            radius,
            queue_bg,
        );
        Self::draw_plus_or_check(out, queue, queue_s, queue_t.is_some(), queue_ink);

        let (rc, rt) = match (play_t, queue_t) {
            (Some(t), _) => (play, Some(t)),
            (_, Some(t)) => (queue, Some(t)),
            _ => (queue, None),
        };
        Self::draw_confirm_ripple(out, p, rc, side, radius, bright, rt);
    }

    /// Expanding accent ring drawn during the first half of a button confirmation.
    /// Always one shape.
    fn draw_confirm_ripple(
        out: &mut Pen,
        p: &Palette,
        (cx, cy): (f32, f32),
        side: f32,
        radius: f32,
        bright: bool,
        t: Option<f32>,
    ) {
        let Some(t) = t.filter(|&t| t < 0.60) else {
            out.ring(cx, cy, 0.0, 0.0, 0.0, Color(0));
            return;
        };
        let rt = (t / 0.60).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - rt).powi(3);
        let grow = 12.0 * eased;
        let rw = side + grow;
        let alpha = (200.0 * (1.0 - rt) * (1.0 - rt)).round().clamp(0.0, 255.0) as u8;
        let ink = if bright { p.knob } else { p.accent }.alpha(alpha);
        out.ring(
            cx - rw / 2.0,
            cy - rw / 2.0,
            rw,
            rw,
            radius + grow / 2.0,
            ink,
        );
    }

    /// Draws either a `+` (enqueue) or a `✓` (confirmed) centered at `(cx, cy)` using
    /// exactly two line shapes.
    fn draw_plus_or_check(out: &mut Pen, (cx, cy): (f32, f32), s: f32, checked: bool, ink: Color) {
        if checked {
            out.line(
                &[(cx - 3.4 * s, cy + 0.3 * s), (cx - 0.9 * s, cy + 2.8 * s)],
                1.6 * s,
                ink,
            );
            out.line(
                &[(cx - 0.9 * s, cy + 2.8 * s), (cx + 3.7 * s, cy - 2.6 * s)],
                1.6 * s,
                ink,
            );
        } else {
            let arm = 3.8 * s;
            out.line(&[(cx - arm, cy), (cx + arm, cy)], 1.4 * s, ink);
            out.line(&[(cx, cy - arm), (cx, cy + arm)], 1.4 * s, ink);
        }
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
    /// has a place for one, whether it is marked as playing, and the picture. Constant
    /// shape count.
    fn draw_picture(
        &self,
        out: &mut Pen,
        p: &Palette,
        (x, top): (f32, f32),
        (has, marked, shown): (bool, bool, Option<Arc<Picture>>),
        name: Option<&str>,
    ) {
        let side = self.side() as f32;
        let edge = (self.row_height() as f32 - side) / 2.0;
        let round = if self.side() > THUMB { 4.0 } else { 3.0 };
        let inset = if self.touch { 16 } else { INSET };
        let at = (x + inset as f32, top + edge);
        Self::draw_cover(out, p, (at.0, at.1, side, round), (has, shown), name);
        // Desktop album rows overlay a dark scrim and 3-bar equalizer on the cover when playing,
        // matching mobile album rows.
        if !self.touch && self.side() >= PICTURE {
            let show = has && marked;
            let scrim = if show { p.window.alpha(150) } else { Color(0) };
            let bars = if show { p.accent } else { Color(0) };
            out.fill(at.0, at.1, side, side, round, scrim);
            let (bar_w, gap, max_h) = (2.4_f32, 1.8_f32, 12.0_f32);
            let start_x = at.0 + (side - (3.0 * bar_w + 2.0 * gap)) / 2.0;
            let base_y = at.1 + f32::midpoint(side, max_h);
            self.draw_equalizer(out, (start_x, base_y, bar_w, gap, max_h), bars);
        }
    }

    /// Three pill-rounded equalizer bars anchored at `(x, base_y)` growing upward up to
    /// `max_h`. Animates smoothly with `self.viz_phase` when playing and rests calmly
    /// when static. Always three shapes.
    fn draw_equalizer(
        &self,
        out: &mut Pen,
        (x, base_y, bar_w, gap, max_h): (f32, f32, f32, f32, f32),
        color: Color,
    ) {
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
        let min_h = bar_w.max(3.0);
        let radius = bar_w / 2.0;
        for (i, level) in levels.iter().enumerate() {
            let bh = min_h + (max_h - min_h).max(0.0) * level;
            let bx = x + i as f32 * (bar_w + gap);
            out.fill(bx, base_y - bh, bar_w, bh, radius, color);
        }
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
        self.draw_equalizer(out, (from, first + 5.0, 2.2, 1.6, 11.0), viz_color);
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
            let under = there && over.and_then(Hit::on_row) == Some(index);
            let marked = there && self.marked.contains(&index);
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
            let fits = side as i32 >= 2 * TILE_ACTION + TILE_ACTION_GAP + 2 * TILE_ACTION_PAD;
            let confirmed = self.confirmed(index);
            let action_show = self.has_actions() && fits && (under || confirmed.is_some());
            self.draw_tile_playing(
                out,
                p,
                (left + pad, top + pad, side),
                marked && !action_show,
            );
            if self.has_actions() {
                Self::draw_tile_actions(
                    out,
                    p,
                    (left + pad, top + pad, side),
                    (index, action_show, under, confirmed),
                    over,
                );
            }
            let bright = !self.touch && chosen && lit;
            let said = |cell: usize| cells.get(cell).map_or("", String::as_str);
            let (ink, dim) = match (bright, marked) {
                (true, _) => (p.knob, p.knob),
                (false, true) => (p.accent, p.dim),
                (false, false) => (p.text, p.dim),
            };
            let under_it = top + pad + side;
            out.text(
                said(0),
                left + pad,
                under_it + 12.0,
                self.text(),
                marked,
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

    /// Circular badge with 3 equalizer bars at the bottom-right corner of a marked tile's
    /// cover (matching mobile `AlbumGridTile`). Always four shapes per tile slot.
    fn draw_tile_playing(
        &self,
        out: &mut Pen,
        p: &Palette,
        (cx, cy, side): (f32, f32, f32),
        show: bool,
    ) {
        let badge = 24.0_f32;
        let (bx, by) = (cx + side - 6.0 - badge, cy + side - 6.0 - badge);
        let pill = if show { p.window.alpha(205) } else { Color(0) };
        let bar = if show { p.accent } else { Color(0) };
        out.fill(bx, by, badge, badge, badge / 2.0, pill);
        let (bar_w, gap, max_h) = (2.2_f32, 1.6_f32, 11.0_f32);
        let start_x = bx + (badge - (3.0 * bar_w + 2.0 * gap)) / 2.0;
        let base_y = by + f32::midpoint(badge, max_h);
        self.draw_equalizer(out, (start_x, base_y, bar_w, gap, max_h), bar);
    }

    /// Floating play (`▶`) and enqueue (`+` / `✓`) buttons at the bottom-right corner of
    /// a hovered or just-confirmed tile's cover. Always seven shapes per tile slot.
    fn draw_tile_actions(
        out: &mut Pen,
        p: &Palette,
        (cx, cy, side): (f32, f32, f32),
        (index, show, under, confirmed): (usize, bool, bool, Option<(bool, f32)>),
        over: Option<Hit>,
    ) {
        let btn = TILE_ACTION as f32;
        let pad = TILE_ACTION_PAD as f32;
        let gap = TILE_ACTION_GAP as f32;
        let mid_y = cy + side - pad - btn / 2.0;
        let qx_c = cx + side - pad - btn / 2.0;
        let px_c = qx_c - gap - btn;
        // Over cover artwork, always use solid high-contrast circular buttons.
        let over_play = over == Some(Hit::Play(index));
        let over_queue = over == Some(Hit::Enqueue(index));
        let play_t = confirmed.and_then(|(is_play, t)| is_play.then_some(t));
        let queue_t = confirmed.and_then(|(is_play, t)| (!is_play).then_some(t));
        let play_btn = btn * play_t.map_or(1.0, Self::confirm_pop);
        let queue_btn = btn * queue_t.map_or(1.0, Self::confirm_pop);
        let play_s = play_btn / 18.0;
        let queue_s = queue_btn / 18.0;
        let (rest_play_bg, rest_play_ink) = if !under {
            (Color(0), Color(0))
        } else if over_play {
            (p.accent, p.knob)
        } else {
            (p.window.alpha(205), p.text)
        };
        let (play_bg, play_ink) = if !show {
            (Color(0), Color(0))
        } else if let Some(t) = play_t {
            let s = Self::confirm_settle(t, 0.45);
            (
                Self::blend_color(p.accent, rest_play_bg, s),
                Self::blend_color(p.knob, rest_play_ink, s),
            )
        } else {
            (rest_play_bg, rest_play_ink)
        };
        out.fill(
            px_c - play_btn / 2.0,
            mid_y - play_btn / 2.0,
            play_btn,
            play_btn,
            play_btn / 2.0,
            play_bg,
        );
        out.line(
            &[
                (px_c - 2.0 * play_s, mid_y - 3.3 * play_s),
                (px_c + 3.6 * play_s, mid_y),
                (px_c - 2.0 * play_s, mid_y + 3.3 * play_s),
                (px_c - 2.0 * play_s, mid_y - 3.3 * play_s),
            ],
            1.4 * play_s,
            play_ink,
        );
        out.line(
            &[
                (px_c - 1.0 * play_s, mid_y - 1.6 * play_s),
                (px_c + 1.6 * play_s, mid_y),
                (px_c - 1.0 * play_s, mid_y + 1.6 * play_s),
                (px_c - 1.0 * play_s, mid_y - 1.6 * play_s),
            ],
            1.6 * play_s,
            play_ink,
        );

        let (rest_queue_bg, rest_queue_ink) = if !under {
            (Color(0), Color(0))
        } else if over_queue {
            (p.control_lit, p.text)
        } else {
            (p.window.alpha(205), p.dim)
        };
        let (queue_bg, queue_ink) = if !show {
            (Color(0), Color(0))
        } else if let Some(t) = queue_t {
            let s = Self::confirm_settle(t, 0.70);
            (
                Self::blend_color(p.accent, rest_queue_bg, s),
                Self::blend_color(p.knob, Color(0), s),
            )
        } else {
            (rest_queue_bg, rest_queue_ink)
        };
        out.fill(
            qx_c - queue_btn / 2.0,
            mid_y - queue_btn / 2.0,
            queue_btn,
            queue_btn,
            queue_btn / 2.0,
            queue_bg,
        );
        Self::draw_plus_or_check(out, (qx_c, mid_y), queue_s, queue_t.is_some(), queue_ink);
        let (rc, rt) = match (play_t, queue_t) {
            (Some(t), _) => ((px_c, mid_y), Some(t)),
            (_, Some(t)) => ((qx_c, mid_y), Some(t)),
            _ => ((qx_c, mid_y), None),
        };
        Self::draw_confirm_ripple(out, p, rc, btn, btn / 2.0, false, rt);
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
