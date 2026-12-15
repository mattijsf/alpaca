// SPDX-License-Identifier: GPL-3.0-or-later

//! A list of rows in columns, of any length. The list knows how many rows there are, which
//! one is chosen and which is the first in sight; the rows themselves are asked for when it
//! draws, and only those that show. So a list of a few hundred thousand rows costs what a
//! list of twenty does.
//!
//! A list is a part of a window ([`crate::browser`]): it is told the box it has, in the
//! window's units, with every call that needs it.

mod draw;

use std::time::{Duration, Instant};

use crate::icon::{self, Icon};
use crate::Rect;

/// How long an inline `▶` or `+` click confirmation stays visible.
pub(crate) const PLAY_CONFIRM: Duration = Duration::from_millis(650);
pub(crate) const QUEUE_CONFIRM: Duration = Duration::from_millis(900);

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
/// The least a tile is wide, in a list whose rows are tiles ([`List::set_tiles`]).
pub const TILE: i32 = 112;
/// On touch screens, tiles use a bold 2-column phone grid (3+ on tablets).
const TOUCH_TILE: i32 = 160;
/// The side of the picture a tile is given: no tile's picture shows larger than that.
pub const TILE_PICTURE: i32 = 136;
const TOUCH_TILE_PICTURE: i32 = 180;
/// The room around a tile's picture, and under it for the tile's two lines.
const TILE_PAD: i32 = 8;
const TILE_LINES: i32 = 40;
/// How high the line of column titles is.
pub const HEAD_H: i32 = 24;
/// The room left and right of a cell's text.
const INSET: i32 = 8;
/// How much further in a row starts that stands under another ([`List::set_nested`]).
pub const NEST: i32 = 14;
/// How much of a row's end the mark takes that shows or hides the rows under it
/// ([`List::set_folds`]).
pub const FOLD_W: i32 = 22;
/// How much of a row's end each inline playback action (`▶` or `+`) takes
/// ([`List::set_actions`]).
pub const ACTION_W: i32 = 22;
/// How far in from the scroll strip the inline row actions sit.
pub const ACTION_INSET: i32 = 6;
/// Side of each floating playback action button on a hovered tile's cover, in units.
pub const TILE_ACTION: i32 = 24;
pub(crate) const TILE_ACTION_PAD: i32 = 6;
pub(crate) const TILE_ACTION_GAP: i32 = 4;
/// How much of a touch row's end the per-row overflow (`⋮`) button takes ([`List::set_more`]).
pub const MORE_W: i32 = 36;
/// The strip at the right the list is scrolled by, and the least its handle is high.
const BAR_W: i32 = 12;
const HANDLE_LEAST: i32 = 24;
/// The least a column that shares what is left is wide.
const SHARE_LEAST: i32 = 60;
/// The size of a row's text, and of a column's title.
const TEXT: f32 = 13.0;
const SMALL: f32 = 11.0;
/// For a finger ([`List::set_touch`]): how much higher a row is, how much larger its
/// picture, and the sizes of the text.
const TOUCH_HIGHER: i32 = 24;
const TOUCH_LARGER: i32 = 14;
/// On touch screens, track rows use a 46dp cover inside a 60dp row (matching mobile players).
const TOUCH_THUMB: i32 = 46;
const TOUCH_THUMB_H: i32 = 60;
const TOUCH_TEXT: f32 = 15.5;
const TOUCH_SMALL: f32 = 13.0;
/// Top and bottom internal padding inside a touch list card so the first and last rows
/// do not kiss the rounded card edge.
pub const TOUCH_PAD: i32 = 6;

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
    /// Whether what a row says in it leads somewhere: the text then answers the mouse
    /// apart from its row ([`Hit::Link`]).
    pub link: bool,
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
            link: false,
        }
    }

    /// The same column with what a row says in it leading somewhere.
    #[must_use]
    pub fn link(mut self) -> Column {
        self.link = true;
        self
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
    /// What a row says in a column whose cells lead somewhere ([`Column::link`]): the
    /// row, and the column's place. It is on its row as well.
    Link(usize, usize),
    /// The mark at the end of a row that shows or hides the rows under it
    /// ([`List::set_folds`]), by the row. It is not on its row: a press on it picks
    /// nothing.
    Fold(usize),
    /// The overflow (`⋮`) button at the end of a touch row ([`List::set_more`]), by the row.
    More(usize),
    /// The inline button on a row or tile that plays all of it ([`List::set_actions`]).
    Play(usize),
    /// The inline button on a row or tile that adds all of it to the playlist
    /// ([`List::set_actions`]).
    Enqueue(usize),
    /// The strip the list is scrolled by.
    Bar,
}

impl Hit {
    /// The row it is on, also for what the row says in a column that leads somewhere.
    /// Inline buttons at a row's end (`Fold`, `More`, `Play`, `Enqueue`) are not the row
    /// itself: pressing them does not pick the row.
    pub fn row(self) -> Option<usize> {
        match self {
            Hit::Row(row) | Hit::Link(row, _) => Some(row),
            Hit::Head(_)
            | Hit::Fold(_)
            | Hit::More(_)
            | Hit::Play(_)
            | Hit::Enqueue(_)
            | Hit::Bar => None,
        }
    }

    /// The row it belongs to, including inline playback controls on that row or tile.
    pub fn on_row(self) -> Option<usize> {
        match self {
            Hit::Row(row) | Hit::Link(row, _) | Hit::Play(row) | Hit::Enqueue(row) => Some(row),
            Hit::Head(_) | Hit::Fold(_) | Hit::More(_) | Hit::Bar => None,
        }
    }
}

/// What a row says in a column that leads somewhere, as it was last drawn: where its
/// text is, from the list's left edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Link {
    row: usize,
    column: usize,
    left: i32,
    right: i32,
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
    /// The column whose text picks the colors of what stands for a picture a row does not
    /// have ([`crate::tint`]); with none it is gray. Tiles go by their name.
    tint_by: Option<usize>,
    /// A row that shows another's picture and colors in place of its own: the row of
    /// all albums, when there is one album.
    stand_in: Option<(usize, usize)>,
    /// How high a row is.
    row_h: i32,
    /// Whether the rows are for a finger: higher, with larger pictures and text.
    touch: bool,
    /// Extra bottom scroll padding (in units) so content scrolls behind a system gesture bar
    /// while still clearing it when scrolled to the bottom.
    bottom_inset: i32,
    /// The rows that are headings over the rows after them: they cannot be chosen.
    heads: Vec<usize>,
    /// What each row starts with, for a list whose rows start with an icon; empty for a
    /// list with none.
    icons: Vec<Option<Icon>>,
    /// The rows that stand under a row before them, in order: they start further in.
    nested: Vec<usize>,
    /// The rows that have rows under them to show or hide, in order, each with whether
    /// they show: a mark at the row's end says which.
    folds: Vec<(usize, bool)>,
    /// Whether the rows are tiles, side by side as many as the list's width holds, each
    /// a picture over two lines.
    tiles: bool,
    /// How wide the list is, as it was last told: what tiles are laid out by.
    wide: i32,
    count: usize,
    first: usize,
    /// In a list for a finger, how far the rows have gone up past the top of the first
    /// line in sight, in units: less than a line.
    nudge: f32,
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
    /// The cells in sight that lead somewhere, as they were last drawn: only what the
    /// listener sees a name in answers as one.
    links: Vec<Link>,
    /// Whether touch rows show a per-row overflow (`⋮`) button on their right edge.
    more: bool,
    /// Whether hovered desktop rows and tiles offer inline play (`▶`) and enqueue (`+`)
    /// buttons.
    actions: bool,
    /// Brief visual confirmation on a row's inline button: `(row, is_play, when)`.
    confirm: Option<(usize, bool, Instant)>,
    /// Normalized progress `0.0..=1.0` of the active confirmation animation.
    confirm_t: f32,
    /// Animation phase (seconds) for the 3-bar playing equalizer indicator; 0.0 when static.
    viz_phase: f32,
}

impl List {
    /// An empty list of `columns`, with their titles over the rows when `header` says so.
    pub fn new(columns: Vec<Column>, header: bool) -> List {
        List {
            columns,
            sorted: None,
            header,
            picture: 0,
            tint_by: None,
            stand_in: None,
            row_h: ROW_H,
            touch: false,
            bottom_inset: 0,
            heads: Vec::new(),
            icons: Vec::new(),
            nested: Vec::new(),
            folds: Vec::new(),
            tiles: false,
            wide: 0,
            count: 0,
            first: 0,
            nudge: 0.0,
            chosen: None,
            many: false,
            picked: Vec::new(),
            anchor: None,
            marked: Vec::new(),
            held: None,
            links: Vec::new(),
            more: false,
            actions: false,
            confirm: None,
            confirm_t: 0.0,
            viz_phase: 0.0,
        }
    }

    /// Has a row with no picture show two soft colors picked by its text in the column
    /// `tint_by` in its place, or with none a gray square.
    pub fn set_tint_by(&mut self, tint_by: Option<usize>) {
        self.tint_by = tint_by;
    }

    /// Has the row `stand_in.0` show the picture and the colors of the row `stand_in.1`
    /// in place of its own, or no row another's.
    pub fn set_stand_in(&mut self, stand_in: Option<(usize, usize)>) {
        self.stand_in = stand_in;
    }

    /// The row that shows another's picture and colors, and that other row.
    pub fn stand_in(&self) -> Option<(usize, usize)> {
        self.stand_in
    }

    /// The row whose picture and colors `row` shows: its own, or the one it stands in for.
    pub(crate) fn pictured_as(&self, row: usize) -> usize {
        match self.stand_in {
            Some((stands, for_row)) if stands == row && for_row < self.count => for_row,
            _ => row,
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

    /// Makes the rows fit a finger, as on a phone: higher, their pictures and their text
    /// larger, and in a list of columns no titles over them: a row says what names it,
    /// its last column that stands at the right (a track's length) beside that, and what
    /// its other columns say in a line under it. Or a mouse again.
    pub fn set_touch(&mut self, touch: bool) {
        self.touch = touch;
    }

    /// Shows or hides a per-row overflow (`⋮`) button at the right edge of touch rows.
    pub fn set_more(&mut self, more: bool) {
        self.more = more;
    }

    /// Shows or hides inline play (`▶`) and enqueue (`+`) buttons on hovered rows and
    /// tiles when used with a mouse.
    pub fn set_actions(&mut self, actions: bool) {
        self.actions = actions;
    }

    /// Whether hovered desktop rows and tiles offer inline play and enqueue buttons.
    pub fn actions(&self) -> bool {
        self.actions
    }

    pub(crate) fn has_actions(&self) -> bool {
        !self.touch && self.actions
    }

    /// Triggers a brief confirmation animation (`▶` pulse or `✓` checkmark + ripple) on
    /// `row`'s inline action button.
    pub(crate) fn confirm_action(&mut self, row: usize, play: bool, now: Instant) {
        self.confirm = Some((row, play, now));
        self.confirm_t = 0.0;
    }

    /// Active confirmation state for `row`: `Some((is_play, progress))` with `progress` in `0.0..1.0`.
    pub(crate) fn confirmed(&self, row: usize) -> Option<(bool, f32)> {
        self.confirm
            .and_then(|(at, play, _)| (at == row).then_some((play, self.confirm_t)))
    }

    /// Whether any confirmation animation is currently active on this list.
    pub(crate) fn confirming(&self) -> bool {
        self.confirm.is_some()
    }

    /// Advances or clears an active confirmation animation. Returns true when redrawn.
    pub(crate) fn tick_confirm(&mut self, now: Instant) -> bool {
        let Some((_, play, at)) = self.confirm else {
            return false;
        };
        let keep = if play { PLAY_CONFIRM } else { QUEUE_CONFIRM };
        let t = now.saturating_duration_since(at).as_secs_f32() / keep.as_secs_f32();
        if t >= 1.0 {
            self.confirm = None;
            self.confirm_t = 0.0;
        } else {
            self.confirm_t = t;
        }
        true
    }

    /// Sets the animation phase (in seconds) for the 3-bar playing indicator on marked rows.
    pub fn set_viz_phase(&mut self, phase: f32) {
        self.viz_phase = phase;
    }

    /// Whether any row in the list is marked (e.g. currently playing).
    pub fn has_marked(&self) -> bool {
        !self.marked.is_empty()
    }

    /// The side of a row's picture as it shows, in units; 0 for none.
    pub fn picture_side(&self) -> i32 {
        self.side()
    }

    /// Whether the line of column titles shows: not for a finger, whose rows say what
    /// the columns would in two lines.
    fn titled(&self) -> bool {
        self.header && !self.touch
    }

    /// Whether the rows say what their columns would in two lines, for a finger.
    fn stacked(&self) -> bool {
        self.header && self.touch
    }

    /// The side of a row's picture as it shows; 0 for none.
    fn side(&self) -> i32 {
        match (self.picture, self.touch) {
            (0, _) => 0,
            (THUMB, true) => TOUCH_THUMB,
            (side, true) => side + TOUCH_LARGER,
            (side, false) => side,
        }
    }

    /// The size of a row's text.
    fn text(&self) -> f32 {
        if self.touch {
            TOUCH_TEXT
        } else {
            TEXT
        }
    }

    /// The size of a heading's text and a column's title.
    fn small(&self) -> f32 {
        if self.touch {
            TOUCH_SMALL
        } else {
            SMALL
        }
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

    /// Has the rows `rows` stand under a row before them, as what a place holds stands
    /// under the place: they start further in. For a list that is known whole.
    pub fn set_nested(&mut self, mut rows: Vec<usize>) {
        rows.sort_unstable();
        self.nested = rows;
    }

    /// Has the rows `rows` end with a mark that shows or hides the rows under them:
    /// each with whether those show now. The list hides nothing itself: a press on the
    /// mark is told ([`Hit::Fold`]), and whoever lays the list out leaves the rows out.
    /// For a list whose rows start with icons ([`List::set_marks`]): only there the
    /// mark is drawn.
    pub fn set_folds(&mut self, mut rows: Vec<(usize, bool)>) {
        rows.sort_unstable();
        self.folds = rows;
    }

    /// Whether the rows under `row` show; `None` for a row with no such mark.
    pub fn fold(&self, row: usize) -> Option<bool> {
        let at = self
            .folds
            .binary_search_by_key(&row, |(row, _)| *row)
            .ok()?;
        Some(self.folds[at].1)
    }

    /// How much further in `row` starts than the others.
    fn nest(&self, row: usize) -> i32 {
        if self.nested.binary_search(&row).is_ok() {
            NEST
        } else {
            0
        }
    }

    /// Shows the rows as tiles, or as rows again. A tile is a picture with the row's
    /// first cell under it and its second under that; the list has as many side by side
    /// as its width holds ([`List::set_wide`]).
    pub fn set_tiles(&mut self, tiles: bool) {
        self.tiles = tiles;
        // the first in sight starts a line of them
        self.first -= self.first % self.across();
        self.nudge = 0.0;
    }

    /// Whether the rows are tiles.
    pub fn tiles(&self) -> bool {
        self.tiles
    }

    /// Tells the list how wide it is: tiles are laid out by it.
    pub fn set_wide(&mut self, wide: i32) {
        self.wide = wide;
        self.first -= self.first % self.across();
        self.nudge = 0.0;
    }

    /// How many rows stand side by side: one, or as many tiles as the width holds.
    pub fn across(&self) -> usize {
        if self.tiles {
            let (room, min_w) = if self.touch {
                (self.wide - 16, TOUCH_TILE)
            } else {
                (self.wide - BAR_W, TILE)
            };
            (room / min_w).max(1) as usize
        } else {
            1
        }
    }

    /// The side of a tile's picture as it shows, in units.
    pub fn tile_picture(&self) -> i32 {
        let cap = if self.touch {
            TOUCH_TILE_PICTURE
        } else {
            TILE_PICTURE
        };
        (self.tile_width() - 2 * TILE_PAD).clamp(1, cap)
    }

    /// How wide a tile is: the width shared among those side by side.
    fn tile_width(&self) -> i32 {
        let room = if self.touch {
            self.wide - 16
        } else {
            self.wide - BAR_W
        };
        (room / self.across() as i32).max(1)
    }

    /// How high a row is, or a line of tiles.
    pub fn row_height(&self) -> i32 {
        match (self.tiles, self.touch) {
            (true, _) => self.tile_width() + TILE_LINES,
            (false, true) if self.row_h == THUMB_H => TOUCH_THUMB_H,
            (false, true) => self.row_h + TOUCH_HIGHER,
            (false, false) => self.row_h,
        }
    }

    /// How much of a row's start its picture or icon takes, with the room after it.
    fn lead(&self) -> i32 {
        let gap = if self.touch && self.side() > 0 {
            12
        } else {
            INSET
        };
        match (self.side(), self.icons.is_empty()) {
            (0, true) => 0,
            (0, false) => icon::SIDE as i32 + INSET,
            (side, _) => side + gap,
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
        self.nudge = 0.0;
        self.picked.clear();
        self.anchor = None;
        self.confirm = None;
        self.confirm_t = 0.0;
        // other rows say other names
        self.links.clear();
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
        self.first -= self.first % self.across();
        self.nudge = 0.0;
        // the rows may say other names now
        self.links.clear();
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

    /// Has the list `height` high show from `first` on, as far as it reaches with its
    /// last row at its bottom. True when other rows show now.
    pub fn scroll_to(&mut self, first: usize, height: i32) -> bool {
        let first = first.min(self.last_first(height));
        let first = first - first % self.across();
        let changed = first != self.first || self.nudge != 0.0;
        (self.first, self.nudge) = (first, 0.0);
        changed
    }

    /// Has the list show from `first` on, as far as it reaches.
    pub fn set_first(&mut self, first: usize) {
        self.first = first.min(self.count.saturating_sub(1));
        self.first -= self.first % self.across();
        self.nudge = 0.0;
    }

    /// How far the rows have gone up, in units: the lines over the first in sight, and
    /// the part of that line a finger took them past.
    pub fn offset(&self) -> f32 {
        let lines = self.first / self.across();
        lines as f32 * self.row_height() as f32 + self.nudge
    }

    /// Sets extra bottom scroll padding (in units) so content scrolls behind a system
    /// navigation/gesture bar while still allowing the last row to clear it.
    pub fn set_bottom_inset(&mut self, inset: i32) {
        self.bottom_inset = inset.max(0);
    }

    /// The furthest the rows of a list `height` high go up: as far as puts the last line
    /// at the bottom.
    pub fn reach(&self, height: i32) -> f32 {
        let lines = self.count.div_ceil(self.across());
        let all = lines as f32 * self.row_height() as f32 + self.bottom_pad() as f32;
        (all - self.rows_rect(Rect::new(0, 0, 0, height)).height as f32).max(0.0)
    }

    /// Has the rows of a list `height` high gone up by `offset` units, within what they
    /// reach, as a finger takes them: by part of a line too. True when they moved.
    pub fn scroll_by_offset(&mut self, offset: f32, height: i32) -> bool {
        let offset = offset.clamp(0.0, self.reach(height));
        let high = self.row_height().max(1) as f32;
        let line = (offset / high).floor();
        let first = line as usize * self.across();
        let nudge = offset - line * high;
        let changed = first != self.first || nudge != self.nudge;
        (self.first, self.nudge) = (first, nudge);
        changed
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

    /// Picks `row` alone, as a press on it does: the list stays where it is.
    pub fn pick_alone(&mut self, row: usize) {
        if row < self.count {
            self.pick(row, (false, false));
        }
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
        // the line the row is in, by the first row of it
        let across = self.across();
        let line = row - row % across;
        if line < self.first || (line == self.first && self.nudge > 0.0) {
            // with the heading it stands under, when that is the row before it
            let head = line > 0 && self.is_head(line - 1);
            (self.first, self.nudge) = (line - usize::from(head), 0.0);
        } else if line >= self.first + fit {
            (self.first, self.nudge) = (line + across - fit, 0.0);
        }
    }

    fn pad(&self) -> i32 {
        if self.touch {
            TOUCH_PAD
        } else {
            0
        }
    }

    fn bottom_pad(&self) -> i32 {
        if self.touch {
            TOUCH_PAD + self.bottom_inset
        } else {
            0
        }
    }

    /// How many whole rows show in a list `height` high: one at least, and of tiles
    /// one line of them.
    pub fn fit(&self, height: i32) -> usize {
        let rows = height - if self.titled() { HEAD_H } else { 0 } - self.pad();
        (rows / self.row_height()).max(1) as usize * self.across()
    }

    /// The rows that show in a list `height` high: the first, and how many. In a list for
    /// a finger that is the rows it takes part of a line past as well.
    pub fn shown(&self, height: i32) -> (usize, usize) {
        let (first, _) = self.top(height);
        (first, (self.count - first).min(self.drawn(height)))
    }

    /// The first row in sight in a list `height` high, and how far the rows have gone up
    /// past the top of its line: for touch lists and tile grids.
    fn top(&self, height: i32) -> (usize, f32) {
        if !self.touch && !self.tiles {
            return (self.first.min(self.last_first(height)), 0.0);
        }
        let offset = self.offset().min(self.reach(height));
        let high = self.row_height().max(1) as f32;
        let line = (offset / high).floor();
        (line as usize * self.across(), offset - line * high)
    }

    /// How many rows a list `height` high draws: those that fit, and in a touch list or
    /// tile grid a line more at each end, for the rows taken past part of a line.
    fn drawn(&self, height: i32) -> usize {
        self.fit(height)
            + if self.touch || self.tiles {
                2 * self.across()
            } else {
                0
            }
    }

    /// The highest row that can be the first in sight: the first of a line.
    fn last_first(&self, height: i32) -> usize {
        let across = self.across();
        let lines = self.count.div_ceil(across);
        lines.saturating_sub(self.fit(height) / across) * across
    }

    /// Where the rows are in the list's box `at`.
    fn rows_rect(&self, at: Rect) -> Rect {
        let head = if self.titled() { HEAD_H } else { 0 };
        let pad = self.pad();
        Rect::new(
            at.left,
            at.top + head + pad,
            at.width,
            (at.height - head - pad).max(0),
        )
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
        let smooth = self.touch || self.tiles;
        let all = if smooth {
            self.reach(at.height) <= 0.0
        } else {
            self.count <= fit
        };
        if all {
            return None;
        }
        let track = rows.height - 4;
        let tall = ((fit as f32 / self.count as f32 * track as f32) as i32).max(HANDLE_LEAST);
        let (first, _) = self.shown(at.height);
        let gone = if smooth {
            self.offset().min(self.reach(at.height)) / self.reach(at.height).max(1.0)
        } else {
            first as f32 / self.last_first(at.height) as f32
        };
        let down = (track - tall) as f32 * gone;
        Some((rows.top + 2 + down as i32, tall.min(track)))
    }

    /// The part of the list, in its box `at`, that `x`, `y` is on.
    pub fn hit(&self, at: Rect, x: i32, y: i32) -> Option<Hit> {
        if x < at.left || x >= at.right() || y < at.top || y >= at.bottom() {
            return None;
        }
        let rows = self.rows_rect(at);
        if y < rows.top {
            if !self.titled() {
                return None;
            }
            let spans = self.spans(at.width);
            let column = spans
                .iter()
                .position(|(left, wide)| *wide > 0 && x - at.left < left + wide);
            return column.map(Hit::Head);
        }
        if y >= rows.bottom() {
            return None;
        }
        if !self.touch && x >= at.right() - BAR_W && self.handle(at).is_some() {
            return Some(Hit::Bar);
        }
        let (first, nudge) = self.top(at.height);
        let across = self.across();
        // of tiles, the one of its line that `x` is on
        let tile_edge = if self.touch { 8 } else { 0 };
        let beside = if self.tiles {
            (((x - at.left - tile_edge) / self.tile_width()).max(0) as usize).min(across - 1)
        } else {
            0
        };
        let down = ((y - rows.top) as f32 + nudge) / self.row_height() as f32;
        let row = first + down as usize * across + beside;
        if row >= self.count || self.is_head(row) {
            return None;
        }
        // the mark at a row's end that shows or hides the rows under it
        if self.fold(row).is_some() && x >= at.right() - BAR_W - FOLD_W {
            return Some(Hit::Fold(row));
        }
        // per-row overflow (⋮) button on touch rows
        if self.touch && self.more && x >= at.right() - MORE_W {
            return Some(Hit::More(row));
        }
        if let Some(hit) = self.action_hit(at, row, x, y) {
            return Some(hit);
        }
        // on what the row says in a column that leads somewhere
        let across = x - at.left;
        let link = self.links.iter().find(|link| {
            let leads = self.columns.get(link.column).is_some_and(|c| c.link);
            leads && link.row == row && (link.left..link.right).contains(&across)
        });
        Some(link.map_or(Hit::Row(row), |link| Hit::Link(row, link.column)))
    }

    /// Inline play (`▶`) or enqueue (`+`) button at `x`, `y` on `row`, when enabled.
    fn action_hit(&self, at: Rect, row: usize, x: i32, y: i32) -> Option<Hit> {
        if !self.has_actions() {
            return None;
        }
        if self.tiles {
            let side = self.tile_picture();
            if side < 2 * TILE_ACTION + TILE_ACTION_GAP + 2 * TILE_ACTION_PAD {
                return None;
            }
            let rows = self.rows_rect(at);
            let (first, nudge) = self.top(at.height);
            let across = self.across();
            let slot = row.checked_sub(first)?;
            let left = rows.left + (slot % across) as i32 * self.tile_width();
            let top = (rows.top as f32 + (slot / across) as f32 * self.row_height() as f32 - nudge)
                .round() as i32;
            let ay = top + TILE_PAD + side - TILE_ACTION_PAD - TILE_ACTION;
            let qx = left + TILE_PAD + side - TILE_ACTION_PAD - TILE_ACTION;
            let px = qx - TILE_ACTION_GAP - TILE_ACTION;
            if !(ay..ay + TILE_ACTION).contains(&y) {
                return None;
            }
            if (px..px + TILE_ACTION).contains(&x) {
                return Some(Hit::Play(row));
            }
            if (qx..qx + TILE_ACTION).contains(&x) {
                return Some(Hit::Enqueue(row));
            }
            return None;
        }
        let room = at.width - BAR_W;
        if room < 2 * ACTION_W + ACTION_INSET + SHARE_LEAST {
            return None;
        }
        let end = at.right() - BAR_W - ACTION_INSET;
        if x >= end - ACTION_W && x < end {
            Some(Hit::Enqueue(row))
        } else if x >= end - 2 * ACTION_W && x < end - ACTION_W {
            Some(Hit::Play(row))
        } else {
            None
        }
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
            Some(Hit::Row(row) | Hit::Link(row, _)) => self.pick(row, held),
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
        if self.tiles {
            let offset = down as f32 / reach as f32 * self.reach(at.height);
            return self.scroll_by_offset(offset, at.height);
        }
        let last = self.last_first(at.height);
        let first = (down as f64 / f64::from(reach) * last as f64).round() as usize;
        let first = first - first % self.across();
        let changed = first != self.first;
        (self.first, self.nudge) = (first, 0.0);
        changed
    }

    /// The mouse came up.
    pub fn release(&mut self) {
        self.held = None;
    }

    /// Smoothly scrolls a list `height` high by `delta` units (down for more than 0).
    /// True when the scroll offset changed.
    pub fn wheel_pixels(&mut self, delta: f32, height: i32) -> bool {
        self.scroll_by_offset(self.offset() + delta, height)
    }

    /// The wheel turned by `rows` rows over a list `height` high, down for more than 0.
    /// True when other rows show now.
    pub fn wheel(&mut self, rows: i32, height: i32) -> bool {
        if self.tiles {
            return self.wheel_pixels((rows * ROW_H) as f32, height);
        }
        let last = self.last_first(height) as i64;
        let first = (self.first as i64 + i64::from(rows)).clamp(0, last) as usize;
        let changed = first != self.first;
        (self.first, self.nudge) = (first, 0.0);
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
        // a line up or down is as many rows as stand side by side
        let across = self.across() as i64;
        let page = self.fit(height) as i64 - across;
        let last = self.count as i64 - 1;
        // with no row chosen, down goes to the first and up to the last
        let (from_top, from_end) = match self.chosen {
            Some(row) => (row as i64, row as i64),
            None => (-1, last + 1),
        };
        let to = match key {
            "up" if self.chosen.is_none() => last,
            "down" if self.chosen.is_none() => 0,
            "up" => (from_end - across).max(from_end % across),
            // in the last line there is nothing under a tile
            "down" if from_top / across == last / across => from_top,
            "down" => (from_top + across).min(last),
            "pageup" => from_end - page.max(across),
            "pagedown" => from_top + page.max(across),
            "home" => 0,
            "end" => last,
            // among tiles, the one before and the one after
            "left" if self.tiles => from_end - 1,
            "right" if self.tiles => from_top + 1,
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
}
