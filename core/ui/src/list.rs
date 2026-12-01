// SPDX-License-Identifier: GPL-3.0-or-later

//! A list of rows in columns, of any length. The list knows how many rows there are, which
//! one is chosen and which is the first in sight; the rows themselves are asked for when it
//! draws, and only those that show. So a list of a few hundred thousand rows costs what a
//! list of twenty does.
//!
//! A list is a part of a window ([`crate::browser`]): it is told the box it has, in the
//! window's units, with every call that needs it.

use std::sync::Arc;

use crate::icon::{self, Icon};
use crate::paint::{Color, Picture};
use crate::panel::Palette;
use crate::pen::{Cut, Pen};
use crate::Rect;

/// How high a row is.
pub const ROW_H: i32 = 22;
/// How high a row with a picture is.
pub const PICTURED_H: i32 = 44;
/// The side of a row's picture.
pub const PICTURE: i32 = 36;
/// How high a row with a small picture is.
pub const THUMB_H: i32 = 24;
/// The side of a row's small picture.
pub const THUMB: i32 = 16;
/// How high a row that starts with an icon is.
pub const ICON_H: i32 = 26;
/// How high the line of column titles is.
pub const HEAD_H: i32 = 24;
/// The room left and right of a cell's text.
const INSET: i32 = 8;
/// The strip at the right the list is scrolled by, and the least its handle is high.
const BAR_W: i32 = 12;
const HANDLE_LEAST: i32 = 24;
/// The least a column that shares what is left is wide.
const SHARE_LEAST: i32 = 60;
/// The size of a row's text, and of a column's title.
const TEXT: f32 = 13.0;
const SMALL: f32 = 11.0;

/// A column of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// What its title says.
    pub title: String,
    /// How wide it is; 0 for a column that shares what the others leave.
    pub width: i32,
    /// Whether what it holds stands at its right edge, as numbers do.
    pub right: bool,
    /// How much of what the others leave a sharing column takes, against the other
    /// sharing columns: one of 3 is three times as wide as one of 1.
    pub weight: i32,
    /// 0 for a column that always shows. Any other is left out when the list is too
    /// narrow for all of them, the highest first.
    pub spare: u8,
}

impl Column {
    /// A column titled `title`, `width` wide, or sharing what is left for a width of 0.
    pub fn new(title: &str, width: i32) -> Column {
        Column {
            title: title.to_string(),
            width,
            right: false,
            weight: 1,
            spare: 0,
        }
    }

    /// The same column taking `weight` parts of what is shared.
    #[must_use]
    pub fn wide(mut self, weight: i32) -> Column {
        self.weight = weight.max(1);
        self
    }

    /// The same column as one the list does without when it is narrow: the higher
    /// `spare`, the sooner.
    #[must_use]
    pub fn spare(mut self, spare: u8) -> Column {
        self.spare = spare;
        self
    }

    /// The same column with what it holds at its right edge.
    #[must_use]
    pub fn right(mut self) -> Column {
        self.right = true;
        self
    }
}

/// A part of a list that answers the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The title of a column, by the column's place.
    Head(usize),
    /// A row, counted from the first there is.
    Row(usize),
    /// The strip the list is scrolled by.
    Bar,
}

/// A list: its columns, how many rows it has, the one chosen and the first in sight.
#[derive(Debug, Clone)]
pub struct List {
    /// The columns, left to right.
    pub columns: Vec<Column>,
    /// The column the rows are sorted by, and whether the order is turned round: a mark
    /// shows it in the column's title. The list sorts nothing itself.
    pub sorted: Option<(usize, bool)>,
    /// Whether a line of column titles shows over the rows.
    header: bool,
    /// The side of the picture a row starts with; 0 for none.
    picture: i32,
    /// How high a row is.
    row_h: i32,
    /// The rows that are headings over the rows after them: they cannot be chosen.
    heads: Vec<usize>,
    /// What each row starts with, for a list whose rows start with an icon; empty for a
    /// list with none.
    icons: Vec<Option<Icon>>,
    count: usize,
    first: usize,
    chosen: Option<usize>,
    /// Whether more than one row can be picked at once: with the key that adds a row, or
    /// the one that reaches from the row picked before.
    many: bool,
    /// The rows picked, as stretches from a first row to a last, in order and apart. With
    /// one row at a time it is the row chosen.
    picked: Vec<(usize, usize)>,
    /// The row a stretch reaches from.
    anchor: Option<usize>,
    /// The rows that stand out from the others, as the track that plays does.
    marked: Vec<usize>,
    /// While the handle is dragged: how far under the handle's top the mouse took it.
    held: Option<i32>,
}

impl List {
    /// An empty list of `columns`, with their titles over the rows when `header` says so.
    pub fn new(columns: Vec<Column>, header: bool) -> List {
        List {
            columns,
            sorted: None,
            header,
            picture: 0,
            row_h: ROW_H,
            heads: Vec::new(),
            icons: Vec::new(),
            count: 0,
            first: 0,
            chosen: None,
            many: false,
            picked: Vec::new(),
            anchor: None,
            marked: Vec::new(),
            held: None,
        }
    }

    /// Gives every row a picture at its start, or none: rows with one are higher.
    pub fn set_pictured(&mut self, pictured: bool) {
        (self.picture, self.row_h) = if pictured {
            (PICTURE, PICTURED_H)
        } else {
            (0, ROW_H)
        };
    }

    /// Gives every row a small picture at its start, or none. The rows are as high
    /// either way, so that a list which loses its pictures does not jump.
    pub fn set_thumbs(&mut self, thumbs: bool) {
        (self.picture, self.row_h) = (if thumbs { THUMB } else { 0 }, THUMB_H);
    }

    /// Whether rows have a picture.
    pub fn pictured(&self) -> bool {
        self.picture > 0
    }

    /// Has the rows start with icons, `icons` row for row, and the rows `heads` be
    /// headings over the rows after them, which cannot be chosen. For a short list that
    /// is known whole, as a list of places is.
    pub fn set_marks(&mut self, heads: Vec<usize>, icons: Vec<Option<Icon>>) {
        (self.heads, self.icons, self.row_h) = (heads, icons, ICON_H);
    }

    /// Whether `row` is a heading.
    pub fn is_head(&self, row: usize) -> bool {
        self.heads.contains(&row)
    }

    /// How high a row is.
    pub fn row_height(&self) -> i32 {
        self.row_h
    }

    /// How much of a row's start its picture or icon takes, with the room after it.
    fn lead(&self) -> i32 {
        match (self.picture, self.icons.is_empty()) {
            (0, true) => 0,
            (0, false) => icon::SIDE as i32 + INSET,
            (side, _) => side + INSET,
        }
    }

    /// How many rows the list has.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The list is another one now, of `count` rows: none is chosen, and it shows from its
    /// start.
    pub fn reset(&mut self, count: usize) {
        (self.count, self.first, self.chosen) = (count, 0, None);
        self.picked.clear();
        self.anchor = None;
    }

    /// The same list has `count` rows now: the row chosen stays chosen while there is such
    /// a row, and the list stays where it is as far as it reaches.
    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        self.chosen = self.chosen.filter(|row| *row < count);
        self.anchor = self.anchor.filter(|row| *row < count);
        self.picked.retain_mut(|(first, last)| {
            *last = (*last).min(count.saturating_sub(1));
            *first < count
        });
        self.first = self.first.min(count.saturating_sub(1));
    }

    /// Has `rows` stand out from the others, in place of those that did: what names
    /// such a row shows in the accent's color, in bold. The list keeps them through
    /// [`List::reset`] and [`List::set_count`].
    pub fn mark(&mut self, rows: &[usize]) {
        if self.marked != rows {
            self.marked = rows.to_vec();
        }
    }

    /// The rows that stand out from the others.
    pub fn marked(&self) -> &[usize] {
        &self.marked
    }

    /// The first row in sight, as the list was left: [`List::shown`] says the one that
    /// shows in a list of a height.
    pub fn first(&self) -> usize {
        self.first
    }

    /// Has the list show from `first` on, as far as it reaches.
    pub fn set_first(&mut self, first: usize) {
        self.first = first.min(self.count.saturating_sub(1));
    }

    /// The row chosen: the one picked last.
    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// Lets more than one row be picked at once, or one at a time.
    pub fn set_many(&mut self, many: bool) {
        self.many = many;
    }

    /// The rows picked, as stretches from a first row to a last one, both among them, in
    /// the list's order.
    pub fn picked(&self) -> &[(usize, usize)] {
        &self.picked
    }

    /// Picks every row, in a list that lets more than one be picked.
    pub fn pick_all(&mut self) {
        if self.many && self.count > 0 {
            self.picked = vec![(0, self.count - 1)];
            self.anchor = Some(0);
            self.chosen = self.chosen.or(Some(0));
        }
    }

    /// How many rows are picked.
    pub fn picked_count(&self) -> usize {
        self.picked
            .iter()
            .map(|(first, last)| last - first + 1)
            .sum()
    }

    fn is_picked(&self, row: usize) -> bool {
        self.picked
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&row))
    }

    /// Picks `row` as the keys held say: alone; with `add`, as one more or one fewer; with
    /// `reach`, with every row between it and the one picked before.
    fn pick(&mut self, row: usize, (add, reach): (bool, bool)) {
        if self.is_head(row) {
            return;
        }
        let from = self.anchor.filter(|_| reach && self.many);
        if let Some(from) = from {
            self.picked = vec![(from.min(row), from.max(row))];
        } else if add && self.many {
            self.anchor = Some(row);
            if self.is_picked(row) {
                // the stretch it is in becomes what is before it and what is after it
                let mut rest = Vec::new();
                for (first, last) in self.picked.drain(..) {
                    if !(first..=last).contains(&row) {
                        rest.push((first, last));
                        continue;
                    }
                    rest.extend((first < row).then(|| (first, row - 1)));
                    rest.extend((row < last).then(|| (row + 1, last)));
                }
                self.picked = rest;
            } else {
                self.picked.push((row, row));
                self.picked.sort_unstable();
            }
        } else {
            self.anchor = Some(row);
            self.picked = vec![(row, row)];
        }
        self.chosen = Some(row);
    }

    /// Chooses `row`, or none, in a list `height` high, and brings it into view. It is
    /// the one row picked then.
    pub fn choose(&mut self, row: Option<usize>, height: i32) {
        let row = row
            .filter(|_| self.count > 0)
            .map(|row| row.min(self.count - 1))
            // a heading stands for the row after it
            .and_then(|row| self.near(row, true));
        if let Some(row) = row {
            self.pick(row, (false, false));
        } else {
            (self.chosen, self.anchor) = (None, None);
            self.picked.clear();
        }
        self.show(height);
    }

    /// The row at `row` that can be chosen, or the nearest one after it, or before it:
    /// `down` says which way is tried first. `None` for a list of headings alone.
    fn near(&self, row: usize, down: bool) -> Option<usize> {
        let after = (row..self.count).find(|at| !self.is_head(*at));
        let before = (0..=row.min(self.count.saturating_sub(1)))
            .rev()
            .find(|at| !self.is_head(*at));
        if down {
            after.or(before)
        } else {
            before.or(after)
        }
    }

    /// Brings the row chosen into view.
    fn show(&mut self, height: i32) {
        let (Some(row), fit) = (self.chosen, self.fit(height)) else {
            return;
        };
        if row < self.first {
            // with the heading it stands under, when that is the row before it
            let head = row > 0 && self.is_head(row - 1);
            self.first = row - usize::from(head);
        } else if row >= self.first + fit {
            self.first = row + 1 - fit;
        }
    }

    /// How many whole rows show in a list `height` high: one at least.
    pub fn fit(&self, height: i32) -> usize {
        let rows = height - if self.header { HEAD_H } else { 0 };
        (rows / self.row_height()).max(1) as usize
    }

    /// The rows that show in a list `height` high: the first, and how many.
    pub fn shown(&self, height: i32) -> (usize, usize) {
        let first = self.first.min(self.last_first(height));
        (first, (self.count - first).min(self.fit(height)))
    }

    /// The highest row that can be the first in sight.
    fn last_first(&self, height: i32) -> usize {
        self.count.saturating_sub(self.fit(height))
    }

    /// Where the rows are in the list's box `at`.
    fn rows_rect(&self, at: Rect) -> Rect {
        let head = if self.header { HEAD_H } else { 0 };
        Rect::new(at.left, at.top + head, at.width, at.height - head)
    }

    /// The left edge and the width of every column in a list `width` wide.
    /// A column that is left out, for a list too narrow for all of them, has no width.
    fn spans(&self, width: i32) -> Vec<(i32, i32)> {
        let room = width - BAR_W;
        // how many of the columns that can be spared are left out, the highest first
        let mut spared: Vec<u8> = self.columns.iter().map(|c| c.spare).collect();
        spared.retain(|spare| *spare > 0);
        spared.sort_unstable_by(|a, b| b.cmp(a));
        spared.dedup();
        let mut out = 0;
        let part = loop {
            let shows = |column: &&Column| !spared[..out].contains(&column.spare);
            let fixed: i32 = self.columns.iter().filter(shows).map(|c| c.width).sum();
            let sharing = self.columns.iter().filter(shows).filter(|c| c.width == 0);
            let (parts, least) = sharing.fold((0, i32::MAX), |(parts, least), c| {
                (parts + c.weight, least.min(c.weight))
            });
            let part = (room - fixed).max(0) / parts.max(1);
            // the narrowest sharing column has its least, or nothing more can go
            if part.saturating_mul(least) >= SHARE_LEAST || out == spared.len() {
                break part;
            }
            out += 1;
        };
        let mut left = 0;
        let spans = self.columns.iter().map(|column| {
            let wide = match (column.width, spared[..out].contains(&column.spare)) {
                (_, true) => 0,
                (0, false) => part * column.weight,
                (wide, false) => wide,
            };
            // never past the list's own edge
            let wide = wide.min((room - left).max(0));
            left += wide;
            (left - wide, wide)
        });
        spans.collect()
    }

    /// The handle the list is scrolled by, in the box `at`: its top and its height.
    /// `None` when all the rows show.
    fn handle(&self, at: Rect) -> Option<(i32, i32)> {
        let rows = self.rows_rect(at);
        let fit = self.fit(at.height);
        if self.count <= fit {
            return None;
        }
        let track = rows.height - 4;
        let tall = ((fit as f32 / self.count as f32 * track as f32) as i32).max(HANDLE_LEAST);
        let (first, _) = self.shown(at.height);
        let down = (track - tall) as f32 * first as f32 / self.last_first(at.height) as f32;
        Some((rows.top + 2 + down as i32, tall.min(track)))
    }

    /// The part of the list, in its box `at`, that `x`, `y` is on.
    pub fn hit(&self, at: Rect, x: i32, y: i32) -> Option<Hit> {
        if x < at.left || x >= at.right() || y < at.top || y >= at.bottom() {
            return None;
        }
        let rows = self.rows_rect(at);
        if y < rows.top {
            let spans = self.spans(at.width);
            let column = spans
                .iter()
                .position(|(left, wide)| *wide > 0 && x - at.left < left + wide);
            return column.map(Hit::Head);
        }
        if x >= at.right() - BAR_W && self.handle(at).is_some() {
            return Some(Hit::Bar);
        }
        let (first, _) = self.shown(at.height);
        let row = first + ((y - rows.top) / self.row_height()) as usize;
        (row < self.count && !self.is_head(row)).then_some(Hit::Row(row))
    }

    /// The mouse went down at `x`, `y` in the list's box `at`: a row is chosen, and the
    /// strip at the right takes the list to where it was pressed. Gives what was hit.
    pub fn press(&mut self, at: Rect, x: i32, y: i32) -> Option<Hit> {
        self.press_with(at, x, y, (false, false))
    }

    /// The same with keys held, in a list that lets more than one row be picked
    /// ([`List::set_many`]): with `add` the row pressed joins the rows picked, or leaves
    /// them; with `reach` every row from the one picked before to it is picked.
    pub fn press_with(&mut self, at: Rect, x: i32, y: i32, held: (bool, bool)) -> Option<Hit> {
        let hit = self.hit(at, x, y);
        match hit {
            Some(Hit::Row(row)) => self.pick(row, held),
            Some(Hit::Bar) => {
                let (top, tall) = self.handle(at).unwrap_or((0, 0));
                // on the handle it is held where it was taken; beside it, by its middle
                let on_it = y >= top && y < top + tall;
                self.held = Some(if on_it { y - top } else { tall / 2 });
                self.drag(at, y);
            }
            _ => {}
        }
        hit
    }

    /// The mouse moved to the height `y` with the button down: a handle that is held goes
    /// along. True when other rows show now.
    pub fn drag(&mut self, at: Rect, y: i32) -> bool {
        let (Some(held), Some((_, tall))) = (self.held, self.handle(at)) else {
            return false;
        };
        let rows = self.rows_rect(at);
        let reach = (rows.height - 4 - tall).max(1);
        let down = (y - held - rows.top - 2).clamp(0, reach);
        let last = self.last_first(at.height);
        let first = (down as f64 / f64::from(reach) * last as f64).round() as usize;
        let changed = first != self.first;
        self.first = first;
        changed
    }

    /// The mouse came up.
    pub fn release(&mut self) {
        self.held = None;
    }

    /// The wheel turned by `rows` rows over a list `height` high, down for more than 0.
    /// True when other rows show now.
    pub fn wheel(&mut self, rows: i32, height: i32) -> bool {
        let last = self.last_first(height) as i64;
        let first = (self.first as i64 + i64::from(rows)).clamp(0, last) as usize;
        let changed = first != self.first;
        self.first = first;
        changed
    }

    /// Answers a key by its name in a list `height` high: the arrows up and down, the page
    /// keys, Home and End choose another row; with `shift+` before them, in a list that
    /// lets more than one row be picked, every row from the one picked before to there is
    /// picked. True when the key was one of these.
    pub fn key(&mut self, key: &str, height: i32) -> bool {
        let (key, reach) = match key.strip_prefix("shift+") {
            Some(plain) if self.many => (plain, true),
            _ => (key, false),
        };
        let page = self.fit(height) as i64 - 1;
        let last = self.count as i64 - 1;
        // with no row chosen, down goes to the first and up to the last
        let (from_top, from_end) = match self.chosen {
            Some(row) => (row as i64, row as i64),
            None => (-1, last + 1),
        };
        let to = match key {
            "up" => from_end - 1,
            "down" => from_top + 1,
            "pageup" => from_end - page.max(1),
            "pagedown" => from_top + page.max(1),
            "home" => 0,
            "end" => last,
            _ => return false,
        };
        if last >= 0 {
            // past a heading, on in the way the key goes
            let down = to >= from_top.min(from_end);
            if let Some(row) = self.near(to.clamp(0, last) as usize, down) {
                self.pick(row, (false, reach));
            }
            self.show(height);
        }
        true
    }

    /// The list as shapes in its box `at`. `lit` says whether the keys go to it, which
    /// shows in the color of the row chosen, `over` what the mouse is on, and `row` gives
    /// a row's cells, one for each column; `picture` gives a row's picture, where rows
    /// have one. A list of one size always gives as many shapes.
    pub(crate) fn draw(
        &self,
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
        out.fill(x, y, w, h, 6.0, p.card);
        let spans = self.spans(at.width);
        if self.header {
            self.draw_head(out, at, p, over, &spans);
        }
        let rows = self.rows_rect(at);
        let (first, showing) = self.shown(at.height);
        // the column that shares what is left is the one that names the row
        let sharing = self.columns.iter().position(|column| column.width == 0);
        let main = sharing.unwrap_or(0);
        for n in 0..self.fit(at.height) {
            let (index, there) = (first + n, n < showing);
            let cells = if there { row(index) } else { Vec::new() };
            let top = (rows.top + n as i32 * high) as f32;
            let head = there && self.is_head(index);
            let chosen = there && self.is_picked(index);
            let under = there && over == Some(Hit::Row(index));
            let back = match (chosen, lit, under) {
                (true, true, _) => p.accent,
                (true, false, _) => p.select,
                (false, _, true) => p.hover,
                (false, _, false) => Color(0),
            };
            out.fill(
                x + 3.0,
                top + 1.0,
                w - 6.0 - BAR_W as f32,
                high as f32 - 2.0,
                4.0,
                back,
            );
            let bright = chosen && lit;
            // the picture, or the place of one
            let shown = (self.pictured() && there).then(|| picture(index));
            let blank = if shown.is_some() { p.control } else { Color(0) };
            let side = self.picture as f32;
            let edge = (high as f32 - side) / 2.0;
            let round = if self.picture > THUMB { 4.0 } else { 3.0 };
            out.image(
                x + INSET as f32,
                top + edge,
                side,
                side,
                round,
                shown.flatten(),
                blank,
            );
            // or the icon
            if !self.icons.is_empty() {
                let ink = if bright { p.knob } else { p.dim };
                let edge = (high as f32 - icon::SIDE) / 2.0;
                match self.icons.get(index).copied().flatten().filter(|_| there) {
                    Some(icon) => icon.draw(out, x + INSET as f32 + 2.0, top + edge, ink),
                    None => Icon::blank(out),
                }
            }
            let marked = there && self.marked.contains(&index);
            for (place, (column, (left, wide))) in self.columns.iter().zip(&spans).enumerate() {
                let said = cells.get(place).map_or("", String::as_str);
                // one column says what the row is; the others say more of it
                let names = place == main;
                let ink = match (bright, names) {
                    _ if head => p.dim,
                    (true, _) => p.knob,
                    (false, true) if marked => p.accent,
                    (false, true) => p.text,
                    (false, false) => p.dim,
                };
                let cy = top + high as f32 / 2.0;
                // the first column starts after the picture or the icon; a heading
                // has neither
                let taken = if place == 0 && !head { self.lead() } else { 0 };
                let room = (*wide - 2 * INSET - taken).max(0) as f32;
                let from = x + (*left + INSET + taken) as f32;
                // a column that is left out says nothing
                let said = if *wide > 0 { said } else { "" };
                if head {
                    // lower in its row, over the rows it names
                    out.text(said, from + 2.0, cy + 3.0, SMALL, true, ink, room, Cut::End);
                } else if column.right {
                    out.text_right(said, from + room, cy, TEXT, ink, room);
                } else {
                    let bold = marked && names;
                    out.text(said, from, cy, TEXT, bold, ink, room, Cut::End);
                }
            }
        }
        // where the rows shown are in the whole list
        let (top, tall) = self.handle(at).unwrap_or((rows.top, 0));
        let held = self.held.is_some() || over == Some(Hit::Bar);
        let bar = match (tall > 0, held) {
            (false, _) => Color(0),
            (true, true) => p.dim.alpha(190),
            (true, false) => p.dim.alpha(110),
        };
        out.fill(x + w - 8.0, top as f32, 4.0, tall as f32, 2.0, bar);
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
            let said = out.width(&column.title, SMALL, true).min(room);
            let start = if column.right {
                from + whole - said
            } else {
                from
            };
            out.text(&column.title, start, cy, SMALL, true, ink, room, Cut::End);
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
