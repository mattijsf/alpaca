// SPDX-License-Identifier: GPL-3.0-or-later

//! The window the library is browsed in ([`alpaca_ui::browser`]): what its lists hold and
//! what a pick in one of them leads to. The app's part of it is in `shown.rs`.
//!
//! The lists hold nothing: the window keeps which artist and which album are picked, and
//! every drawing asks the index for the rows that show.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_library::{Group, Index, Kind, Scope, Sort, Track, View, FILES};
use alpaca_ui::browser::{Browser, Narrow, Pane};
use alpaca_ui::paint::Shape;
use alpaca_ui::{Canvas, Rect};

use super::art::key;
use super::beyond::Found;
pub(super) use super::laid::{Col, SideRow};

/// The id of the library's window among the windows a shell shows.
pub const LIBRARY_WINDOW: u32 = 0x8000_0005;

/// The most tracks a search may find for the lists over the tracks to be narrowed to them
/// with every key typed: a search that finds more leaves those lists whole until the
/// typing rests, and then narrows them when it finds no more than [`BROADLY`].
pub(super) const NARROWED_BY: usize = 2000;
pub(super) const BROADLY: usize = 100_000;
/// The most tracks that play or join the playlist in one go.
pub(super) const MOST: usize = 5000;
/// A place down the side: a way to look at the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// All the music, with artists and albums to narrow it by.
    Audio,
    /// All the albums by their covers, and the tracks of the one picked.
    Albums,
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

/// What the button says that adds a folder to those of the library.
pub(super) const ADD_FOLDER: &str = "Add Folder…";
/// What the place of the sources' playlists is called.
pub(super) const PLAYLISTS_NAME: &str = "Playlists";
/// What the listener's files are called among the sources.
const FILES_NAME: &str = "Files";
/// The title of the column that says which source a track is of.
pub(super) const SOURCE_COLUMN: &str = "Source";
/// The setting that keeps where the window is and how large: left, top, width, height.
pub(super) const FRAME: &str = "library.frame";
/// The setting that keeps the place the window was left at, by what it is called.
pub(super) const PLACE: &str = "library.place";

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
    /// Whether the library holds no track of the artist picked: one a source lists.
    /// What the source has of it then shows also while something is searched for.
    pub(super) artist_bare: bool,
    pub(super) album: Option<i64>,
    /// The album picked as the index gave it: its title and who it is by find it again
    /// when the index was put in order anew, and the card over the tracks says them.
    pub(super) album_of: Option<Group>,
    /// The rows of the list down the side.
    pub(super) side: Vec<SideRow>,
    /// The columns the tracks have now, and the one a press on its title sorts them by,
    /// with whether the order is turned round.
    pub(super) cols: Vec<Col>,
    pub(super) sort: Option<(Col, bool)>,
    /// While the lists are counted again after the index was put in order anew: the
    /// tracks stay where they are, and are counted once, when all is picked again.
    pub(super) keeping: bool,
    pub(super) putting_off: bool,
    /// Whether what is searched for finds too much for the lists over the tracks to be
    /// narrowed with every key: they are once the typing rests.
    pub(super) broad: bool,
    /// The most tracks the search could find for the lists to be narrowed, as they
    /// were last: the same holds when they are counted again for another reason.
    pub(super) narrowed_by: usize,
    /// The column each of the lists of artists, albums, folders and genres is ordered
    /// by, as its title shows it, and whether turned round; `None` for its own order.
    pub(super) marks: [Option<(usize, bool)>; 4],
    /// The place to pick when the window first learns which places there are: the one
    /// it was left at.
    pub(super) wanted: Option<String>,
    /// The rows last asked of the index, and what the window showed then: while that
    /// is the same, they are not asked again.
    pub(super) shown: Option<(u64, Pages)>,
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
    /// When a name was last followed ([`Window::led`]), and where in the window the
    /// mouse was: the second press of a double click on it is passed over, with `passed`
    /// set while that press is held.
    pub(super) led_at: Option<(Instant, (i32, i32))>,
    pub(super) passed: bool,
    /// Whether every track that shows is to play as soon as no source is asked for them
    /// any more: a row of the lists over the tracks was pressed twice.
    pub(super) start: bool,
    /// The same for joining the playlist: the menu's Enqueue on such a row.
    pub(super) add: bool,
    /// The row the menu was last asked for, by its list: what the menu's commands are
    /// about.
    pub(super) menu_at: Option<(Pane, usize)>,
    /// What is left of the wheel's turns, short of a row.
    pub(super) wheel: f32,
}

/// The rows of the lists that show, as last asked of the index.
#[derive(Default)]
pub(super) struct Pages {
    pub(super) artists: (usize, Vec<Vec<String>>),
    pub(super) albums: (usize, Vec<Vec<String>>),
    /// What the cover of each album that shows is kept by, row for row: its id in the
    /// index, or for an album a source found a number less than 0 ([`art::key`]);
    /// `None` for the row of all of them.
    ///
    /// [`art::key`]: super::art::key
    pub(super) ids: Vec<Option<i64>>,
    /// The albums among those that a source found: what the cover is kept by, the place
    /// of the source among the window's, and the album's id there, to ask for it.
    pub(super) lent: Vec<(i64, usize, String)>,
    pub(super) tracks: (usize, Vec<Vec<String>>),
    /// The rows of the tracks that show the track that plays.
    pub(super) playing: Vec<usize>,
    /// What the small picture of each track that shows is kept by, and where the track
    /// plays from, which is what the picture is read by: the id of the album it is on,
    /// or for a track the index does not hold a number less than 0.
    pub(super) of: Vec<(i64, String)>,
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
pub(super) fn some(number: i64) -> String {
    if number == 0 {
        String::new()
    } else {
        number.to_string()
    }
}

/// A name as a list shows it: a word for those the tags do not name.
pub(super) fn named(name: &str, none: &str) -> String {
    if name.is_empty() {
        none.to_string()
    } else {
        name.to_string()
    }
}

impl Window {
    pub(super) fn new(browser: Browser, at: (i32, i32)) -> Window {
        let mut window = Window::bare(browser, at);
        window.lay_side();
        window
    }

    fn bare(browser: Browser, at: (i32, i32)) -> Window {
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
            artist_bare: false,
            album: None,
            album_of: None,
            side: Vec::new(),
            cols: Vec::new(),
            sort: None,
            keeping: false,
            putting_off: false,
            broad: false,
            narrowed_by: NARROWED_BY,
            marks: [None; 4],
            wanted: None,
            shown: None,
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
            led_at: None,
            passed: false,
            start: false,
            add: false,
            menu_at: None,
            wheel: 0.0,
        }
    }

    /// The place picked down the side.
    pub(super) fn place(&self) -> Place {
        let row = self.browser.list(Pane::Side).chosen();
        match row.and_then(|row| self.side.get(row)) {
            Some(SideRow::At(place, ..)) => *place,
            _ => Place::Audio,
        }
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

    /// Whether the place picked has a list of albums.
    pub(super) fn has_albums(&self) -> bool {
        self.by_artist() || self.place() == Place::Albums
    }

    /// The sources as the index has them now: a row each down the side, and a column
    /// that says which a track is of. With no music source there is neither.
    pub(super) fn sources(&mut self, index: &Index) {
        let catalogs = index.catalogs().unwrap_or_default();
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
        // a source that is no more leaves all the music picked
        if !self.lay_side() {
            self.picked(index, Pane::Side);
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
            Place::Audio | Place::Albums | Place::Folders | Place::Genres | Place::Source(_) => {
                (narrowed, (Sort::Library, false))
            }
            // its tracks are not the index's
            Place::Playlists => (Scope::All, (Sort::Library, false)),
            Place::Added => (Scope::All, (Sort::Added, true)),
            Place::MostPlayed => (Scope::Played, (Sort::Plays, true)),
            Place::LastPlayed => (Scope::Played, (Sort::LastPlayed, true)),
            Place::Unplayed => (Scope::Unplayed, (Sort::Library, false)),
        };
        // the number and the source are the library's own order
        let (sort, turned) = match self.sort {
            Some((Col::Title, turned)) => (Sort::Title, turned),
            Some((Col::Artist, turned)) => (Sort::Artist, turned),
            Some((Col::Album, turned)) => (Sort::Album, turned),
            Some((Col::Length, turned)) => (Sort::Length, turned),
            Some((Col::Year, turned)) => (Sort::Year, turned),
            // the most played first
            Some((Col::Plays, turned)) => (Sort::Plays, !turned),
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
                Place::Audio | Place::Source(_) | Place::Albums => {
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
        self.sort_by_what_shows();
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
        self.lay_tracks(index);
    }

    /// A play was counted: a list that goes by what was played has other tracks now, or
    /// has them in another order.
    pub(super) fn played(&mut self, index: &Index) {
        let place = self.place();
        let by_plays = matches!(self.sort, Some((Col::Plays, _)));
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
                self.browser.set_panes(match place {
                    Place::Audio | Place::Source(_) => Narrow::Two,
                    Place::Albums => Narrow::Tiles,
                    Place::Folders | Place::Genres | Place::Playlists => Narrow::One,
                    _ => Narrow::None,
                });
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
                self.sort = None;
                // each list in the order it was last given
                let first = self.kind().and_then(|kind| self.marks[kind as usize]);
                self.browser.list_mut(Pane::Artists).sorted = first;
                self.browser.list_mut(Pane::Albums).sorted = self.marks[Kind::Albums as usize];
                self.narrow(index, NARROWED_BY);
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
                self.artist_bare = group.as_ref().is_some_and(|group| group.tracks == 0);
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
                self.album_of = group;
            }
            Pane::Tracks => return,
        }
        self.count(index, pane);
    }

    /// A number that is the same while the window would ask the index for the same rows
    /// ([`Window::pages`]): made of what is picked, searched and scrolled to, of what the
    /// sources answered so far, and of what the caller knows changes the rows besides,
    /// `beside`: the index's order, the plays counted, the track that plays, the folders.
    pub(super) fn stamp(&self, beside: (i64, u64, Option<&Path>, &[PathBuf])) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        beside.hash(&mut hash);
        self.browser.list(Pane::Side).chosen().hash(&mut hash);
        (&self.artist, self.album, self.indexed, self.beyond.len()).hash(&mut hash);
        (self.list, self.lists.len(), self.sources.len(), self.broad).hash(&mut hash);
        self.browser.field.text().hash(&mut hash);
        format!(
            "{:?}{:?}{:?}{:?}",
            self.followed, self.sort, self.marks, self.cols
        )
        .hash(&mut hash);
        let found = &self.found;
        (found.artists.len(), found.albums.len(), found.held).hash(&mut hash);
        for picked in [&found.artist, &found.album] {
            picked
                .as_ref()
                .map(|(at, group)| (at, &group.id))
                .hash(&mut hash);
        }
        for pane in [Pane::Artists, Pane::Albums, Pane::Tracks] {
            (self.browser.shown(pane), self.browser.list(pane).count()).hash(&mut hash);
        }
        hash.finish()
    }

    /// The rows that show, with the number they are good for ([`Window::stamp`]): asked
    /// of the index when what the window shows is another than at the last step, not
    /// with every step. `beside` is how much changed that the window does not know of,
    /// the track that plays and the folders the listener picked.
    pub(super) fn rows(
        &mut self,
        index: &Index,
        (changes, playing, roots): (u64, Option<&Path>, &[PathBuf]),
    ) -> (u64, Pages) {
        let generation = index.generation().unwrap_or(0);
        let stamp = self.stamp((generation, changes, playing, roots));
        let pages = match self.shown.take() {
            Some((was, pages)) if was == stamp => pages,
            _ => self.pages(index, roots, playing),
        };
        (stamp, pages)
    }

    /// The rows that show, asked of the index. `roots` are the folders the listener
    /// picked: a folder shows by its path from the one it lies in. `playing` is where the
    /// track that plays is played from.
    pub(super) fn pages(&self, index: &Index, roots: &[PathBuf], playing: Option<&Path>) -> Pages {
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        let (place, source) = (self.place(), self.source());
        let folders = place == Place::Folders;
        // albums as tiles say who they are by and the year under their title
        let tiles = self.browser.list(Pane::Albums).tiles();
        let all = |list: Pane, of: &str| {
            let count = self.browser.list(list).count().saturating_sub(1);
            all_of(count, of, tiles && list == Pane::Albums)
        };
        let ids = std::cell::RefCell::new(Vec::new());
        let asks = std::cell::RefCell::new(Vec::new());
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
            let lent: Vec<&(usize, alpaca_sources::Group)> = lent.collect();
            if pane == Pane::Albums {
                let mut ids = ids.borrow_mut();
                ids.extend(all_shows.then_some(None));
                ids.extend(found.iter().map(|group| Some(group.id)));
                // a found album's cover is the source's to give, by the album's id there
                for (at, group) in &lent {
                    let key = self
                        .sources
                        .get(*at)
                        .map(|shelf| key(&shelf.key, &group.id));
                    let ask = key.map(|key| (key, *at, group.id.clone()));
                    asks.borrow_mut().extend(ask);
                    ids.push(key);
                }
            }
            rows.extend(lent.iter().map(|(_, group)| Found::cells(pane, group)));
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
        let albums = groups(Pane::Albums, "albums", &|group| album_cells(group, tiles));
        let (first, showing) = self.browser.shown(Pane::Tracks);
        let found = self.tracks(index, first, showing);
        let cell = |track: &Track, col: &Col| match col {
            Col::Number => some(i64::from(track.track)),
            Col::Title => track.title.clone(),
            Col::Artist => track.artist.clone(),
            Col::Album => track.album.clone(),
            Col::Length => length(track.length_ms),
            Col::Year => some(i64::from(track.year)),
            Col::Plays => some(i64::from(track.plays)),
            Col::Source => {
                let of = self.sources.iter().find(|shelf| shelf.row == track.source);
                of.map(|shelf| shelf.name.clone()).unwrap_or_default()
            }
        };
        let cells = |track: &Track| -> Vec<String> {
            self.cols.iter().map(|col| cell(track, col)).collect()
        };
        let plays = |track: &&Track| playing == Some(Path::new(&track.location));
        let rows = found.iter().zip(first..);
        let playing = rows.filter(|(track, _)| plays(track)).map(|(_, row)| row);
        Pages {
            artists,
            albums,
            ids: ids.into_inner(),
            lent: asks.into_inner(),
            tracks: (first, found.iter().map(cells).collect()),
            playing: playing.collect(),
            of: found
                .iter()
                .map(|track| (self.cover_of(track), track.location.clone()))
                .collect(),
        }
    }

    /// What the cover of `track`'s album is kept by: the album's id in the index, or for
    /// a track the index does not hold a number less than 0 that the tracks of one
    /// album of one source share, so that the source is asked for the album's cover
    /// once.
    fn cover_of(&self, track: &Track) -> i64 {
        if track.album_id != 0 {
            return track.album_id;
        }
        let shelf = self.sources.iter().find(|shelf| shelf.row == track.source);
        let source = shelf.map_or("", |shelf| shelf.key.as_str());
        if track.album.is_empty() {
            key(source, &track.location)
        } else {
            key(source, &format!("{}\n{}", track.artist, track.album))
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

/// What the row for all of a list says: how many `of` them there are, `count`. As a tile
/// it says so in its two lines.
fn all_of(count: usize, of: &str, tile: bool) -> Vec<String> {
    // one of them is "1 artist", not "1 artists"
    let of = if count == 1 {
        of.strip_suffix('s').unwrap_or(of)
    } else {
        of
    };
    if tile {
        return vec!["All Albums".to_string(), format!("{count} {of}")];
    }
    vec![format!("All ({count} {of})"), String::new(), String::new()]
}

/// What an album's row says: its title, year and tracks; as a tile its title, and under
/// it who it is by and the year.
fn album_cells(group: &Group, tile: bool) -> Vec<String> {
    let name = named(&group.name, "(no album)");
    if tile {
        let parts = [group.by.clone(), some(i64::from(group.year))];
        let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        return vec![name, parts.join(" · ")];
    }
    vec![name, some(i64::from(group.year)), some(group.tracks)]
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
