// SPDX-License-Identifier: GPL-3.0-or-later

//! A window to browse a large collection in, as a Media Library is: a list of places down
//! the side, a field to search with, two lists to narrow by side by side, and under them
//! the list of what was found, with buttons to play it. In the look of a
//! [`crate::panel`], and of any size the listener drags it to.
//!
//! The window holds no rows: each of its four [`List`]s knows how many it has, and the
//! rows that show are asked for when it draws ([`Browser::draw`], [`Browser::shown`]).
//!
//! Everything is in units from the window's top left corner, as in a panel.
//!
//! On a phone the same window is laid out compact ([`Browser::set_compact`]): one list at
//! a time across the screen, a pick going one list on and Back one list back, a bar on top
//! with Back and the field, and the buttons along the bottom. A finger scrolls a list by
//! dragging it, and a tap is what a click is.

mod draw;
mod finger;

use std::sync::Arc;
use std::time::Instant;

use self::finger::{Fling, Touch, Transition};
use crate::field::Field;
use crate::icon::Icon;
use crate::list::{Column, Hit, List, HEAD_H};
use crate::paint::Picture;
use crate::panel::Palette;
use crate::parts::{self, CLOSE_DOT};
use crate::text::UiFonts;
use crate::Rect;

/// The size a browser starts with, and the least it can be dragged to.
const FIRST: (i32, i32) = (940, 620);
const LEAST: (i32, i32) = (560, 340);
/// The strip along the top, which the window is dragged by and the field stands in.
const TOP: i32 = 46;
/// The strip along the bottom of what it shows, with the buttons.
const BOTTOM: i32 = 46;
/// The room around what it shows, and between its parts.
const PAD: i32 = 14;
const GAP: i32 = 10;
/// The list down the side.
const SIDE_W: i32 = 180;
/// The card over the tracks that says what they are of ([`Browser::head`]): how high it
/// is, the room inside it and the side of its picture.
const HEAD: i32 = 72;
const HEAD_PAD: i32 = 8;
/// The side of the picture in that card.
pub const HEAD_PICTURE: i32 = HEAD - 2 * HEAD_PAD;
/// The field.
const FIELD_W: i32 = 240;
const FIELD_H: i32 = 28;
/// The buttons.
const BUTTON_W: i32 = 92;
const BUTTON_H: i32 = 28;
const EXTRA_W: i32 = 116;
const HEAD_PLAY_W: i32 = 80;
const HEAD_QUEUE_W: i32 = 88;
/// The corner the window is sized by.
const GRIP: i32 = 16;
/// How far in from the window's edge a press sizes the window by that edge.
const EDGE: i32 = 4;
/// How far along an edge from a corner a press sizes the window by the corner.
const CORNER: i32 = 14;

/// The sides of the window an edge or a corner moves when the window is sized by it.
pub const BY_LEFT: u8 = 1;
/// See [`BY_LEFT`].
pub const BY_TOP: u8 = 2;
/// See [`BY_LEFT`].
pub const BY_RIGHT: u8 = 4;
/// See [`BY_LEFT`].
pub const BY_BOTTOM: u8 = 8;
/// The close button where it is not a Mac's dot.
const CLOSE: i32 = 28;
/// The part of the height the two lists to narrow by take, and the least they are high.
const PANES_PART: f32 = 0.42;
const PANES_LEAST: i32 = 112;
/// The part tiles take: more, a tile being as high as several rows.
const TILES_PART: f32 = 0.66;
/// The part the album tiles take in the artist master-detail split, leaving room for tracks.
const SPLIT_TILES_PART: f32 = 0.50;
/// The part of the content width the full-height artists column takes in [`Narrow::Split`].
const SPLIT_ARTISTS_PART: f32 = 0.30;
const SPLIT_ARTISTS_MIN: i32 = 160;
const SPLIT_ARTISTS_MAX: i32 = 260;
/// The compact layout: top navigation bar (Source pill or Back + title, Search toggle,
/// Overflow menu, Close), collapsible search bar, horizontal filter chip strip on root
/// views, full-bleed list, and a slim status footer.
const NAV: i32 = 54;
pub(super) const SEARCH: i32 = 48;
pub(super) const BAR_FIELD: i32 = 38;
pub(super) const CHIPS_H: i32 = 44;
pub(super) const CHIP_H: i32 = 32;
const CHIP_GAP: i32 = 8;
const BACK: i32 = 38;
const CLOSE_BTN: i32 = 34;
const NAV_BTN_GAP: i32 = 8;
const COMPACT_HEAD: i32 = 112;
const COMPACT_HEAD_COVER: i32 = 84;
const HEAD_PILL_H: i32 = 30;
const SIDES: i32 = 16;
const MENU_W: i32 = 196;
const MENU_ROW_H: i32 = 46;
const MENU_PAD: i32 = 6;
/// Maximum filter chip slots drawn (constant shape count for damage-diffing).
pub(crate) const MAX_CHIPS: usize = 12;
/// Maximum overflow/source menu rows drawn (constant shape count for damage-diffing).
pub(crate) const MAX_MENU_ITEMS: usize = 6;

/// One pill in the compact filter chip bar or source switcher, linked to a `Pane::Side` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    /// Row index in `Pane::Side`.
    pub row: usize,
    /// Short display label.
    pub label: String,
}

/// One of the window's four lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The places down the side.
    Side,
    /// The first list to narrow by: the artists.
    Artists,
    /// The second: the albums.
    Albums,
    /// What was found: the tracks.
    Tracks,
}

/// How many of the two lists to narrow by show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Narrow {
    /// Neither: the tracks have their room.
    None,
    /// The first, across the window: for what is narrowed one way, as by folder.
    One,
    /// Both, side by side.
    Two,
    /// The second alone, across the window, its rows as tiles: albums by their covers.
    Tiles,
    /// The first full height down the left, and to its right the second as tiles over
    /// the tracks: artists or genres with their albums by cover.
    Split,
    /// The first full height down the left, and to its right the tracks full height:
    /// folders alongside their tracks.
    Beside,
}

/// A part of the window that answers the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// The strip it is dragged by.
    Title,
    /// The close button.
    Close,
    /// The field.
    Field,
    /// A part of one of the lists.
    In(Pane, Hit),
    /// The button that plays.
    Play,
    /// The button that adds to the playlist.
    Enqueue,
    /// The button in the desktop header card ([`Browser::head`]) that plays all of it.
    HeadPlay,
    /// The button in the desktop header card ([`Browser::head`]) that enqueues all of it.
    HeadEnqueue,
    /// The button the place picked brings ([`Browser::extra`]).
    Extra,
    /// The corner it is sized by.
    Grip,
    /// An edge it is sized by, or a corner: its sides, of [`BY_LEFT`], [`BY_TOP`], [`BY_RIGHT`]
    /// and [`BY_BOTTOM`].
    Edge(u8),
    /// In the compact layout, the button that goes one list back.
    Back,
    /// In the compact layout, the button that clears the search field.
    ClearSearch,
    /// In the compact layout, the overflow (⋮) menu button in the navigation bar.
    Overflow,
    /// In the compact layout, an item inside the open overflow menu (0=Play All, 1=Enqueue All, 2=Extra).
    MenuItem(usize),
    /// In the compact layout, the top-bar search toggle button (⌕).
    SearchToggle,
    /// In the compact layout, the top-left source switcher pill on root views.
    Source,
    /// In the compact layout, filter chip `index` in the horizontal chip strip.
    Chip(usize),
}

/// Which compact overflow menu is currently open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    /// Top-bar overflow menu: Play All, Enqueue All, optional Extra.
    Bar,
    /// Per-track overflow menu for `row`, anchored at `y` in window units.
    Track { row: usize, y: i32 },
    /// Top-left source switcher dropdown menu.
    Sources,
}

/// An edge or a corner the mouse holds: its sides, where the mouse took it and the
/// window's size then.
#[derive(Debug, Clone, Copy)]
struct EdgeHeld {
    sides: u8,
    from: (i32, i32),
    was: (i32, i32),
}

/// What a key or the mouse did to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing it shows changed.
    Nothing,
    /// What it shows changed, and nothing else.
    Changed,
    /// The field's text changed.
    Typed,
    /// Another row of a list is chosen.
    Picked(Pane),
    /// A column's title of a list was pressed: [`List::sorted`] of that list says the
    /// order asked for now, or with `None` that the list's own order is back.
    Sorted(Pane),
    /// What is chosen is to play: the button.
    Play,
    /// The track chosen is to play, and the list it is in to go on after it: Return, or
    /// a row of the tracks pressed twice.
    Start,
    /// Every track that shows is to play: a row of another list than the tracks was
    /// pressed twice, or the play button of the card over the tracks ([`Browser::head`]).
    PlayAll,
    /// Every track that shows is to join the playlist: the enqueue button of the card
    /// over the tracks ([`Browser::head`]).
    EnqueueAll,
    /// All tracks of a row or tile in one of the lists over the tracks are to play:
    /// its inline play button ([`Hit::Play`]).
    PlayRow(Pane, usize),
    /// All tracks of a row or tile in one of the lists over the tracks are to join the
    /// playlist: its inline enqueue button ([`Hit::Enqueue`]).
    EnqueueRow(Pane, usize),
    /// What is chosen is to join the playlist.
    Enqueue,
    /// The button the place picked brings was pressed ([`Browser::extra`]).
    Extra,
    /// What a row of a list says in a column that leads somewhere was pressed: the
    /// list, the row and the column's place ([`Hit::Link`]).
    Follow(Pane, usize, usize),
    /// The rows under a row of a list are to show, or to show no more: the mark at the
    /// row's end was pressed, or the arrow key that opens or closes it ([`Hit::Fold`]).
    Folded(Pane, usize),
    /// The window has another size.
    Resized,
    /// The window is to close.
    Close,
    /// In the compact layout, the field was tapped: the keys are wanted, as a phone's
    /// keyboard gives them.
    Write,
}

/// What the tracks are of, said in a card over them: an album with its cover, an artist,
/// a playlist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    /// What it is called.
    pub title: String,
    /// More of it in a line under that: who it is by, how much it holds.
    pub detail: String,
    /// Whether it has a place for a picture, which [`Rows::cover`] gives.
    pub pictured: bool,
}

/// The rows of the lists, each asked for by its place and given as its cells.
pub struct Rows<'a> {
    /// A place down the side.
    pub side: &'a dyn Fn(usize) -> Vec<String>,
    /// An artist.
    pub artists: &'a dyn Fn(usize) -> Vec<String>,
    /// An album.
    pub albums: &'a dyn Fn(usize) -> Vec<String>,
    /// A track.
    pub tracks: &'a dyn Fn(usize) -> Vec<String>,
    /// An album's picture, asked for when the albums have pictures
    /// ([`List::set_pictured`]); `None` for an album with none, or none yet.
    pub covers: &'a dyn Fn(usize) -> Option<Arc<Picture>>,
    /// A track's small picture, asked for when the tracks have pictures
    /// ([`List::set_thumbs`]).
    pub thumbs: &'a dyn Fn(usize) -> Option<Arc<Picture>>,
    /// The picture of what the tracks are of, for the card over them ([`Head`]).
    pub cover: Option<Arc<Picture>>,
}

/// A window to browse in.
pub struct Browser {
    /// The window's title.
    pub title: String,
    /// What the empty field says.
    pub placeholder: String,
    /// A line at the bottom: how much there is, or what is going on.
    pub status: String,
    /// What shows in the place of the tracks while there are none: why, as that a
    /// source is being asked for them. Nothing when empty.
    pub note: String,
    /// The field.
    pub field: Field,
    /// The colors it draws in.
    pub palette: Palette,
    /// Which of the two lists to narrow by show.
    pub panes: Narrow,
    /// The keys held with the next press on a track: the one that adds a row to those
    /// picked or takes it from them, and the one that picks every row from the one picked
    /// before.
    pub held_keys: (bool, bool),
    /// A third button before the two, and what it says: something only the place picked
    /// offers. `None` for no such button.
    pub extra: Option<String>,
    /// What the tracks are of, in a card over them; `None` for no card.
    pub head: Option<Head>,
    side: List,
    artists: List,
    albums: List,
    tracks: List,
    size: (i32, i32),
    /// The list the keys go to.
    focus: Pane,
    /// How far the field's text is moved left, in pixels as last drawn.
    scroll: i32,
    pressed: Option<Spot>,
    hover: Option<Spot>,
    /// While the corner is held: where in it the mouse took it, from the window's far
    /// corner.
    held: (i32, i32),
    /// While an edge is held, it; how far the window's left and top edges have moved
    /// since, and how far of that the host has not moved the window yet
    /// ([`Browser::take_moved`]).
    edge: Option<EdgeHeld>,
    shifted: (i32, i32),
    moved: (i32, i32),
    close_left: bool,
    /// Whether it is laid out for a phone ([`Browser::set_compact`]).
    compact: bool,
    /// In the compact layout, the list that shows.
    front: Pane,
    /// In the compact layout, the finger on a list.
    touch: Option<Touch>,
    /// In the compact layout, a list a finger threw, while it moves.
    fling: Option<Fling>,
    /// In the compact layout, a slide transition when switching lists.
    transition: Option<Transition>,
    /// Whether the compact search bar is actively focused for typing.
    pub(crate) searching: bool,
    /// When the compact search caret started its current blink cycle, and whether it is visible.
    pub(crate) caret_since: Option<Instant>,
    pub(crate) caret_shown: bool,
    /// Which compact overflow menu is currently open, if any.
    pub(crate) menu: Option<Menu>,
    /// Whether the currently marked track is actively playing (animates the 3-bar viz).
    pub(crate) playing_active: bool,
    pub(crate) viz_since: Option<Instant>,
    /// Brief visual confirmation on the desktop header card Play (`true`) or `+ Queue` (`false`) button.
    pub(crate) head_confirm: Option<(bool, Instant)>,
    /// When the user pressed down on the compact Back button (for long-press to root).
    pub(crate) back_held: Option<Instant>,
    /// Filter chips for direct browsing in compact mode (Direction B).
    pub(crate) chips: Vec<Chip>,
    /// Source switcher entries in compact mode (`This Phone` + external sources).
    pub(crate) sources: Vec<Chip>,
    /// Horizontal scroll offset of the compact filter chip strip, in units.
    pub(crate) chip_scroll: f32,
    /// Active horizontal drag on the compact filter chip strip.
    pub(crate) chip_touch: Option<finger::ChipTouch>,
    /// Active horizontal fling inertia on the compact filter chip strip: `(speed, at)`.
    pub(crate) chip_fling: Option<(f32, Instant)>,
    /// Smoothly gliding active chip pill indicator between tabs.
    pub(crate) chip_pill_anim: Option<finger::ChipPillAnim>,
    /// Smoothly auto-scrolling the chip strip to keep a tapped chip in view.
    pub(crate) chip_scroll_anim: Option<(f32, f32, Instant)>,
    /// Whether the collapsible search bar is currently expanded in compact mode.
    pub(crate) search_open: bool,
    /// Animated expand/collapse progress (0.0..=1.0) of the compact search bar.
    pub(crate) search_progress: f32,
    /// Active search bar expand/collapse animation: `(from, to, started)`.
    pub(crate) search_anim: Option<(f32, f32, Instant)>,
    /// Last menu shown (kept while fading out after `menu` becomes `None`).
    pub(crate) menu_shown: Option<Menu>,
    /// Animated pop-in / fade-out progress (0.0..=1.0) of the compact menu.
    pub(crate) menu_progress: f32,
    /// Active menu animation: `(from, to, started)`.
    pub(crate) menu_anim: Option<(f32, f32, Instant)>,
    /// Extra bottom scroll padding (in units) for compact edge-to-edge scrolling behind
    /// the system gesture indicator.
    bottom_inset: i32,
}

impl Browser {
    /// A browser titled `title` whose tracks have the columns `columns`.
    pub fn new(title: &str, columns: Vec<Column>, palette: Palette) -> Browser {
        let count = |title: &str| Column::new(title, 58).right();
        let artists = vec![Column::new("Artist", 0), count("Albums"), count("Tracks")];
        let albums = vec![Column::new("Album", 0), count("Year"), count("Tracks")];
        Browser {
            title: title.to_string(),
            placeholder: String::new(),
            status: String::new(),
            note: String::new(),
            field: Field::default(),
            palette,
            panes: Narrow::Two,
            held_keys: (false, false),
            extra: None,
            head: None,
            side: List::new(vec![Column::new("", 0)], false),
            artists: {
                let mut artists = List::new(artists, true);
                artists.set_actions(true);
                artists
            },
            albums: {
                // an album with no cover shows the colors its name picks
                let mut albums = List::new(albums, true);
                albums.set_tint_by(Some(0));
                albums.set_actions(true);
                albums
            },
            tracks: {
                let mut tracks = List::new(columns, true);
                tracks.set_many(true);
                tracks
            },
            size: FIRST,
            focus: Pane::Tracks,
            scroll: 0,
            pressed: None,
            hover: None,
            held: (0, 0),
            edge: None,
            shifted: (0, 0),
            moved: (0, 0),
            close_left: cfg!(target_os = "macos"),
            compact: false,
            front: Pane::Side,
            touch: None,
            fling: None,
            transition: None,
            searching: false,
            caret_since: None,
            caret_shown: false,
            menu: None,
            playing_active: false,
            viz_since: None,
            head_confirm: None,
            back_held: None,
            chips: Vec::new(),
            sources: Vec::new(),
            chip_scroll: 0.0,
            chip_touch: None,
            chip_fling: None,
            chip_pill_anim: None,
            chip_scroll_anim: None,
            search_open: false,
            search_progress: 0.0,
            search_anim: None,
            menu_shown: None,
            menu_progress: 0.0,
            menu_anim: None,
            bottom_inset: 0,
        }
    }

    /// Lays the window out for a phone, or for a desktop again: see the module's words.
    /// The compact window starts at the places.
    pub fn set_compact(&mut self, compact: bool) {
        self.compact = compact;
        for pane in [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks] {
            self.list_mut(pane).set_touch(compact);
        }
        self.tracks.set_more(compact);
        (self.front, self.touch, self.fling, self.transition) = (Pane::Side, None, None, None);
        self.menu = None;
        self.menu_shown = None;
        self.menu_progress = 0.0;
        self.menu_anim = None;
        self.back_held = None;
        self.chip_touch = None;
        self.chip_fling = None;
        self.chip_pill_anim = None;
        self.chip_scroll_anim = None;
        self.search_open = false;
        self.search_progress = 0.0;
        self.search_anim = None;
        self.set_searching(false);
        if compact {
            let root = self.root_pane();
            (self.front, self.focus) = (root, root);
        }
        let (w, h) = self.size;
        self.set_size(w, h);
    }

    /// Sets extra bottom scroll padding (in units) for compact lists so content scrolls
    /// underneath a system navigation/gesture bar while clearing it at the bottom.
    pub fn set_bottom_inset(&mut self, inset: i32) {
        let inset = inset.max(0);
        self.bottom_inset = inset;
        for pane in [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks] {
            self.list_mut(pane).set_bottom_inset(inset);
        }
    }

    /// Sets the filter chips and source switcher items for direct browsing in compact mode.
    pub fn set_chips(&mut self, chips: Vec<Chip>, sources: Vec<Chip>) {
        self.chips = chips;
        self.sources = sources;
        self.chip_scroll = self.chip_scroll.clamp(0.0, self.chip_reach());
        if self.compact && !self.chips.is_empty() && self.front == Pane::Side {
            let root = self.root_pane();
            (self.front, self.focus) = (root, root);
        }
    }

    /// Whether the compact browser is using direct filter-chip navigation.
    pub fn has_chips(&self) -> bool {
        !self.chips.is_empty()
    }

    /// The top-level pane in compact mode: the first content pane when filter chips are active,
    /// or `Pane::Side` otherwise.
    pub(crate) fn root_pane(&self) -> Pane {
        if self.compact && self.has_chips() {
            self.order().get(1).copied().unwrap_or(Pane::Tracks)
        } else {
            Pane::Side
        }
    }

    /// Whether the compact browser is currently on its top-level root view.
    pub(crate) fn at_root(&self) -> bool {
        self.front == self.root_pane()
    }

    /// Whether the current view has a filter chip strip (ignoring search open state).
    pub(crate) fn has_root_chips(&self) -> bool {
        self.compact && self.has_chips() && self.at_root()
    }

    /// Whether the compact filter chip strip is currently interactive.
    pub(crate) fn chips_visible(&self) -> bool {
        self.has_root_chips() && !self.search_open
    }

    /// Height of the compact top chrome (nav + smoothly interpolated chips/search bar).
    pub(crate) fn compact_top(&self) -> i32 {
        let t = self.search_progress;
        let chrome = if self.has_root_chips() {
            (CHIPS_H as f32 * (1.0 - t) + SEARCH as f32 * t).round() as i32
        } else {
            (SEARCH as f32 * t).round() as i32
        };
        NAV + chrome
    }

    /// Opens a compact dropdown menu with a pop-in transition.
    pub(crate) fn open_menu(&mut self, menu: Menu) {
        self.menu = Some(menu);
        self.menu_shown = Some(menu);
        self.menu_progress = 0.0;
        self.menu_anim = Some((0.0, 1.0, Instant::now()));
    }

    /// Closes the compact dropdown menu with a quick fade-out transition.
    pub(crate) fn close_menu(&mut self) {
        if self.menu.take().is_some() && self.menu_progress > 0.01 {
            self.menu_anim = Some((self.menu_progress, 0.0, Instant::now()));
        }
    }

    /// Expands or collapses the compact search bar, optionally animating the transition.
    pub(crate) fn set_search_open(&mut self, open: bool, animate: bool) {
        self.search_open = open;
        let target = if open { 1.0 } else { 0.0 };
        if animate && self.compact {
            if (self.search_progress - target).abs() > 0.01 {
                self.search_anim = Some((self.search_progress, target, Instant::now()));
            }
        } else {
            self.search_progress = target;
            self.search_anim = None;
        }
    }

    /// Whether the window is laid out for a phone.
    pub fn compact(&self) -> bool {
        self.compact
    }

    /// In the compact layout, the list that shows.
    pub fn front(&self) -> Pane {
        self.front
    }

    /// In the compact layout, shows `pane` if the place has it.
    pub fn show(&mut self, pane: Pane) {
        if self.order().contains(&pane) {
            (self.front, self.focus) = (pane, pane);
            self.transition = None;
        }
    }

    /// Sets whether the compact search field is currently accepting keyboard input.
    /// When true, resets the caret blink timer to visible; when false, hides the caret.
    pub fn set_searching(&mut self, searching: bool) {
        self.searching = searching;
        if searching {
            self.caret_since = Some(Instant::now());
            self.caret_shown = true;
        } else {
            self.caret_since = None;
            self.caret_shown = false;
        }
    }

    /// Whether the compact search field's caret is blinking and needs periodic stepping.
    pub fn blinking(&self) -> bool {
        self.compact && self.searching
    }

    /// Tells the browser whether playback is actively running so the playing indicators
    /// on marked artist, album, and track rows and tiles animate while playing and rest
    /// calmly when paused.
    pub fn set_playing_active(&mut self, active: bool) {
        if self.playing_active == active {
            return;
        }
        self.playing_active = active;
        if active {
            self.viz_since = Some(Instant::now());
        } else {
            self.viz_since = None;
            self.artists.set_viz_phase(0.0);
            self.albums.set_viz_phase(0.0);
            self.tracks.set_viz_phase(0.0);
        }
    }

    /// In the compact layout, jumps straight back to the root view.
    pub fn to_root(&mut self) -> bool {
        let root = self.root_pane();
        if self.front == root {
            return false;
        }
        (self.front, self.focus) = (root, root);
        self.close_menu();
        self.set_searching(false);
        self.start_transition(-1.0);
        true
    }

    /// In the compact layout, goes one list back. False at the root view, where there is
    /// none before.
    pub fn back(&mut self) -> bool {
        let root = self.root_pane();
        if self.front == root {
            return false;
        }
        let order = self.order();
        let min_at = order.iter().position(|pane| *pane == root).unwrap_or(0);
        match order.iter().position(|pane| *pane == self.front) {
            Some(at) if at > min_at => {
                (self.front, self.focus) = (order[at - 1], order[at - 1]);
                self.set_searching(false);
                self.start_transition(-1.0);
                true
            }
            _ => false,
        }
    }

    /// In the compact layout, goes on from `pane` to the list after it, as a pick in it
    /// does.
    fn onward(&mut self, pane: Pane) {
        let order = self.order();
        let at = order.iter().position(|shown| *shown == pane);
        if let Some(next) = at.and_then(|at| order.get(at + 1)) {
            (self.front, self.focus) = (*next, *next);
            self.set_searching(false);
            self.start_transition(1.0);
        }
    }

    /// The list down the side has the icons `icons`, row for row, and its rows `heads`
    /// are headings over the places after them.
    pub fn set_places(&mut self, heads: Vec<usize>, icons: Vec<Option<Icon>>) {
        self.side.set_marks(heads, icons);
    }

    /// The rows `rows` of the list down the side stand under a place before them, as
    /// the playlists of a music source under the source: they start further in.
    pub fn set_nested(&mut self, rows: Vec<usize>) {
        self.side.set_nested(rows);
    }

    /// The rows `rows` of the list down the side have rows under them that show or not,
    /// as each says: a mark at the row's end shows or hides them ([`Outcome::Folded`]).
    pub fn set_folds(&mut self, rows: Vec<(usize, bool)>) {
        self.side.set_folds(rows);
    }

    /// Scrolls `pane` so `row` is in sight, placing it near the top if it was out of view.
    /// Returns true when the scroll position changed.
    pub fn reveal(&mut self, pane: Pane, row: usize) -> bool {
        let height = self.rect(pane).height;
        let (first, showing) = self.list(pane).shown(height);
        if row >= first && row < first + showing.saturating_sub(1).max(1) {
            return false;
        }
        self.list_mut(pane).scroll_to(row.saturating_sub(1), height)
    }

    /// Where the card over the tracks is; nowhere without one.
    pub(crate) fn head_rect(&self) -> Rect {
        let tracks = self.rect(Pane::Tracks);
        if self.head.is_none() {
            return Rect::new(tracks.left, tracks.top, 0, 0);
        }
        if self.compact {
            return Rect::new(0, tracks.top - COMPACT_HEAD, self.size.0, COMPACT_HEAD);
        }
        Rect::new(tracks.left, tracks.top - GAP - HEAD, tracks.width, HEAD)
    }

    /// Puts the close button at the top left, as a Mac's windows have it, or at the top
    /// right.
    pub fn set_close_left(&mut self, left: bool) {
        self.close_left = left;
    }

    /// The window's size in units.
    pub fn size(&self) -> (i32, i32) {
        self.size
    }

    /// Gives the window the size `w` by `h`, or the least it can have.
    pub fn set_size(&mut self, w: i32, h: i32) {
        // a phone's screen is the size it is
        let least = if self.compact { (1, 1) } else { LEAST };
        self.size = (w.max(least.0), h.max(least.1));
        self.lay();
    }

    /// Shows as many of the two lists to narrow by as `panes` says, laid out for it:
    /// setting the field alone leaves tiles as they were.
    pub fn set_panes(&mut self, panes: Narrow) {
        self.panes = panes;
        self.lay();
        // a list the place does not have makes way for the first it has after the places;
        // with compact filter chips, switching places always lands on the new place's root pane
        if self.compact && self.has_chips() {
            let root = self.root_pane();
            (self.front, self.focus) = (root, root);
        } else if self.compact && !self.order().contains(&self.front) {
            let first = self.order().get(1).copied().unwrap_or(Pane::Side);
            (self.front, self.focus) = (first, first);
        }
    }

    /// Tells the second list to narrow by how it shows: as tiles or as rows, and how
    /// wide, which is what tiles are laid out by.
    fn lay(&mut self) {
        let wide = self.rect(Pane::Albums).width;
        self.albums.set_wide(wide);
        self.albums
            .set_tiles(matches!(self.panes, Narrow::Tiles | Narrow::Split));
    }

    /// The window's size in pixels where a unit is `scale` pixels.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        let (w, h) = self.size;
        (
            (w as f32 * scale).round() as i32,
            (h as f32 * scale).round() as i32,
        )
    }

    /// One of the lists.
    pub fn list(&self, pane: Pane) -> &List {
        match pane {
            Pane::Side => &self.side,
            Pane::Artists => &self.artists,
            Pane::Albums => &self.albums,
            Pane::Tracks => &self.tracks,
        }
    }

    /// One of the lists, to say how many rows it has or to choose one.
    pub fn list_mut(&mut self, pane: Pane) -> &mut List {
        match pane {
            Pane::Side => &mut self.side,
            Pane::Artists => &mut self.artists,
            Pane::Albums => &mut self.albums,
            Pane::Tracks => &mut self.tracks,
        }
    }

    /// The rows of a list that show now: the first, and how many.
    pub fn shown(&self, pane: Pane) -> (usize, usize) {
        self.list(pane).shown(self.rect(pane).height)
    }

    /// Chooses `row` of a list, or none, and brings it into view.
    pub fn choose(&mut self, pane: Pane, row: Option<usize>) {
        let height = self.rect(pane).height;
        self.list_mut(pane).choose(row, height);
    }

    /// Picks `row` of a list as a press on it does: alone, the keys go to that list, and
    /// the list stays where it is. Says whether another row is picked now.
    pub fn pick(&mut self, pane: Pane, row: usize) -> Outcome {
        let before = self.list(pane).picked().to_vec();
        self.list_mut(pane).pick_alone(row);
        self.focus = pane;
        if self.list(pane).picked() == before {
            Outcome::Changed
        } else {
            Outcome::Picked(pane)
        }
    }

    /// The list the keys go to.
    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// Where a list is. The two to narrow by have no room while they do not show. In the
    /// compact layout every list has the room of the one that shows.
    pub fn rect(&self, pane: Pane) -> Rect {
        let (w, h) = self.size;
        if self.compact {
            let top = self.compact_top();
            let head = if self.head.is_some() && pane == Pane::Tracks {
                COMPACT_HEAD
            } else {
                0
            };
            let high = (h - top - head).max(0);
            return Rect::new(0, top + head, w, high);
        }
        let left = PAD + SIDE_W + GAP;
        let wide = w - left - PAD;
        let high = h - TOP - BOTTOM;
        if matches!(self.panes, Narrow::Split | Narrow::Beside) {
            let artists_w = ((wide as f32 * SPLIT_ARTISTS_PART) as i32)
                .clamp(SPLIT_ARTISTS_MIN, SPLIT_ARTISTS_MAX)
                .min((wide - GAP) / 2);
            let right_left = left + artists_w + GAP;
            let right_wide = (wide - artists_w - GAP).max(0);
            let head = if self.head.is_some() { HEAD + GAP } else { 0 };
            if self.panes == Narrow::Beside {
                return match pane {
                    Pane::Side => Rect::new(PAD, TOP, SIDE_W, h - TOP - PAD),
                    Pane::Artists => Rect::new(left, TOP, artists_w, high),
                    Pane::Albums => Rect::new(right_left, TOP, 0, 0),
                    Pane::Tracks => Rect::new(right_left, TOP + head, right_wide, high - head),
                };
            }
            let line = self.albums.row_height().max(1);
            let lines = (((high as f32 * SPLIT_TILES_PART) as i32 - HEAD_H) / line).max(1);
            let panes = HEAD_H + lines * line + 4;
            return match pane {
                Pane::Side => Rect::new(PAD, TOP, SIDE_W, h - TOP - PAD),
                Pane::Artists => Rect::new(left, TOP, artists_w, high),
                Pane::Albums => Rect::new(right_left, TOP, right_wide, panes),
                Pane::Tracks => {
                    let top = TOP + panes + GAP + head;
                    Rect::new(right_left, top, right_wide, h - BOTTOM - top)
                }
            };
        }
        let panes = match self.panes {
            Narrow::None => 0,
            // as many whole lines of tiles as that part holds, and no more room than
            // they take
            Narrow::Tiles => {
                let line = self.albums.row_height().max(1);
                let lines = (((high as f32 * TILES_PART) as i32 - HEAD_H) / line).max(1);
                HEAD_H + lines * line + 4
            }
            _ => ((high as f32 * PANES_PART) as i32).max(PANES_LEAST),
        };
        // one list has the width of both
        let half = match self.panes {
            Narrow::One | Narrow::Tiles => wide,
            _ => (wide - GAP) / 2,
        };
        // the card over the tracks takes its room from them
        let head = if self.head.is_some() { HEAD + GAP } else { 0 };
        match pane {
            Pane::Side => Rect::new(PAD, TOP, SIDE_W, h - TOP - PAD),
            Pane::Artists if self.panes == Narrow::Tiles => Rect::new(left, TOP, 0, 0),
            Pane::Albums if self.panes == Narrow::Tiles => Rect::new(left, TOP, half, panes),
            Pane::Artists => Rect::new(left, TOP, half, panes),
            Pane::Albums if self.panes == Narrow::One => Rect::new(left, TOP, 0, 0),
            Pane::Albums => Rect::new(left + half + GAP, TOP, wide - half - GAP, panes),
            Pane::Tracks if self.panes == Narrow::None => {
                Rect::new(left, TOP + head, wide, high - head)
            }
            Pane::Tracks => {
                let top = TOP + panes + GAP + head;
                Rect::new(left, top, wide, h - BOTTOM - top)
            }
        }
    }

    /// The lists that show, the one the mouse reaches first first: in the compact layout
    /// the one in front.
    fn panes(&self) -> &'static [Pane] {
        if !self.compact {
            return self.order();
        }
        match self.front {
            Pane::Side => &[Pane::Side],
            Pane::Artists => &[Pane::Artists],
            Pane::Albums => &[Pane::Albums],
            Pane::Tracks => &[Pane::Tracks],
        }
    }

    /// The lists the place has, in the order a pick goes on through them.
    fn order(&self) -> &'static [Pane] {
        match self.panes {
            Narrow::Two | Narrow::Split => &[Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks],
            Narrow::One | Narrow::Beside => &[Pane::Side, Pane::Artists, Pane::Tracks],
            Narrow::Tiles => &[Pane::Side, Pane::Albums, Pane::Tracks],
            Narrow::None => &[Pane::Side, Pane::Tracks],
        }
    }

    fn close_rect(&self) -> Rect {
        if self.compact {
            return Rect::new(
                self.size.0 - SIDES - CLOSE_BTN,
                (NAV - CLOSE_BTN) / 2,
                CLOSE_BTN,
                CLOSE_BTN,
            );
        }
        if self.close_left {
            Rect::new(18, (TOP - CLOSE_DOT) / 2, CLOSE_DOT, CLOSE_DOT)
        } else {
            Rect::new(self.size.0 - 10 - CLOSE, (TOP - CLOSE) / 2, CLOSE, CLOSE)
        }
    }

    /// The button that goes one list back, in the compact layout when drilled past root.
    fn back_rect(&self) -> Rect {
        if !self.compact || self.at_root() {
            return Rect::default();
        }
        Rect::new(SIDES - 4, (NAV - BACK) / 2, BACK, BACK)
    }

    /// The top-left source switcher pill in compact root views.
    pub(crate) fn source_rect(&self) -> Rect {
        if !self.compact || !self.at_root() || self.sources.is_empty() {
            return Rect::default();
        }
        let label = self.active_source_label();
        let w = (label.chars().count() as i32 * 8 + 42).clamp(96, 176);
        Rect::new(SIDES, (NAV - CLOSE_BTN) / 2, w, CLOSE_BTN)
    }

    /// Display label for the currently active source pill.
    pub(crate) fn active_source_label(&self) -> &str {
        let chosen = self.side.chosen();
        if let Some(src) = self.sources.iter().skip(1).find(|s| Some(s.row) == chosen) {
            return &src.label;
        }
        self.sources
            .first()
            .map_or(self.title.as_str(), |s| s.label.as_str())
    }

    /// The search toggle (⌕) button in the compact navigation bar, left of Overflow.
    pub(crate) fn search_toggle_rect(&self) -> Rect {
        if !self.compact {
            return Rect::default();
        }
        let ov = self.overflow_rect();
        Rect::new(
            ov.left - NAV_BTN_GAP - CLOSE_BTN,
            ov.top,
            CLOSE_BTN,
            CLOSE_BTN,
        )
    }

    /// The horizontal filter chip strip box, when present on a root view.
    pub(crate) fn chips_rect(&self) -> Rect {
        if !self.has_root_chips() {
            return Rect::default();
        }
        Rect::new(0, NAV, self.size.0, CHIPS_H)
    }

    /// Width of filter chip `index` in units.
    pub(crate) fn chip_width(&self, index: usize) -> i32 {
        self.chips
            .get(index)
            .map_or(0, |c| (c.label.chars().count() as i32 * 8 + 28).max(58))
    }

    /// Furthest horizontal scroll offset of the filter chip strip.
    pub(crate) fn chip_reach(&self) -> f32 {
        let total: i32 = (0..self.chips.len().min(MAX_CHIPS))
            .map(|i| self.chip_width(i) + CHIP_GAP)
            .sum::<i32>()
            .saturating_sub(CHIP_GAP)
            + 2 * SIDES;
        (total - self.size.0).max(0) as f32
    }

    /// Unscrolled `(x, width)` of filter chip `index` in content coordinates.
    pub(crate) fn chip_content_span(&self, index: usize) -> (f32, f32) {
        let mut x = SIDES;
        for i in 0..index {
            x += self.chip_width(i) + CHIP_GAP;
        }
        (x as f32, self.chip_width(index) as f32)
    }

    /// Box of filter chip `index` inside the chip strip.
    pub(crate) fn chip_rect(&self, index: usize) -> Rect {
        if !self.has_root_chips() || index >= self.chips.len().min(MAX_CHIPS) {
            return Rect::default();
        }
        let (cx, cw) = self.chip_content_span(index);
        let x = (cx - self.chip_scroll).round() as i32;
        let top = NAV + (CHIPS_H - CHIP_H) / 2;
        Rect::new(x, top, cw as i32, CHIP_H)
    }

    /// The button inside the compact search field that clears what is typed (or closes search).
    fn clear_search_rect(&self) -> Rect {
        if !self.compact || !self.search_open {
            return Rect::default();
        }
        let field = self.field_rect();
        let size = BAR_FIELD;
        Rect::new(field.right() - size, field.top, size, size)
    }

    fn field_rect(&self) -> Rect {
        if self.compact {
            if !self.search_open {
                return Rect::default();
            }
            let wide = (self.size.0 - 2 * SIDES).max(0);
            return Rect::new(SIDES, NAV + (SEARCH - BAR_FIELD) / 2, wide, BAR_FIELD);
        }
        let right = if self.close_left {
            PAD
        } else {
            10 + CLOSE + GAP
        };
        Rect::new(
            self.size.0 - right - FIELD_W,
            (TOP - FIELD_H) / 2,
            FIELD_W,
            FIELD_H,
        )
    }

    /// The overflow (⋮) button in the compact navigation bar, left of Close.
    pub(crate) fn overflow_rect(&self) -> Rect {
        if !self.compact {
            return Rect::default();
        }
        let close = self.close_rect();
        Rect::new(
            close.left - NAV_BTN_GAP - CLOSE_BTN,
            close.top,
            CLOSE_BTN,
            CLOSE_BTN,
        )
    }

    /// How many rows a given compact overflow/source menu has.
    pub(crate) fn menu_count_for(&self, menu: Option<Menu>) -> usize {
        match menu {
            Some(Menu::Track { .. }) => 2,
            Some(Menu::Bar) => {
                if self.extra.is_some() {
                    3
                } else {
                    2
                }
            }
            Some(Menu::Sources) => self.sources.len().min(MAX_MENU_ITEMS),
            None => 0,
        }
    }

    /// How many rows the open compact overflow menu has.
    pub(crate) fn menu_count(&self) -> usize {
        self.menu_count_for(self.menu)
    }

    /// The box of `menu`, anchored under its trigger.
    pub(crate) fn menu_rect_for(&self, menu: Option<Menu>) -> Rect {
        let Some(menu) = menu else {
            return Rect::default();
        };
        let count = self.menu_count_for(Some(menu));
        if !self.compact || count == 0 {
            return Rect::default();
        }
        let rows = count as i32;
        let h = rows * MENU_ROW_H + 2 * MENU_PAD;
        let w = MENU_W.min(self.size.0 - 2 * SIDES);
        let (left, top) = match menu {
            Menu::Bar => (self.size.0 - SIDES - w, NAV),
            Menu::Sources => (SIDES, NAV),
            Menu::Track { y, .. } => {
                let min_top = self.compact_top();
                let max_top = (self.size.1 - self.bottom_inset - 8 - h).max(min_top);
                (self.size.0 - SIDES - w, (y - h / 2).clamp(min_top, max_top))
            }
        };
        Rect::new(left, top, w, h)
    }

    /// The box of row `index` inside `menu`.
    pub(crate) fn menu_item_rect_for(&self, menu: Option<Menu>, index: usize) -> Rect {
        let rect = self.menu_rect_for(menu);
        if rect.width == 0 || index >= self.menu_count_for(menu) {
            return Rect::default();
        }
        Rect::new(
            rect.left,
            rect.top + MENU_PAD + index as i32 * MENU_ROW_H,
            rect.width,
            MENU_ROW_H,
        )
    }

    /// The box of row `index` inside the open compact overflow menu.
    pub(crate) fn menu_item_rect(&self, index: usize) -> Rect {
        self.menu_item_rect_for(self.menu, index)
    }

    fn button_rect(&self, play: bool) -> Rect {
        if self.compact {
            if self.front != Pane::Tracks || self.head.is_none() {
                return Rect::default();
            }
            let head = self.head_rect();
            let text_left = SIDES + COMPACT_HEAD_COVER + 14;
            let pill_y = head.top + 14 + COMPACT_HEAD_COVER - HEAD_PILL_H;
            let (play_w, queue_w) = (82, 88);
            return if play {
                Rect::new(text_left, pill_y, play_w, HEAD_PILL_H)
            } else {
                Rect::new(text_left + play_w + 8, pill_y, queue_w, HEAD_PILL_H)
            };
        }
        let (w, h) = self.size;
        let top = h - BOTTOM + (BOTTOM - BUTTON_H) / 2;
        let right = w - PAD - GRIP - if play { BUTTON_W + GAP } else { 0 };
        Rect::new(right - BUTTON_W, top, BUTTON_W, BUTTON_H)
    }

    /// Play (`play = true`) or `+ Queue` (`play = false`) button inside the desktop
    /// header card ([`Browser::head`]).
    pub(crate) fn head_button_rect(&self, play: bool) -> Rect {
        if self.compact || self.head.is_none() {
            return Rect::default();
        }
        let head = self.head_rect();
        if head.width <= 0 || head.height <= 0 {
            return Rect::default();
        }
        let top = head.top + (head.height - BUTTON_H) / 2;
        let queue_left = head.right() - 12 - HEAD_QUEUE_W;
        let play_left = queue_left - 8 - HEAD_PLAY_W;
        if play {
            Rect::new(play_left, top, HEAD_PLAY_W, BUTTON_H)
        } else {
            Rect::new(queue_left, top, HEAD_QUEUE_W, BUTTON_H)
        }
    }

    /// Where the third button is, wider than the two for a few words; nowhere without
    /// one.
    fn extra_rect(&self) -> Rect {
        if self.compact || self.extra.is_none() {
            return Rect::new(0, 0, 0, 0);
        }
        let play = self.button_rect(true);
        Rect::new(play.left - GAP - EXTRA_W, play.top, EXTRA_W, BUTTON_H)
    }

    /// The sides of the window's edge or corner at `x`, `y`, inside it; none in the
    /// compact layout, whose size is the screen's.
    fn edge_at(&self, x: i32, y: i32) -> Option<u8> {
        if self.compact {
            return None;
        }
        let (w, h) = self.size;
        let near = |at: i32, far: i32, reach: i32| (at < reach, at >= far - reach);
        let (left, right) = near(x, w, EDGE);
        let (top, bottom) = near(y, h, EDGE);
        if !(left || right || top || bottom) {
            return None;
        }
        // on an edge as far along it from a corner as a corner reaches, the corner
        let (by_left, by_right) = near(x, w, CORNER);
        let (by_top, by_bottom) = near(y, h, CORNER);
        let (across, down) = (top || bottom, left || right);
        let side = |on: bool, flag: u8| if on { flag } else { 0 };
        Some(
            side(left || (across && by_left), BY_LEFT)
                | side(right || (across && by_right), BY_RIGHT)
                | side(top || (down && by_top), BY_TOP)
                | side(bottom || (down && by_bottom), BY_BOTTOM),
        )
    }

    /// The edge or corner the window is sized by at `x`, `y`, or while the mouse holds
    /// one, that one: its sides ([`Spot::Edge`]; the grip is the bottom right corner).
    pub fn edge(&self, x: i32, y: i32) -> Option<u8> {
        let spot = self.pressed.or(self.spot(x, y));
        match spot? {
            Spot::Edge(sides) => Some(sides),
            Spot::Grip => Some(BY_RIGHT | BY_BOTTOM),
            _ => None,
        }
    }

    /// How far the window's left and top edges moved while it was sized by them, in
    /// units, since the host last asked: the host moves the window by as much, so that
    /// its other edges stay where they are.
    pub fn take_moved(&mut self) -> (i32, i32) {
        std::mem::take(&mut self.moved)
    }

    fn grip_rect(&self) -> Rect {
        if self.compact {
            return Rect::default();
        }
        let (w, h) = self.size;
        Rect::new(w - GRIP - 2, h - GRIP - 2, GRIP + 2, GRIP + 2)
    }

    /// The part of the window at `x`, `y` that answers the mouse; `None` for the rest.
    pub fn spot(&self, x: i32, y: i32) -> Option<Spot> {
        let (w, h) = self.size;
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        if self.compact && self.menu.is_some() {
            for i in 0..self.menu_count() {
                if inside(self.menu_item_rect(i), x, y) {
                    return Some(Spot::MenuItem(i));
                }
            }
            if inside(self.overflow_rect(), x, y) {
                return Some(Spot::Overflow);
            }
            if inside(self.source_rect(), x, y) {
                return Some(Spot::Source);
            }
            return None;
        }
        let fixed = [
            (self.close_rect(), Spot::Close),
            (self.overflow_rect(), Spot::Overflow),
            (self.search_toggle_rect(), Spot::SearchToggle),
            (self.source_rect(), Spot::Source),
            (self.clear_search_rect(), Spot::ClearSearch),
            (self.field_rect(), Spot::Field),
            (self.grip_rect(), Spot::Grip),
            (self.button_rect(true), Spot::Play),
            (self.button_rect(false), Spot::Enqueue),
            (self.head_button_rect(true), Spot::HeadPlay),
            (self.head_button_rect(false), Spot::HeadEnqueue),
            (self.extra_rect(), Spot::Extra),
            (self.back_rect(), Spot::Back),
        ];
        if let Some((_, spot)) = fixed.iter().find(|(rect, _)| inside(*rect, x, y)) {
            return Some(*spot);
        }
        if self.chips_visible() && inside(self.chips_rect(), x, y) {
            for i in 0..self.chips.len().min(MAX_CHIPS) {
                if inside(self.chip_rect(i), x, y) {
                    return Some(Spot::Chip(i));
                }
            }
            return None;
        }
        if let Some(sides) = self.edge_at(x, y) {
            return Some(Spot::Edge(sides));
        }
        if y < TOP && !self.compact {
            return Some(Spot::Title);
        }
        self.panes().iter().find_map(|pane| {
            let hit = self.list(*pane).hit(self.rect(*pane), x, y)?;
            Some(Spot::In(*pane, hit))
        })
    }

    /// The mouse moved to `x`, `y` with no button down. True when what shows changed.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let spot = self.spot(x, y);
        let changed = spot != self.hover;
        self.hover = spot;
        changed
    }

    /// The mouse left the window.
    pub fn leave(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    /// The mouse went down at `x`, `y`, on a screen of `scale` pixels a unit: in the field
    /// the caret goes there; in a list a row is chosen and the keys go to that list.
    pub fn press(&mut self, fonts: &mut UiFonts, x: i32, y: i32, scale: f32) -> Outcome {
        self.pressed = self.spot(x, y);
        if self.compact && self.pressed == Some(Spot::Back) {
            self.back_held = Some(Instant::now());
        } else {
            self.back_held = None;
        }
        // a finger on a list picks nothing yet: it may go on to scroll the list
        if let (true, Some(Spot::In(pane, _))) = (self.compact, self.pressed) {
            let offset = self.list(pane).offset();
            self.touch = Some(Touch::new(pane, y as f32, offset, Instant::now()));
            return Outcome::Nothing;
        }
        match self.pressed {
            Some(Spot::Field) => {
                let at = self.place_at(fonts, x, scale);
                self.field.place(at, false);
                Outcome::Changed
            }
            Some(Spot::Grip) => {
                self.held = (self.size.0 - x, self.size.1 - y);
                Outcome::Nothing
            }
            Some(Spot::Edge(sides)) => {
                self.edge = Some(EdgeHeld {
                    sides,
                    from: (x, y),
                    was: self.size,
                });
                self.shifted = (0, 0);
                Outcome::Nothing
            }
            Some(Spot::In(pane, hit)) => {
                let rect = self.rect(pane);
                let before = self.list(pane).picked().to_vec();
                // only the tracks can be picked several at a time
                let held = if pane == Pane::Tracks {
                    self.held_keys
                } else {
                    (false, false)
                };
                self.list_mut(pane).press_with(rect, x, y, held);
                if hit.row().is_some() && !matches!(hit, Hit::Play(_) | Hit::Enqueue(_)) {
                    self.focus = pane;
                }
                if self.list(pane).picked() == before {
                    Outcome::Changed
                } else {
                    Outcome::Picked(pane)
                }
            }
            Some(_) => Outcome::Changed,
            None => Outcome::Nothing,
        }
    }

    fn place_at(&self, fonts: &mut UiFonts, x: i32, scale: f32) -> usize {
        parts::place_at(fonts, &self.field, self.field_rect(), self.scroll, x, scale)
    }

    /// The mouse moved to `x`, `y` with the button down: a press in the field selects up
    /// to there, a list's handle goes along, and the corner sizes the window.
    pub fn drag(&mut self, fonts: &mut UiFonts, x: i32, y: i32, scale: f32) -> Outcome {
        if self.touch.is_some() {
            let at = (x as f32, y as f32);
            return self.touch_move(fonts, at, scale, Instant::now());
        }
        match self.pressed {
            Some(Spot::Field) => {
                let before = self.field.caret();
                let at = self.place_at(fonts, x, scale);
                self.field.place(at, true);
                changed(before != self.field.caret())
            }
            Some(Spot::Grip) => {
                let before = self.size;
                self.set_size(x + self.held.0, y + self.held.1);
                if before == self.size {
                    Outcome::Nothing
                } else {
                    Outcome::Resized
                }
            }
            Some(Spot::Edge(_)) => self.size_by_edge(x, y),
            Some(Spot::In(pane, Hit::Bar)) => {
                let rect = self.rect(pane);
                changed(self.list_mut(pane).drag(rect, y))
            }
            _ => Outcome::Nothing,
        }
    }

    /// The mouse came up at `x`, `y`: a button pressed is done when the mouse is still on
    /// it, and so is what a row says in a column that leads somewhere. `again` says the
    /// press was the second of two in a row, as a double click is: on a track it plays,
    /// and on a row of another list all the tracks of that row play.
    pub fn release(&mut self, x: i32, y: i32, again: bool) -> Outcome {
        if self.compact {
            return self.lift(x, y);
        }
        let pressed = self.pressed.take();
        self.back_held = None;
        if let Some(ct) = self.chip_touch.take() {
            if ct.dragged {
                return Outcome::Changed;
            }
        }
        for pane in [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks] {
            self.list_mut(pane).release();
        }
        let on = self.spot(x, y);
        self.hover = on;
        // a row is pressed twice wherever on it, on a name that leads somewhere or beside it
        let same_row = match (pressed, on) {
            (Some(Spot::In(pane, hit)), Some(Spot::In(at, up))) => {
                pane == at && hit.row().is_some() && hit.row() == up.row()
            }
            _ => false,
        };
        match pressed {
            Some(Spot::Grip | Spot::Edge(_) | Spot::In(_, Hit::Bar)) => Outcome::Changed,
            Some(Spot::In(Pane::Tracks, _)) if again && same_row => Outcome::Start,
            Some(Spot::In(..)) if again && same_row => Outcome::PlayAll,
            Some(spot) if on != Some(spot) => Outcome::Changed,
            Some(Spot::Close) => Outcome::Close,
            Some(Spot::Play) => Outcome::Play,
            Some(Spot::Enqueue) => Outcome::Enqueue,
            Some(Spot::HeadPlay) => {
                self.head_confirm = Some((true, Instant::now()));
                Outcome::PlayAll
            }
            Some(Spot::HeadEnqueue) => {
                self.head_confirm = Some((false, Instant::now()));
                Outcome::EnqueueAll
            }
            Some(Spot::Extra) => Outcome::Extra,
            Some(Spot::In(pane, Hit::Play(row))) => {
                self.list_mut(pane)
                    .confirm_action(row, true, Instant::now());
                Outcome::PlayRow(pane, row)
            }
            Some(Spot::In(pane, Hit::Enqueue(row))) => {
                self.list_mut(pane)
                    .confirm_action(row, false, Instant::now());
                Outcome::EnqueueRow(pane, row)
            }
            // not with a key held that picks more rows: that press was a pick
            Some(Spot::In(pane, Hit::Link(row, column))) if self.held_keys == (false, false) => {
                // what shows there next is not what the mouse was on
                self.hover = None;
                Outcome::Follow(pane, row, column)
            }
            Some(Spot::In(pane, Hit::Fold(row))) => Outcome::Folded(pane, row),
            Some(Spot::In(pane, Hit::Head(column))) => {
                // the same column again turns the order round, and once more gives the
                // list the order it has when no column is asked for
                let list = self.list_mut(pane);
                list.sorted = match list.sorted {
                    Some((at, false)) if at == column => Some((column, true)),
                    Some((at, true)) if at == column => None,
                    _ => Some((column, false)),
                };
                Outcome::Sorted(pane)
            }
            Some(_) => Outcome::Changed,
            None => Outcome::Nothing,
        }
    }

    /// The mouse holding an edge moved to `x`, `y`, in the window as it is now: the
    /// window is sized by it, and an edge at the left or the top moves the window as far
    /// the other way ([`Browser::take_moved`]).
    fn size_by_edge(&mut self, x: i32, y: i32) -> Outcome {
        let Some(EdgeHeld { sides, from, was }) = self.edge else {
            return Outcome::Nothing;
        };
        // where the mouse is in the window as it was when the edge was taken
        let (x, y) = (x + self.shifted.0, y + self.shifted.1);
        let along = |plus: u8, minus: u8, d: i32| {
            if sides & plus != 0 {
                d
            } else if sides & minus != 0 {
                -d
            } else {
                0
            }
        };
        let before = self.size;
        let (dx, dy) = (x - from.0, y - from.1);
        self.set_size(
            was.0 + along(BY_RIGHT, BY_LEFT, dx),
            was.1 + along(BY_BOTTOM, BY_TOP, dy),
        );
        // the left and top edges move by what the size grew or shrank by
        let gone = |flag: u8, now: i32, was: i32| if sides & flag != 0 { was - now } else { 0 };
        let shifted = (
            gone(BY_LEFT, self.size.0, was.0),
            gone(BY_TOP, self.size.1, was.1),
        );
        self.moved.0 += shifted.0 - self.shifted.0;
        self.moved.1 += shifted.1 - self.shifted.1;
        self.shifted = shifted;
        if before == self.size {
            Outcome::Nothing
        } else {
            Outcome::Resized
        }
    }

    /// A finger came up at `x`, `y` in the compact layout. A tap on a row picks it and goes
    /// on to the list after, and on a track plays from it; a tap on a button or the field
    /// does what a click does, Back goes one list back. A finger that scrolled did that
    /// and nothing more.
    fn lift_menu(&mut self, menu: Menu, pressed: Option<Spot>, spot: Option<Spot>) -> Outcome {
        match (menu, pressed) {
            (Menu::Bar, Some(Spot::MenuItem(0))) if spot == Some(Spot::MenuItem(0)) => {
                Outcome::Play
            }
            (Menu::Bar, Some(Spot::MenuItem(1))) if spot == Some(Spot::MenuItem(1)) => {
                Outcome::Enqueue
            }
            (Menu::Bar, Some(Spot::MenuItem(2))) if spot == Some(Spot::MenuItem(2)) => {
                Outcome::Extra
            }
            (Menu::Track { row, .. }, Some(Spot::MenuItem(0)))
                if spot == Some(Spot::MenuItem(0)) =>
            {
                self.tracks.pick_alone(row);
                Outcome::Play
            }
            (Menu::Track { row, .. }, Some(Spot::MenuItem(1)))
                if spot == Some(Spot::MenuItem(1)) =>
            {
                self.tracks.pick_alone(row);
                Outcome::Enqueue
            }
            (Menu::Sources, Some(Spot::MenuItem(i))) if spot == Some(Spot::MenuItem(i)) => {
                if let Some(chip) = self.sources.get(i).cloned() {
                    self.side.pick_alone(chip.row);
                    self.front = self.root_pane();
                    self.focus = self.front;
                    return Outcome::Picked(Pane::Side);
                }
                Outcome::Changed
            }
            _ => Outcome::Changed,
        }
    }

    fn lift_chip(&mut self, i: usize) -> Outcome {
        let Some(chip) = self.chips.get(i).cloned() else {
            return Outcome::Changed;
        };
        let old_idx = self
            .chips
            .iter()
            .position(|c| Some(c.row) == self.side.chosen());
        self.set_searching(false);
        self.side.pick_alone(chip.row);
        self.front = self.root_pane();
        self.focus = self.front;
        if old_idx != Some(i) {
            let dir = if old_idx.is_some_and(|old| i < old) {
                -1.0
            } else {
                1.0
            };
            self.start_transition(dir);
            if let Some(old) = old_idx {
                self.start_chip_pill_anim(old, i);
            }
            self.scroll_chip_into_view(i);
        }
        Outcome::Picked(Pane::Side)
    }

    fn lift(&mut self, x: i32, y: i32) -> Outcome {
        let pressed = self.pressed.take();
        self.back_held = None;
        if let Some(ct) = self.chip_touch.take() {
            if ct.dragged {
                return Outcome::Changed;
            }
        }
        if let Some(touch) = self.touch.take() {
            if touch.scrolled {
                return Outcome::Changed;
            }
            let pane = touch.pane;
            let hit = self.list(pane).hit(self.rect(pane), x, y);
            return match hit {
                Some(Hit::Row(row) | Hit::Link(row, _)) => {
                    self.set_searching(false);
                    self.focus = pane;
                    self.list_mut(pane).pick_alone(row);
                    if pane == Pane::Tracks {
                        Outcome::Start
                    } else {
                        self.onward(pane);
                        Outcome::Picked(pane)
                    }
                }
                Some(Hit::More(row)) if pane == Pane::Tracks => {
                    self.set_searching(false);
                    self.open_menu(Menu::Track { row, y });
                    Outcome::Changed
                }
                Some(Hit::Fold(row)) => Outcome::Folded(pane, row),
                Some(Hit::Head(column)) => {
                    let list = self.list_mut(pane);
                    list.sorted = match list.sorted {
                        Some((at, false)) if at == column => Some((column, true)),
                        Some((at, true)) if at == column => None,
                        _ => Some((column, false)),
                    };
                    Outcome::Sorted(pane)
                }
                _ => Outcome::Changed,
            };
        }
        if let Some(menu) = self.menu {
            let spot = self.spot(x, y);
            self.close_menu();
            return self.lift_menu(menu, pressed, spot);
        }
        match pressed {
            Some(spot) if self.spot(x, y) != Some(spot) => Outcome::Changed,
            Some(Spot::Close) => Outcome::Close,
            Some(Spot::Overflow) => {
                self.set_searching(false);
                self.open_menu(Menu::Bar);
                Outcome::Changed
            }
            Some(Spot::Source) => {
                self.set_searching(false);
                self.open_menu(Menu::Sources);
                Outcome::Changed
            }
            Some(Spot::SearchToggle) => {
                if self.search_open {
                    self.set_search_open(false, true);
                    self.set_searching(false);
                    if !self.field.text().is_empty() {
                        self.field = Field::default();
                        return Outcome::Typed;
                    }
                    Outcome::Changed
                } else {
                    self.set_search_open(true, true);
                    self.set_searching(true);
                    Outcome::Write
                }
            }
            Some(Spot::Chip(i)) => self.lift_chip(i),
            Some(Spot::Back) => {
                self.back();
                Outcome::Changed
            }
            Some(Spot::ClearSearch) => {
                let had_text = !self.field.text().is_empty();
                self.field = Field::default();
                self.set_searching(false);
                if had_text {
                    Outcome::Typed
                } else {
                    self.set_search_open(false, true);
                    Outcome::Changed
                }
            }
            Some(Spot::Field) => {
                self.set_searching(true);
                Outcome::Write
            }
            Some(Spot::Play) => {
                self.set_searching(false);
                Outcome::Play
            }
            Some(Spot::Enqueue) => {
                self.set_searching(false);
                Outcome::Enqueue
            }
            Some(Spot::Extra) => {
                self.set_searching(false);
                Outcome::Extra
            }
            Some(_) => Outcome::Changed,
            None => Outcome::Nothing,
        }
    }

    /// Lets go of what the mouse holds with nothing done, as when the press was only to
    /// pick a row: no button is done, and no name followed.
    pub fn let_go(&mut self) {
        self.pressed = None;
        self.touch = None;
        self.back_held = None;
        self.chip_touch = None;
        for pane in [Pane::Side, Pane::Artists, Pane::Albums, Pane::Tracks] {
            self.list_mut(pane).release();
        }
    }

    /// Smoothly scrolls a tile list under `x`, `y` by `delta` units (down for more than 0).
    /// Returns `None` when the list under `x`, `y` is not a tile list.
    pub fn wheel_tiles(&mut self, x: i32, y: i32, delta: f32) -> Option<bool> {
        let panes = self.panes().iter();
        let pane = panes.copied().find(|pane| inside(self.rect(*pane), x, y))?;
        if !self.list(pane).tiles() {
            return None;
        }
        let height = self.rect(pane).height;
        Some(self.list_mut(pane).wheel_pixels(delta, height))
    }

    /// The wheel turned by `rows` rows at `x`, `y`, down for more than 0: the list under
    /// it shows other rows. True when it does.
    pub fn wheel(&mut self, x: i32, y: i32, rows: i32) -> bool {
        let panes = self.panes().iter();
        let under = panes.copied().find(|pane| inside(self.rect(*pane), x, y));
        under.is_some_and(|pane| {
            let height = self.rect(pane).height;
            self.list_mut(pane).wheel(rows, height)
        })
    }

    /// The key that selects everything (`ctrl+a`) picks every track while the field is
    /// empty, and the field's text otherwise.
    ///
    /// Answers a key by its name. The arrows up and down, the page keys, Home and End
    /// choose in the list the keys go to, and Tab hands the keys to the next list; Return
    /// plays the track chosen with its list and with Shift adds what is chosen to the
    /// playlist; Shift with a key that
    /// chooses a track picks every track from the one picked before to it; Escape empties the
    /// field, and closes the window when the field is empty. With nothing typed, the
    /// arrows right and left show and hide the rows under the row chosen, where it has
    /// any ([`Outcome::Folded`]). The rest is the field's ([`Field::key`]).
    pub fn key(&mut self, key: &str) -> Outcome {
        // a phone's Back closes an open overflow menu, goes one list back, or closes the window
        if key == "back" {
            if self.menu.is_some() {
                self.close_menu();
                return Outcome::Changed;
            }
            return if self.back() {
                Outcome::Changed
            } else {
                Outcome::Close
            };
        }
        match key {
            "return" => return Outcome::Start,
            "shift+return" => return Outcome::Enqueue,
            "escape" if self.field.text().is_empty() => return Outcome::Close,
            "escape" => {
                self.field = Field::default();
                return Outcome::Typed;
            }
            // every track, while nothing is typed that the key could mean
            "ctrl+a" if self.field.text().is_empty() => {
                let before = self.tracks.picked().to_vec();
                self.tracks.pick_all();
                self.focus = Pane::Tracks;
                return if self.tracks.picked() == before {
                    Outcome::Changed
                } else {
                    Outcome::Picked(Pane::Tracks)
                };
            }
            "tab" | "shift+tab" => {
                let panes = self.panes();
                let at = panes
                    .iter()
                    .position(|pane| *pane == self.focus)
                    .unwrap_or(0);
                let step = if key == "tab" { 1 } else { panes.len() - 1 };
                self.focus = panes[(at + step) % panes.len()];
                return Outcome::Changed;
            }
            _ => {}
        }
        let pane = self.focus;
        // the arrows right and left show and hide the rows under the row chosen, while
        // nothing is typed that they could move in
        let chosen = self
            .list(pane)
            .chosen()
            .filter(|_| self.field.text().is_empty());
        let fold = chosen.and_then(|row| Some((row, self.list(pane).fold(row)?)));
        match (key, fold) {
            ("right", Some((row, false))) | ("left", Some((row, true))) => {
                return Outcome::Folded(pane, row);
            }
            _ => {}
        }
        let (height, before) = (self.rect(pane).height, self.list(pane).picked().to_vec());
        if self.list_mut(pane).key(key, height) {
            return if self.list(pane).picked() == before {
                Outcome::Nothing
            } else {
                Outcome::Picked(pane)
            };
        }
        let was = self.field.text().to_string();
        if !self.field.key(key) {
            return Outcome::Nothing;
        }
        if was == self.field.text() {
            Outcome::Changed
        } else {
            self.searched()
        }
    }

    /// The listener typed `text`: it goes into the field.
    pub fn typed(&mut self, text: &str) -> Outcome {
        let was = self.field.text().to_string();
        self.field.insert(text);
        if was == self.field.text() {
            Outcome::Nothing
        } else {
            self.searched()
        }
    }

    /// What is typed changed. In the compact layout a search typed at the places shows
    /// the tracks it finds, as the places alone would show nothing of it.
    fn searched(&mut self) -> Outcome {
        if self.compact {
            let active = !self.field.text().is_empty();
            if active {
                self.set_search_open(true, false);
            }
            self.set_searching(active);
            if self.front == Pane::Side && active {
                self.show(Pane::Tracks);
                self.start_transition(1.0);
            }
        }
        Outcome::Typed
    }

    fn over(&self, spot: Spot) -> bool {
        match self.pressed {
            Some(pressed) => pressed == spot && self.hover == Some(spot),
            None => self.hover == Some(spot),
        }
    }
}

fn changed(changed: bool) -> Outcome {
    if changed {
        Outcome::Changed
    } else {
        Outcome::Nothing
    }
}

fn inside(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right() && y >= rect.top && y < rect.bottom()
}
