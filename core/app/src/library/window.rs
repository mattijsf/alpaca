// SPDX-License-Identifier: GPL-3.0-or-later

//! The window the library is browsed in ([`alpaca_ui::browser`]): what its lists hold and
//! what a pick in one of them leads to. The app's part of it is in `shown.rs`.
//!
//! The lists hold nothing: the window keeps which artist and which album are picked, and
//! every drawing asks the index for the rows that show.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_library::{Group, Index, Scope, Sort, Track, View, FILES};
use alpaca_ui::browser::{Browser, Narrow, Pane};
use alpaca_ui::list::Column;
use alpaca_ui::paint::Shape;
use alpaca_ui::{Canvas, Rect};

use super::beyond::Found;

/// The id of the library's window among the windows a shell shows.
pub const LIBRARY_WINDOW: u32 = 0x8000_0005;

/// The most tracks a search may find for the artists and the albums to be narrowed to
/// them: a search that finds more leaves those lists whole.
const NARROWED_BY: usize = 2000;
/// The most tracks that play or join the playlist in one go.
pub(super) const MOST: usize = 5000;
/// A place down the side: a way to look at the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// All the music, with artists and albums to narrow it by.
    Audio,
    /// The music by the folders it lies in.
    Folders,
    /// The music by genre.
    Genres,
    /// The tracks by when they joined the library, the newest first.
    Added,
    /// The tracks that were played, the most played first.
    MostPlayed,
    /// The tracks that were played, the last played first.
    LastPlayed,
    /// The tracks that never were.
    Unplayed,
    /// One source alone, the files or a music source by its row in the index: all it
    /// has, with its artists and albums to narrow it by.
    Source(i64),
    /// The playlists the music sources have, asked of them while the window shows.
    Playlists,
}

/// A source as the window has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shelf {
    /// Its row in the index: [`FILES`], or a catalog's.
    pub(super) row: i64,
    /// What the music source is known by; empty for the files.
    pub(super) key: String,
    /// What it is called.
    pub(super) name: String,
}

/// The places, in the order the side list has them, each with its name.
pub(super) const PLACES: [(Place, &str); 7] = [
    (Place::Audio, "Audio"),
    (Place::Folders, "Folders"),
    (Place::Genres, "Genres"),
    (Place::Added, "Recently Added"),
    (Place::MostPlayed, "Most Played"),
    (Place::LastPlayed, "Recently Played"),
    (Place::Unplayed, "Never Played"),
];
/// What the button says that adds a folder to those of the library.
pub(super) const ADD_FOLDER: &str = "Add Folder…";
/// What the place of the sources' playlists is called.
const PLAYLISTS_NAME: &str = "Playlists";
/// What the listener's files are called among the sources.
const FILES_NAME: &str = "Files";
/// The title of the column that says which source a track is of.
const SOURCE_COLUMN: &str = "Source";
/// The setting that keeps where the window is and how large: left, top, width, height.
pub(super) const FRAME: &str = "library.frame";

/// The window as the app shows it.
pub(crate) struct Window {
    pub(super) browser: Browser,
    /// Its top left corner on the desktop, in points.
    pub(super) at: (i32, i32),
    pub(super) canvas: Canvas,
    pub(super) shapes: Vec<Shape>,
    pub(super) generation: u64,
    pub(super) changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    pub(super) grab: Option<(i32, i32)>,
    /// Whether the mouse went down in it and is still down.
    pub(super) pressed: bool,
    /// Whether the keys go to it.
    pub(super) focused: bool,
    /// What is picked in the first list to narrow by, an artist or a folder, by its id in
    /// the index and its name; and the album picked.
    pub(super) artist: Option<(i64, String)>,
    pub(super) album: Option<i64>,
    /// The album picked by its title and who it is by, to find it again when the index
    /// was put in order anew.
    pub(super) album_named: Option<(String, String)>,
    /// While the lists are counted again after the index was put in order anew: the
    /// tracks stay where they are, and are counted once, when all is picked again.
    keeping: bool,
    putting_off: bool,
    /// The sources: the files first, then the music sources in their order. Empty while
    /// the files are all the library has.
    pub(super) sources: Vec<Shelf>,
    /// How many of the tracks' rows are the index's: those after them are `beyond`.
    pub(super) indexed: usize,
    /// The tracks the window shows that the index does not hold: a playlist's, or what a
    /// search found at the sources ([`Window::follow`]).
    pub(super) beyond: Vec<Track>,
    /// The playlists the sources have, each with the place of its source among
    /// `sources`, and the one picked.
    pub(super) lists: Vec<(usize, alpaca_sources::Group)>,
    pub(super) list: Option<usize>,
    /// The artists and albums a search found at the sources, after the index's in their
    /// lists, and the ones picked.
    pub(super) found: Found,
    /// When the search was last typed into.
    pub(super) typed: Option<Instant>,
    /// When a row of the artists or of the albums was last picked: a source is asked
    /// about it once the picking rests, so the rows stepped over cost it nothing.
    pub(super) stepped: Option<Instant>,
    /// What `beyond` was last worked out for; `None` to work it out again.
    pub(super) followed: Option<super::beyond::Stamp>,
    /// Whether a source is being asked for something the window shows.
    pub(super) asking: bool,
    /// The index's generation the lists were last counted at; less than 0 for never.
    pub(super) seen: i64,
    /// The row last pressed, by its list, and when.
    pub(super) last_row: Option<((Pane, usize), Instant)>,
    /// Whether every track that shows is to play as soon as no source is asked for them
    /// any more: a row of the lists over the tracks was pressed twice.
    pub(super) start: bool,
    /// What is left of the wheel's turns, short of a row.
    pub(super) wheel: f32,
}

/// The rows of the lists that show, as last asked of the index.
#[derive(Default)]
pub(super) struct Pages {
    pub(super) artists: (usize, Vec<Vec<String>>),
    pub(super) albums: (usize, Vec<Vec<String>>),
    /// The ids of the albums that show, row for row; `None` for the row of all of them.
    pub(super) ids: Vec<Option<i64>>,
    pub(super) tracks: (usize, Vec<Vec<String>>),
    /// The rows of the tracks that show the track that plays.
    pub(super) playing: Vec<usize>,
}

/// The place at the row `row` down the side, and what it is called. After the places
/// every library has come, when there is a music source, the playlists and each of
/// `sources`.
pub(super) fn place_at(sources: &[Shelf], row: usize) -> Option<(Place, &str)> {
    if let Some((place, name)) = PLACES.get(row) {
        return Some((*place, name));
    }
    match row - PLACES.len() {
        _ if sources.is_empty() => None,
        0 => Some((Place::Playlists, PLAYLISTS_NAME)),
        at => {
            let shelf = sources.get(at - 1)?;
            Some((Place::Source(shelf.row), shelf.name.as_str()))
        }
    }
}

/// A length in milliseconds as a list shows it: `3:07`, `1:02:03`; empty for none.
fn length(ms: i32) -> String {
    if ms <= 0 {
        return String::new();
    }
    let seconds = ms / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A number as a cell shows it: nothing for 0.
fn some(number: i64) -> String {
    if number == 0 {
        String::new()
    } else {
        number.to_string()
    }
}

/// A name as a list shows it: a word for those the tags do not name.
fn named(name: &str, none: &str) -> String {
    if name.is_empty() {
        none.to_string()
    } else {
        name.to_string()
    }
}

impl Window {
    pub(super) fn new(browser: Browser, at: (i32, i32)) -> Window {
        Window {
            browser,
            at,
            canvas: Canvas::new(0, 0),
            shapes: Vec::new(),
            generation: 0,
            changed: Rect::new(0, 0, 0, 0),
            grab: None,
            pressed: false,
            focused: true,
            artist: None,
            album: None,
            album_named: None,
            keeping: false,
            putting_off: false,
            sources: Vec::new(),
            indexed: 0,
            beyond: Vec::new(),
            lists: Vec::new(),
            list: None,
            found: Found::default(),
            typed: None,
            stepped: None,
            followed: None,
            asking: false,
            seen: -1,
            last_row: None,
            start: false,
            wheel: 0.0,
        }
    }

    /// The place picked down the side.
    pub(super) fn place(&self) -> Place {
        let row = self.browser.list(Pane::Side).chosen().unwrap_or(0);
        place_at(&self.sources, row).map_or(Place::Audio, |(place, _)| place)
    }

    /// The one source the lists are of; `None` for all the music as one.
    pub(super) fn source(&self) -> Option<i64> {
        match self.place() {
            Place::Source(source) => Some(source),
            _ => None,
        }
    }

    /// Whether the place picked has artists and albums to narrow its tracks by.
    pub(super) fn by_artist(&self) -> bool {
        matches!(self.place(), Place::Audio | Place::Source(_))
    }

    /// The sources as the index has them now: a row each down the side, and a column
    /// that says which a track is of. With no music source there is neither.
    pub(super) fn sources(&mut self, index: &Index) {
        let catalogs = index.catalogs().unwrap_or_default();
        let picked = self.place();
        self.sources.clear();
        if !catalogs.is_empty() {
            self.sources.push(Shelf {
                row: FILES,
                key: String::new(),
                name: FILES_NAME.to_string(),
            });
        }
        self.sources.extend(catalogs.into_iter().map(|c| Shelf {
            row: c.id,
            key: c.by,
            name: c.name,
        }));
        // with a source: the playlists, then a row for each
        let more = match self.sources.len() {
            0 => 0,
            sources => sources + 1,
        };
        let side = self.browser.list_mut(Pane::Side);
        side.set_count(PLACES.len() + more);
        // a source that is no more leaves all the music picked
        if self.place() != picked {
            self.browser.choose(Pane::Side, Some(0));
            self.picked(index, Pane::Side);
        }
        let columns = &mut self.browser.list_mut(Pane::Tracks).columns;
        let has = columns.last().is_some_and(|c| c.title == SOURCE_COLUMN);
        match (has, self.sources.is_empty()) {
            (false, false) => columns.push(Column::new(SOURCE_COLUMN, 90)),
            (true, true) => {
                columns.pop();
            }
            _ => {}
        }
    }

    /// The tracks the window shows: those of the place picked down the side, of the
    /// album, artist or folder picked in it, searched for what the field holds, in the
    /// order a column's title asked for.
    pub(super) fn view(&self) -> View {
        let narrowed = match (self.album, &self.artist) {
            (Some(album), _) => Scope::Album(album),
            (None, Some((folder, _))) if self.place() == Place::Folders => Scope::Folder(*folder),
            (None, Some((genre, _))) if self.place() == Place::Genres => Scope::Genre(*genre),
            (None, Some((artist, _))) => Scope::Artist(*artist),
            (None, None) => Scope::All,
        };
        // the place says which tracks and how they come until a column's title is pressed
        let (scope, first) = match self.place() {
            Place::Audio | Place::Folders | Place::Genres | Place::Source(_) => {
                (narrowed, (Sort::Library, false))
            }
            // its tracks are not the index's
            Place::Playlists => (Scope::All, (Sort::Library, false)),
            Place::Added => (Scope::All, (Sort::Added, true)),
            Place::MostPlayed => (Scope::Played, (Sort::Plays, true)),
            Place::LastPlayed => (Scope::Played, (Sort::LastPlayed, true)),
            Place::Unplayed => (Scope::Unplayed, (Sort::Library, false)),
        };
        // the number, the artist and the album are the library's own order
        let (sort, turned) = match self.browser.list(Pane::Tracks).sorted {
            Some((1, turned)) => (Sort::Title, turned),
            Some((4, turned)) => (Sort::Length, turned),
            Some((5, turned)) => (Sort::Year, turned),
            Some((6, turned)) => (Sort::Plays, !turned),
            Some((_, turned)) => (Sort::Library, turned),
            None => first,
        };
        let view = View::of(scope).sorted(sort, turned).within(self.source());
        view.searched(self.browser.field.text())
    }

    /// Counts the lists again from `from` on: a pick in one list changes those after it.
    pub(super) fn count(&mut self, index: &Index, from: Pane) {
        let place = self.place();
        if from == Pane::Side {
            let first = match place {
                Place::Audio | Place::Source(_) => {
                    index.artist_count(self.source(), "").unwrap_or(0) + 1
                }
                Place::Folders => index.folder_count("").unwrap_or(0) + 1,
                Place::Genres => index.genre_count().unwrap_or(0) + 1,
                Place::Playlists => self.lists.len(),
                _ => 0,
            };
            self.browser.list_mut(Pane::Artists).reset(first);
            self.list = None;
            // what the sources found comes again with the next look at them
            self.found = Found::default();
            self.found.held.0 = first;
        }
        if matches!(from, Pane::Side | Pane::Artists) {
            let artist = self.artist.as_ref().map(|(id, _)| *id);
            let albums = match place {
                // an artist found at a source has the albums to itself: the index has
                // none of it
                Place::Audio | Place::Source(_) if self.found.artist.is_some() => 1,
                Place::Audio | Place::Source(_) => {
                    index.album_count(self.source(), artist, "").unwrap_or(0) + 1
                }
                _ => 0,
            };
            self.browser.list_mut(Pane::Albums).reset(albums);
            self.found.albums.clear();
            (self.found.album, self.found.held.1) = (None, albums);
        }
        if self.putting_off {
            return;
        }
        // a playlist's tracks are the source's to say, and come with the next look at it;
        // so do those of an artist or an album found at a source
        self.indexed = match place {
            Place::Playlists => 0,
            _ if self.found.picked().is_some() => 0,
            _ => index.count(&self.view()).unwrap_or(0),
        };
        self.beyond.clear();
        self.followed = None;
        let tracks = self.browser.list_mut(Pane::Tracks);
        if self.keeping {
            tracks.set_count(self.indexed);
        } else {
            tracks.reset(self.indexed);
        }
    }

    /// A play was counted: a list that goes by what was played has other tracks now, or
    /// has them in another order.
    pub(super) fn played(&mut self, index: &Index) {
        let place = self.place();
        let by_plays = matches!(self.browser.list(Pane::Tracks).sorted, Some((6, _)));
        let played = matches!(
            place,
            Place::MostPlayed | Place::LastPlayed | Place::Unplayed
        );
        if !(played || by_plays) || self.found.picked().is_some() {
            return;
        }
        self.indexed = index.count(&self.view()).unwrap_or(0);
        let tracks = self.indexed + self.beyond.len();
        self.browser.list_mut(Pane::Tracks).set_count(tracks);
    }

    /// The tracks that show from row `from` on, `most` at most: the index's, and after
    /// them those it does not hold.
    pub(super) fn tracks(&self, index: &Index, from: usize, most: usize) -> Vec<Track> {
        let mut found = Vec::new();
        if from < self.indexed {
            let most = most.min(self.indexed - from);
            found = index.tracks(&self.view(), from, most).unwrap_or_default();
        }
        let after = (from + found.len()).saturating_sub(self.indexed);
        let rest = most.saturating_sub(found.len());
        found.extend(self.beyond.iter().skip(after).take(rest).cloned());
        found
    }

    /// A row of a list was picked: the lists after it are of what it names.
    pub(super) fn picked(&mut self, index: &Index, pane: Pane) {
        let row = self.browser.list(pane).chosen().unwrap_or(0);
        let place = self.place();
        if matches!(pane, Pane::Artists | Pane::Albums) {
            self.stepped = Some(Instant::now());
        }
        match pane {
            Pane::Side => {
                self.browser.panes = match place {
                    Place::Audio | Place::Source(_) => Narrow::Two,
                    Place::Folders | Place::Genres | Place::Playlists => Narrow::One,
                    _ => Narrow::None,
                };
                let first = &mut self.browser.list_mut(Pane::Artists).columns;
                let titles = match place {
                    Place::Folders => ["Folder", "", "Tracks"],
                    Place::Genres => ["Genre", "", "Tracks"],
                    Place::Playlists => ["Playlist", "", SOURCE_COLUMN],
                    _ => ["Artist", "Albums", "Tracks"],
                };
                for (column, title) in first.iter_mut().zip(titles) {
                    column.title = title.to_string();
                }
                (self.artist, self.album) = (None, None);
                self.browser.list_mut(Pane::Tracks).sorted = None;
                self.narrow(index);
            }
            Pane::Artists if place == Place::Playlists => {
                self.list = Some(row).filter(|row| *row < self.lists.len());
                // the tracks come with the next look at the sources
                (self.indexed, self.followed) = (0, None);
                self.beyond.clear();
                self.browser.list_mut(Pane::Tracks).reset(0);
                return;
            }
            Pane::Artists if self.found.at(pane, row).is_some() => {
                self.found.artist = self.found.at(pane, row);
                (self.artist, self.album) = (None, None);
            }
            Pane::Albums if self.found.at(pane, row).is_some() => {
                self.found.album = self.found.at(pane, row);
                self.album = None;
            }
            Pane::Artists => {
                self.found.artist = None;
                let found = match (row, place) {
                    (0, _) => None,
                    (_, Place::Folders) => index.folders("", row - 1, 1).ok(),
                    (_, Place::Genres) => index.genres(row - 1, 1).ok(),
                    _ => index.artists(self.source(), "", row - 1, 1).ok(),
                };
                let group = found.and_then(|mut found| found.pop());
                self.artist = group.map(|group| (group.id, group.name));
                self.album = None;
            }
            Pane::Albums => {
                self.found.album = None;
                let artist = self.artist.as_ref().map(|(id, _)| *id);
                let source = self.source();
                let group = (row > 0).then(|| index.albums(source, artist, "", row - 1, 1).ok());
                let group = group.flatten().and_then(|mut found| found.pop());
                self.album = group.as_ref().map(|group| group.id);
                self.album_named = group.map(|group| (group.name, group.by));
            }
            Pane::Tracks => return,
        }
        self.count(index, pane);
    }

    /// Narrows the artists and the albums to what the search finds, in the place that has
    /// them; anywhere else they are whole.
    pub(super) fn narrow(&self, index: &Index) {
        let typed = if self.by_artist() {
            self.browser.field.text()
        } else {
            ""
        };
        let _ = index.narrow(self.source(), typed, NARROWED_BY);
    }

    /// What is searched for changed. Among all the music, and in one source, the artists
    /// and the albums are those it finds, and none of them is picked any more; elsewhere
    /// what is picked stays, and its tracks are searched.
    pub(super) fn searched(&mut self, index: &Index) {
        self.typed = Some(Instant::now());
        if self.by_artist() {
            self.narrow(index);
            (self.artist, self.album) = (None, None);
            self.count(index, Pane::Side);
        } else if self.place() != Place::Playlists {
            // a playlist's tracks are searched where they are kept
            self.count(index, Pane::Tracks);
        }
    }

    /// The index was put in order again since the lists were counted: ids are other ones
    /// now, and rows may be. What was picked is found again by its name, an artist, a
    /// folder or a genre and an album, and the lists stay where they were scrolled to.
    /// The tracks picked stay picked while there are as many tracks as before.
    pub(super) fn refresh(&mut self, index: &Index) {
        let generation = index.generation().unwrap_or(0);
        if generation == self.seen {
            return;
        }
        self.seen = generation;
        self.sources(index);
        let place = self.place();
        // the playlists are the sources' to say, and nothing of them is the index's
        if place == Place::Playlists {
            return;
        }
        let lists = [Pane::Artists, Pane::Albums, Pane::Tracks];
        let firsts = lists.map(|pane| self.browser.list(pane).first());
        let tracks = self.indexed;
        let artist = self.artist.take().map(|(_, name)| name);
        let album = self.album.take().and(self.album_named.take());
        let lent = (self.found.artist.take(), self.found.album.take());
        (self.keeping, self.putting_off) = (true, true);
        self.narrow(index);
        self.count(index, Pane::Side);
        let again = artist.and_then(|name| {
            let found = match place {
                Place::Folders => index.folder_named(&name),
                Place::Genres => index.genre_named(&name),
                _ => index.artist_named(self.source(), &name),
            };
            found.ok().flatten()
        });
        if let Some((row, group)) = again {
            // after the row for all of them
            self.browser.choose(Pane::Artists, Some(row + 1));
            self.artist = Some((group.id, group.name));
            self.count(index, Pane::Artists);
        } else if lent.0.is_some() {
            // an artist found at a source is picked again when the source says it again
            self.found.artist = lent.0;
            self.count(index, Pane::Artists);
        }
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        let again = album.filter(|_| self.by_artist()).and_then(|(title, by)| {
            let found = index.album_named(self.source(), artist, (&title, &by));
            found.ok().flatten()
        });
        if let Some((row, group)) = again {
            self.browser.choose(Pane::Albums, Some(row + 1));
            self.album = Some(group.id);
            self.album_named = Some((group.name, group.by));
            self.count(index, Pane::Albums);
        } else if lent.1.is_some() {
            self.found.album = lent.1;
        }
        // the tracks, once: of what is picked now
        self.putting_off = false;
        self.count(index, Pane::Tracks);
        self.keeping = false;
        // other tracks than before: the rows picked would be other tracks
        if self.indexed != tracks {
            self.browser.choose(Pane::Tracks, None);
        }
        for (pane, first) in lists.into_iter().zip(firsts) {
            self.browser.list_mut(pane).set_first(first);
        }
    }

    /// The rows that show, asked of the index. `roots` are the folders the listener
    /// picked: a folder shows by its path from the one it lies in. `playing` is where the
    /// track that plays is played from.
    pub(super) fn pages(&self, index: &Index, roots: &[PathBuf], playing: Option<&Path>) -> Pages {
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        let (place, source) = (self.place(), self.source());
        let folders = place == Place::Folders;
        let all = |list: Pane, of: &str| {
            let count = self.browser.list(list).count().saturating_sub(1);
            vec![format!("All ({count} {of})"), String::new(), String::new()]
        };
        let ids = std::cell::RefCell::new(Vec::new());
        let groups = |pane: Pane, of: &str, cells: &dyn Fn(&Group) -> Vec<String>| {
            let (first, showing) = self.browser.shown(pane);
            // the first row stands for all of them; the index's rows start after it
            let from = first.saturating_sub(1);
            let most = showing.saturating_sub(usize::from(first == 0));
            // no more of the index's rows than the list counts as its own
            let (_, held) = self.found.of(pane);
            let own = most.min(held.saturating_sub(1 + from));
            let found = match (pane, place) {
                (Pane::Artists, Place::Folders) => index.folders("", from, own),
                (Pane::Artists, Place::Genres) => index.genres(from, own),
                (Pane::Artists, _) => index.artists(source, "", from, own),
                _ => index.albums(source, artist, "", from, own),
            };
            let found = found.unwrap_or_default();
            let mut rows: Vec<Vec<String>> = Vec::new();
            let all_shows = first == 0 && showing > 0;
            if all_shows {
                rows.push(all(pane, of));
            }
            rows.extend(found.iter().map(cells));
            // after the index's rows, what a search found at the sources
            let (lent, held) = self.found.of(pane);
            let after = (from + found.len() + 1).saturating_sub(held);
            let lent = lent.iter().skip(after).take(most - found.len());
            let lent: Vec<Vec<String>> = lent.map(|(_, group)| Found::cells(pane, group)).collect();
            if pane == Pane::Albums {
                let mut ids = ids.borrow_mut();
                ids.extend(all_shows.then_some(None));
                ids.extend(found.iter().map(|group| Some(group.id)));
                ids.extend(lent.iter().map(|_| None));
            }
            rows.extend(lent);
            (first, rows)
        };
        let artists = if place == Place::Playlists {
            let (first, showing) = self.browser.shown(Pane::Artists);
            let lists = self.lists.iter().skip(first).take(showing);
            let rows = lists.map(|(source, list)| {
                let of = self.sources.get(*source).map(|shelf| shelf.name.clone());
                vec![list.name.clone(), String::new(), of.unwrap_or_default()]
            });
            (first, rows.collect())
        } else if folders {
            groups(Pane::Artists, "folders", &|group| {
                vec![
                    inside(&group.name, roots),
                    String::new(),
                    some(group.tracks),
                ]
            })
        } else if place == Place::Genres {
            groups(Pane::Artists, "genres", &|group| {
                let name = named(&group.name, "(no genre)");
                vec![name, String::new(), some(group.tracks)]
            })
        } else {
            groups(Pane::Artists, "artists", &|group| {
                let name = named(&group.name, "(no artist)");
                vec![name, some(group.albums), some(group.tracks)]
            })
        };
        let albums = groups(Pane::Albums, "albums", &|group| {
            let name = named(&group.name, "(no album)");
            vec![name, some(i64::from(group.year)), some(group.tracks)]
        });
        let (first, showing) = self.browser.shown(Pane::Tracks);
        let found = self.tracks(index, first, showing);
        let cells = |track: &Track| {
            let of = self.sources.iter().find(|shelf| shelf.row == track.source);
            vec![
                some(i64::from(track.track)),
                track.title.clone(),
                track.artist.clone(),
                track.album.clone(),
                length(track.length_ms),
                some(i64::from(track.year)),
                some(i64::from(track.plays)),
                of.map(|shelf| shelf.name.clone()).unwrap_or_default(),
            ]
        };
        let plays = |track: &&Track| playing == Some(Path::new(&track.location));
        let rows = found.iter().zip(first..);
        let playing = rows.filter(|(track, _)| plays(track)).map(|(_, row)| row);
        Pages {
            artists,
            albums,
            ids: ids.into_inner(),
            tracks: (first, found.iter().map(cells).collect()),
            playing: playing.collect(),
        }
    }

    /// What is to play: the tracks picked, or with none picked every track the window
    /// shows; a few thousand at most.
    pub(super) fn chosen(&self, index: &Index) -> Vec<Track> {
        let picked = self.browser.list(Pane::Tracks).picked();
        let all = [(0, MOST - 1)];
        let stretches = if picked.is_empty() { &all[..] } else { picked };
        let mut files = Vec::new();
        for (first, last) in stretches {
            let most = (last - first + 1).min(MOST - files.len());
            files.extend(self.tracks(index, *first, most));
        }
        files
    }

    /// The list to play for the one track picked, and that track's place in it: every
    /// track the window shows, or of a longer list the few thousand from the track on.
    /// `None` unless one track is picked.
    pub(super) fn list_from(&self, index: &Index) -> Option<(Vec<Track>, usize)> {
        let list = self.browser.list(Pane::Tracks);
        let [(row, last)] = list.picked() else {
            return None;
        };
        if row != last {
            return None;
        }
        let first = if list.count() > MOST { *row } else { 0 };
        Some((self.tracks(index, first, MOST), row - first))
    }
}

/// The folder `path` as the list of folders shows it: from the folder the listener picked
/// that it lies in, that folder's own name first.
fn inside(path: &str, roots: &[PathBuf]) -> String {
    let path = Path::new(path);
    let within = roots.iter().find_map(|root| {
        let rest = path.strip_prefix(root.parent()?).ok()?;
        Some(rest.to_string_lossy().into_owned())
    });
    within.unwrap_or_else(|| path.to_string_lossy().into_owned())
}
