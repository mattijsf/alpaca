// SPDX-License-Identifier: GPL-3.0-or-later

//! What every host does with the window: what a press or a key in it comes to
//! ([`Window::act`]), what waits for the sources to play ([`Window::ready`]), the line at
//! its bottom ([`Window::says`]), and its drawing into its pixels where it changed
//! ([`Window::paint`]). A host hands over what only it has: the index, the sources, the
//! pictures, the fonts, and plays what it is asked to.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use alpaca_library::{Index, Track};
use alpaca_shelves::{Asks, Place, SideRow};
use alpaca_sources::MusicSource;
use alpaca_ui::browser::{Outcome, Pane, Rows};
use alpaca_ui::paint::{damage, draw, Picture};
use alpaca_ui::text::UiFonts;
use alpaca_ui::{Canvas, Rect};

use crate::{Pages, Window, MOST, REFRESH};

/// What the window asks of its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Nothing.
    Nothing,
    /// To close it.
    Close,
    /// To let the listener pick folders for the library: the button that offers it.
    Folders,
    /// To play these tracks in place of the playlist, from the one at the place given or,
    /// with none, as the host plays a list put there.
    Play(Vec<Track>, Option<usize>),
    /// To add these tracks after what the playlist has.
    Enqueue(Vec<Track>),
    /// To give the keys, as a phone's keyboard does: its field was tapped.
    Write,
}

/// The music sources there are, and those of them, by their ids, that nobody is signed in
/// to.
pub type Sources<'a> = (&'a [Arc<dyn MusicSource>], &'a [String]);

/// The pictures a drawing shows besides the rows' text: the cover of each album in sight
/// by what it is kept by ([`crate::key`]), the small picture of each track in sight row
/// for row, the cover of what the tracks are of for the card over them, and with albums as
/// tiles each tile's cover as large as it shows, row for row.
pub struct Pictures<'a> {
    /// An album's cover, by what it is kept by.
    pub covers: &'a dyn Fn(i64) -> Option<Arc<Picture>>,
    /// The tracks' small pictures, row for row from the first in sight.
    pub thumbs: Vec<Option<Arc<Picture>>>,
    /// The cover in the card over the tracks.
    pub cover: Option<Arc<Picture>>,
    /// The tiles' covers, row for row from the first in sight; empty for albums in rows.
    pub tiles: Vec<Option<Arc<Picture>>>,
}

impl Pictures<'_> {
    /// No pictures at all.
    pub fn none() -> Pictures<'static> {
        Pictures {
            covers: &|_| None,
            thumbs: Vec::new(),
            cover: None,
            tiles: Vec::new(),
        }
    }
}

/// What a drawing changed of the window's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Painted {
    /// The part drawn again; `None` when nothing changed.
    pub changed: Option<Rect>,
    /// Whether the pixels are new, of another size or drawn for the first time.
    pub whole: bool,
}

/// A page's row at `row` of its list; empty cells for a row the page does not hold.
fn cells(page: &(usize, Vec<Vec<String>>), row: usize) -> Vec<String> {
    let at = row.checked_sub(page.0).and_then(|at| page.1.get(at));
    at.cloned().unwrap_or_default()
}

impl Window {
    /// Does what a press or a key in the window came to, `outcome` of its browser, with
    /// the index when there is one and the questions to the sources; says what the host
    /// is to do. A row of the lists over the tracks pressed twice plays every track that
    /// shows once no source is asked for them any more ([`Window::ready`]).
    pub fn act(
        &mut self,
        outcome: Outcome,
        index: Option<&Index>,
        (asks, sources): (&mut Asks, &[Arc<dyn MusicSource>]),
    ) -> Asked {
        let (mut tracks, mut from) = (Vec::new(), None);
        // what waits for a source to play is let go by anything else that is asked for;
        // rows shown or hidden down the side change nothing of what is to play
        let idle = matches!(
            outcome,
            Outcome::Nothing | Outcome::Changed | Outcome::Resized | Outcome::Folded(..)
        );
        self.start = outcome == Outcome::PlayAll || (self.start && idle);
        self.add = outcome == Outcome::EnqueueAll || (self.add && idle);
        if let Some(index) = index {
            match outcome {
                Outcome::Picked(pane) => self.picked(index, pane),
                Outcome::Typed => self.searched(index),
                // the tracks come in another order, or one of the lists over them
                Outcome::Sorted(Pane::Tracks) => self.sorted(index),
                Outcome::Sorted(pane) => self.arranged(index, pane),
                // a track's artist, album or source: the window goes there
                Outcome::Follow(Pane::Tracks, row, column) => self.led(index, row, column),
                // a source's playlists show under it, or no more
                Outcome::Folded(Pane::Side, row) => self.fold(index, row),
                Outcome::PlayRow(pane, row) | Outcome::EnqueueRow(pane, row) => {
                    let play = matches!(outcome, Outcome::PlayRow(..));
                    tracks = self.row_tracks(index, pane, row, play);
                    if play {
                        if let Some(first) = tracks.first() {
                            self.reveal_track(index, Path::new(&first.location));
                        }
                    }
                }
                Outcome::Play | Outcome::Enqueue => {
                    tracks = self.chosen(index);
                    if self.browser.compact() {
                        self.browser.choose(Pane::Tracks, None);
                    }
                }
                // one track: the list it is in, from it on; else as the button
                Outcome::Start => {
                    match self.list_from(index) {
                        Some((list, at)) => (tracks, from) = (list, Some(at)),
                        None => tracks = self.chosen(index),
                    }
                    // On touch screens, tapping a track starts it without leaving a selection bar.
                    if self.browser.compact() {
                        self.browser.choose(Pane::Tracks, None);
                    }
                }
                _ => {}
            }
        }
        // the button before Play, where it asks the sources again
        let again = outcome == Outcome::Extra && self.browser.extra.as_deref() == Some(REFRESH);
        if again {
            self.ask_again(asks, sources);
        }
        match outcome {
            Outcome::Close => Asked::Close,
            Outcome::Write => Asked::Write,
            Outcome::Extra if !again => Asked::Folders,
            Outcome::Play | Outcome::Start | Outcome::PlayRow(..) if !tracks.is_empty() => {
                Asked::Play(tracks, from)
            }
            Outcome::Enqueue | Outcome::EnqueueRow(..) if !tracks.is_empty() => {
                Asked::Enqueue(tracks)
            }
            _ => Asked::Nothing,
        }
    }

    /// Brings what the window shows up to date with the index as it is ordered now and
    /// with what the sources answered, and gives what waited for them to play: every
    /// track that shows, in place of the playlist, or after what it has when the menu
    /// asked for that.
    pub fn ready(&mut self, index: &Index, asks: &mut Asks, (sources, out): Sources) -> Asked {
        self.refresh(index);
        self.follow(index, asks, (sources, out));
        if !(self.start || self.add) || self.asking {
            return Asked::Nothing;
        }
        let play = self.start;
        (self.start, self.add) = (false, false);
        let tracks = self.tracks(index, 0, MOST);
        match (tracks.is_empty(), play) {
            (true, _) => Asked::Nothing,
            (false, true) => Asked::Play(tracks, None),
            (false, false) => Asked::Enqueue(tracks),
        }
    }

    /// What the line at the window's bottom says of what it shows: how many tracks, or
    /// how many playlists, what of them the sources found, and whether a source is being
    /// asked. The host adds what only it knows, as what a scan does.
    pub fn says(&self) -> String {
        let list = self.browser.list(Pane::Tracks);
        let asking = if self.asking {
            "  ·  asking the sources…"
        } else {
            ""
        };
        if self.place() == Place::Playlists && self.list.is_none() {
            let lists = match self.lists.len() {
                1 => "1 playlist".to_string(),
                lists => format!("{lists} playlists"),
            };
            return format!("{lists}{asking}");
        }
        let tracks = match (list.picked_count(), list.count()) {
            (0, 1) => "1 track".to_string(),
            (0, count) => format!("{count} tracks"),
            (1, count) if self.browser.compact() => format!("1 picked of {count} tracks"),
            (1, 1) => "1 track".to_string(),
            (1, count) => format!("{count} tracks"),
            (picked, count) => format!("{picked} picked of {count} tracks"),
        };
        // what a search found at the sources, under what the library holds of it
        let found = match (self.found.picked(), self.beyond.len()) {
            // an album or an artist a source found: all of them are that source's
            (Some((at, _)), _) => {
                let of = self.sources.get(*at);
                of.map(|shelf| format!(" at {}", shelf.name))
                    .unwrap_or_default()
            }
            (None, more) if more > 0 && !self.in_list() => {
                let typed = !self.browser.field.text().trim().is_empty();
                if !typed || self.artist.is_some() {
                    // what the sources have of the artist picked, after the library's
                    let mut rows = self.beyond.iter().map(|track| track.source);
                    let one = rows.next().filter(|first| rows.all(|row| row == *first));
                    let of = one.and_then(|row| self.sources.iter().find(|s| s.row == row));
                    let at = of.map_or("the sources", |shelf| shelf.name.as_str());
                    if more == list.count() {
                        format!(" at {at}")
                    } else {
                        format!(", {more} of them at {at}")
                    }
                } else {
                    format!(", {more} of them found at the sources")
                }
            }
            _ => String::new(),
        };
        format!("{tracks}{found}{asking}")
    }

    /// The rows that show and what they are kept by, with the index when there is one:
    /// `changes` counts what changed of the tracks since the index was put in order,
    /// `playing` is where the track that plays is played from, and `roots` are the folders
    /// the listener picked.
    pub fn shows(
        &mut self,
        index: Option<&Index>,
        (changes, playing, roots): (u64, Option<&Path>, &[PathBuf]),
    ) -> (Option<u64>, Pages) {
        match index {
            Some(index) => {
                let (stamp, pages) = self.rows(index, (changes, playing, roots));
                (Some(stamp), pages)
            }
            None => (None, Pages::default()),
        }
    }

    /// Draws the window with the rows of `pages` (kept by `stamp`) and the pictures
    /// `pictures`, in `fonts` at `scale` pixels a unit, again where it changed. `active`
    /// says whether the keys go to it. The rows of the tracks in `pages.playing` stand
    /// out.
    pub fn paint(
        &mut self,
        fonts: &mut UiFonts,
        (active, scale): (bool, f32),
        (stamp, pages): (Option<u64>, Pages),
        pictures: &Pictures,
    ) -> Painted {
        self.browser
            .list_mut(Pane::Artists)
            .mark(&pages.playing_artists);
        self.browser
            .list_mut(Pane::Albums)
            .mark(&pages.playing_albums);
        self.browser.list_mut(Pane::Tracks).mark(&pages.playing);
        // the row of all albums, when there is one album, shows that album's cover
        let albums = self.browser.list(Pane::Albums);
        let all = pages.albums.0 == 0 && pages.ids.first() == Some(&None);
        let lone = all && albums.count() == 2;
        self.browser
            .list_mut(Pane::Albums)
            .set_stand_in(lone.then_some((0, 1)));
        let (w, h) = self.browser.pixels(scale);
        let side = &self.side;
        let rows = Rows {
            side: &|row| {
                vec![match side.get(row) {
                    Some(SideRow::Head(name)) => (*name).to_string(),
                    Some(SideRow::At(_, name)) => name.clone(),
                    None => String::new(),
                }]
            },
            artists: &|row| cells(&pages.artists, row),
            albums: &|row| cells(&pages.albums, row),
            tracks: &|row| cells(&pages.tracks, row),
            covers: &|row| {
                let at = row.checked_sub(pages.albums.0)?;
                match pictures.tiles.get(at) {
                    Some(tile) => tile.clone(),
                    None => (pictures.covers)((*pages.ids.get(at)?)?),
                }
            },
            thumbs: &|row| {
                let at = row.checked_sub(pages.tracks.0)?;
                pictures.thumbs.get(at).cloned().flatten()
            },
            cover: pictures.cover.clone(),
        };
        let shapes = self.browser.draw(fonts, active, scale, &rows);
        let whole = self.canvas.w != w || self.canvas.h != h || self.generation == 0;
        if whole {
            self.canvas = Canvas::new(w, h);
        }
        let part = if whole {
            None
        } else {
            damage(&self.shapes, &shapes)
        };
        let all = Rect::new(0, 0, w, h);
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => None,
            Some(part) => Some(part.cut_to(&all)),
            None => Some(all),
        };
        if let Some(changed) = changed {
            draw(&mut self.canvas, fonts, &shapes, Some(changed));
            self.shapes = shapes;
            self.generation += 1;
            self.changed = changed;
        }
        self.shown = stamp.map(|stamp| (stamp, pages));
        Painted { changed, whole }
    }
}
