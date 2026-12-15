// SPDX-License-Identifier: GPL-3.0-or-later

//! The window the library is browsed in ([`alpaca_ui::browser`]): what its lists hold and
//! what a pick in one of them leads to.
//!
//! The lists hold nothing: the window keeps which artist and which album are picked, and
//! every drawing asks the index for the rows that show.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_library::{Group, Index, Kind, Scope, Sort, Track, View, FILES};
use alpaca_ui::browser::{Browser, Narrow, Pane};
use alpaca_ui::list::Column;
use alpaca_ui::paint::Shape;
use alpaca_ui::{Canvas, Rect};

pub(crate) use alpaca_shelves::{Place, Shelf, SideRow};

use crate::beyond::Found;
use crate::key;
pub(crate) use crate::laid::Col;
use crate::laid::{album_cells, all_of, inside};

/// The most tracks a search may find for the lists over the tracks to be narrowed to them
/// with every key typed: a search that finds more leaves those lists whole until the
/// typing rests, and then narrows them when it finds no more than [`BROADLY`].
pub const NARROWED_BY: usize = 2000;
/// The most tracks a search may find for the lists to be narrowed once the typing rests.
pub const BROADLY: usize = 100_000;
/// The most tracks that play or join the playlist in one go: as many as a source is
/// asked for of what is picked.
pub const MOST: usize = alpaca_shelves::looks::TRACKS;

/// What the button says that adds a folder to those of the library.
pub const ADD_FOLDER: &str = "Add Folder…";
/// What the button says that asks the sources for their playlists again.
pub const REFRESH: &str = "Refresh";
/// The title of the column that says which source a track is of.
pub(crate) const SOURCE_COLUMN: &str = "Source";
/// The setting that keeps where the window is and how large: left, top, width, height.
pub const FRAME: &str = "library.frame";
/// The setting that keeps the place the window was left at, by what it is called.
pub const PLACE: &str = "library.place";
/// The setting that keeps the sources whose playlists show under them, by what each is
/// known by, a line each.
pub const OPEN: &str = "library.open";

/// The window as the app shows it.
pub struct Window {
    /// The window's lists, field and buttons.
    pub browser: Browser,
    /// Its top left corner on the desktop, in points.
    pub at: (i32, i32),
    /// Its pixels as last drawn.
    pub canvas: Canvas,
    /// What was drawn into them.
    pub shapes: Vec<Shape>,
    /// How many times it was drawn; 0 for never.
    pub generation: u64,
    /// The part of the pixels the last drawing changed.
    pub changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    pub grab: Option<(i32, i32)>,
    /// Whether the mouse went down in it and is still down.
    pub pressed: bool,
    /// Whether the keys go to it.
    pub focused: bool,
    /// What is picked in the first list to narrow by, an artist or a folder, by its id in
    /// the index and its name; and the album picked.
    pub artist: Option<(i64, String)>,
    /// Whether the library holds no track of the artist picked: one a source lists.
    /// What the source has of it then shows also while something is searched for.
    pub artist_bare: bool,
    /// The album picked, by its id in the index.
    pub album: Option<i64>,
    /// The album picked as the index gave it: its title and who it is by find it again
    /// when the index was put in order anew, and the card over the tracks says them.
    pub album_of: Option<Group>,
    /// The rows of the list down the side.
    pub side: Vec<SideRow>,
    /// The columns the tracks have now, and the one a press on its title sorts them by,
    /// with whether the order is turned round.
    pub cols: Vec<Col>,
    /// The column the tracks are sorted by, and whether turned round.
    pub sort: Option<(Col, bool)>,
    /// While the lists are counted again after the index was put in order anew: the
    /// tracks stay where they are, and are counted once, when all is picked again.
    pub keeping: bool,
    /// While the lists are counted again: the counting of the tracks waits for it to end.
    pub putting_off: bool,
    /// Whether what is searched for finds too much for the lists over the tracks to be
    /// narrowed with every key: they are once the typing rests.
    pub broad: bool,
    /// The most tracks the search could find for the lists to be narrowed, as they
    /// were last: the same holds when they are counted again for another reason.
    pub narrowed_by: usize,
    /// The column each of the lists of artists, albums, folders and genres is ordered
    /// by, as its title shows it, and whether turned round; `None` for its own order.
    pub marks: [Option<(usize, bool)>; 4],
    /// The place to pick when the window first learns which places there are: the one
    /// it was left at.
    pub wanted: Option<String>,
    /// The rows last asked of the index, and what the window showed then: while that
    /// is the same, they are not asked again.
    pub shown: Option<(u64, Pages)>,
    /// The sources: the files first, then the music sources in their order. Empty while
    /// the files are all the library has.
    pub sources: Vec<Shelf>,
    /// Whether the listener's files are among the sources: not on a phone, whose music
    /// is a catalog of the index.
    pub files: bool,
    /// How many of the tracks' rows are the index's: those after them are `beyond`.
    pub indexed: usize,
    /// The tracks the window shows that the index does not hold: a playlist's, or what a
    /// search found at the sources ([`Window::follow`]).
    pub beyond: Vec<Track>,
    /// The playlists the sources have, each with what its source is known by, and the
    /// one picked.
    pub lists: Vec<(String, alpaca_sources::Group)>,
    /// The playlist picked, by its place among them.
    pub list: Option<usize>,
    /// Whether the sources are still to be asked for their playlists where none shows.
    pub relist: bool,
    /// The sources whose playlists show under them down the side, by what each is known
    /// by: the others keep theirs out of sight.
    pub open: Vec<String>,
    /// The artists and albums a search found at the sources, after the index's in their
    /// lists, and the ones picked.
    pub found: Found,
    /// When the search was last typed into.
    pub typed: Option<Instant>,
    /// When a row of the artists or of the albums was last picked, or a playlist down
    /// the side: a source is asked
    /// about it once the picking rests, so the rows stepped over cost it nothing.
    pub stepped: Option<Instant>,
    /// What `beyond` was last worked out for; `None` to work it out again.
    pub followed: Option<crate::beyond::Stamp>,
    /// Whether a source is being asked for something the window shows, and whether the
    /// source of the playlist picked could not say its tracks just now.
    pub asking: bool,
    /// Whether the source of the playlist picked could not say its tracks.
    pub unanswered: bool,
    /// The index's generation the lists were last counted at; less than 0 for never.
    pub seen: i64,
    /// The row last pressed, by its list, and when.
    pub last_row: Option<((Pane, usize), Instant)>,
    /// When a name was last followed ([`Window::led`]), and where in the window the
    /// mouse was: the second press of a double click on it is passed over, with `passed`
    /// set while that press is held.
    pub led_at: Option<(Instant, (i32, i32))>,
    /// Whether the press held now is the second of a double click on a name followed.
    pub passed: bool,
    /// Whether every track that shows is to play as soon as no source is asked for them
    /// any more: a row of the lists over the tracks was pressed twice.
    pub start: bool,
    /// The same for joining the playlist: the menu's Enqueue on such a row.
    pub add: bool,
    /// The row the menu was last asked for, by its list: what the menu's commands are
    /// about.
    pub menu_at: Option<(Pane, usize)>,
    /// What is left of the wheel's turns, short of a row.
    pub wheel: f32,
}

/// The rows of the lists that show, as last asked of the index.
#[derive(Default)]
pub struct Pages {
    /// The artists that show: the row of the first, and the cells of each.
    pub artists: (usize, Vec<Vec<String>>),
    /// The albums that show, likewise.
    pub albums: (usize, Vec<Vec<String>>),
    /// What the cover of each album that shows is kept by, row for row: its id in the
    /// index, or for an album a source found a number less than 0 ([`key`]);
    /// `None` for the row of all of them.
    ///
    /// [`key`]: crate::key
    pub ids: Vec<Option<i64>>,
    /// The albums among those that a source found: what the cover is kept by, the place
    /// of the source among the window's, and the album's id there, to ask for it.
    pub lent: Vec<(i64, usize, String)>,
    /// The tracks that show, likewise.
    pub tracks: (usize, Vec<Vec<String>>),
    /// The rows of the artists (or folders/genres) that hold the track that plays.
    pub playing_artists: Vec<usize>,
    /// The rows or tiles of the albums that hold the track that plays.
    pub playing_albums: Vec<usize>,
    /// The rows of the tracks that show the track that plays.
    pub playing: Vec<usize>,
    /// What the small picture of each track that shows is kept by, and where the track
    /// plays from, which is what the picture is read by: the id of the album it is on,
    /// or for a track the index does not hold a number less than 0.
    pub of: Vec<(i64, String)>,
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
pub fn some(number: i64) -> String {
    if number == 0 {
        String::new()
    } else {
        number.to_string()
    }
}

/// A name as a list shows it: a word for those the tags do not name.
pub fn named(name: &str, none: &str) -> String {
    if name.is_empty() {
        none.to_string()
    } else {
        name.to_string()
    }
}

impl Window {
    /// The window over `browser`, its top left corner at `at`, at the place it opens on.
    pub fn new(browser: Browser, at: (i32, i32)) -> Window {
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
            files: true,
            indexed: 0,
            beyond: Vec::new(),
            lists: Vec::new(),
            relist: true,
            open: Vec::new(),
            list: None,
            found: Found::default(),
            typed: None,
            stepped: None,
            followed: None,
            asking: false,
            unanswered: false,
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
    pub fn place(&self) -> Place {
        let row = self.browser.list(Pane::Side).chosen();
        match row.and_then(|row| self.side.get(row)) {
            Some(SideRow::At(place, ..)) => *place,
            _ => Place::Audio,
        }
    }

    /// The one source the lists are of; `None` for all the music as one.
    pub fn source(&self) -> Option<i64> {
        self.place().source()
    }

    /// Whether the place picked has artists and albums to narrow its tracks by.
    pub fn by_artist(&self) -> bool {
        self.place().by_artist()
    }

    /// Whether the place picked has a list of albums.
    pub fn has_albums(&self) -> bool {
        self.place().has_albums()
    }

    /// The sources as the index has them now: a row each down the side, and a column
    /// that says which a track is of. With no music source there is neither.
    pub fn sources(&mut self, index: &Index) {
        self.sources = alpaca_shelves::shelves(index.catalogs().unwrap_or_default());
        if !self.files {
            self.sources.retain(|shelf| shelf.row != FILES);
        }
        // a source that is no more leaves all the music picked
        if !self.lay_side() {
            self.picked(index, Pane::Side);
        }
    }

    /// The tracks the window shows: those of the place picked down the side, of the
    /// album, artist or folder picked in it, searched for what the field holds, in the
    /// order a column's title asked for.
    pub fn view(&self) -> View {
        let place = self.place();
        let first = self.artist.as_ref().map(|(id, _)| *id);
        // the place says which tracks and how they come until a column's title is pressed
        let (scope, first) = place.tracks(place.narrowed(self.album, first));
        // the number and the source are the library's own order
        let (sort, turned) = match self.sort {
            Some((Col::Title, turned)) => (Sort::Title, turned),
            Some((Col::Artist, turned)) => (Sort::Artist, turned),
            Some((Col::Album, turned)) => (Sort::Album, turned),
            Some((Col::Length, turned)) => (Sort::Length, turned),
            Some((Col::Year, turned)) => (Sort::Year, turned),
            // the most played / highest rated first
            Some((Col::Plays, turned)) => (Sort::Plays, !turned),
            Some((Col::Rating, turned)) => (Sort::Rating, !turned),
            Some((_, turned)) => (Sort::Library, turned),
            None => first,
        };
        let view = View::of(scope).sorted(sort, turned).within(self.source());
        view.searched(self.browser.field.text())
    }

    /// Counts the lists again from `from` on: a pick in one list changes those after it.
    pub fn count(&mut self, index: &Index, from: Pane) {
        let place = self.place();
        if from == Pane::Side {
            let first = match place {
                Place::Audio | Place::Artists | Place::Source(_) => {
                    index.artist_count(self.source(), "").unwrap_or(0) + 1
                }
                Place::Folders => index.folder_count("").unwrap_or(0) + 1,
                Place::Genres => index.genre_count().unwrap_or(0) + 1,
                Place::Playlists => self.lists.len(),
                _ => 0,
            };
            self.browser.list_mut(Pane::Artists).reset(first);
            // a playlist down the side is the one whose tracks show
            self.list = match place {
                Place::List(at) => Some(at),
                _ => None,
            };
            // what the sources found comes again with the next look at them
            self.found = Found::default();
            self.found.held.0 = first;
        }
        if matches!(from, Pane::Side | Pane::Artists) {
            let first = self.artist.as_ref().map(|(id, _)| *id);
            let albums = match place {
                // an artist found at a source has the albums to itself: the index has
                // none of it
                Place::Audio | Place::Artists | Place::Source(_) if self.found.artist.is_some() => {
                    1
                }
                Place::Genres => match first {
                    Some(genre) => index.genre_album_count(genre, "").unwrap_or(0) + 1,
                    None => index.album_count(self.source(), None, "").unwrap_or(0) + 1,
                },
                Place::Audio | Place::Artists | Place::Source(_) | Place::Albums => {
                    index.album_count(self.source(), first, "").unwrap_or(0) + 1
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
            Place::Playlists | Place::List(_) => 0,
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
    pub fn played(&mut self, index: &Index) {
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

    /// A rating changed: refresh count/order when viewing Top Rated or sorted by Rating.
    pub fn rated(&mut self, index: &Index) {
        let place = self.place();
        let by_rating = matches!(self.sort, Some((Col::Rating, _)));
        if !(place == Place::TopRated || by_rating) || self.found.picked().is_some() {
            return;
        }
        self.indexed = index.count(&self.view()).unwrap_or(0);
        let tracks = self.indexed + self.beyond.len();
        self.browser.list_mut(Pane::Tracks).set_count(tracks);
    }

    /// The tracks that show from row `from` on, `most` at most: the index's, and after
    /// them those it does not hold.
    pub fn tracks(&self, index: &Index, from: usize, most: usize) -> Vec<Track> {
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
    pub fn picked(&mut self, index: &Index, pane: Pane) {
        let row = self.browser.list(pane).chosen().unwrap_or(0);
        let place = self.place();
        // a playlist stepped over down the side is not asked for either
        let list = pane == Pane::Side && matches!(place, Place::List(_));
        if matches!(pane, Pane::Artists | Pane::Albums) || list {
            self.stepped = Some(Instant::now());
        }
        match pane {
            Pane::Side => {
                self.browser.set_panes(match place {
                    Place::Audio | Place::Source(_) => Narrow::Two,
                    Place::Artists | Place::Genres => Narrow::Split,
                    Place::Folders => Narrow::Beside,
                    Place::Albums => Narrow::Tiles,
                    Place::Playlists => Narrow::One,
                    _ => Narrow::None,
                });
                let count = |title: &str, width: i32| Column::new(title, width).right();
                let columns = match place {
                    Place::Artists => vec![Column::new("Artist", 0), count("Albums", 54)],
                    Place::Folders => vec![Column::new("Folder", 0), count("Tracks", 54)],
                    Place::Genres => vec![Column::new("Genre", 0), count("Tracks", 54)],
                    Place::Playlists => vec![
                        Column::new("Playlist", 0),
                        count("", 58),
                        count(SOURCE_COLUMN, 58),
                    ],
                    _ => vec![
                        Column::new("Artist", 0),
                        count("Albums", 58),
                        count("Tracks", 58),
                    ],
                };
                let cols = columns.len();
                self.browser.list_mut(Pane::Artists).columns = columns;
                (self.artist, self.album) = (None, None);
                self.sort = None;
                // each list in the order it was last given
                let first = self
                    .kind()
                    .and_then(|kind| self.marks[kind as usize])
                    .filter(|(column, _)| *column < cols);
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
                let first = self.artist.as_ref().map(|(id, _)| *id);
                let source = self.source();
                let group = (row > 0).then(|| match (place, first) {
                    (Place::Genres, Some(genre)) => index.genre_albums(genre, "", row - 1, 1).ok(),
                    _ => index
                        .albums(source, first.filter(|_| self.by_artist()), "", row - 1, 1)
                        .ok(),
                });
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
    pub fn stamp(&self, beside: (i64, u64, Option<&Path>, &[PathBuf])) -> u64 {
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
    pub fn rows(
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
    pub fn pages(&self, index: &Index, roots: &[PathBuf], playing: Option<&Path>) -> Pages {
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
        let active = self.playing_info(index, playing);
        let playing_artists = std::cell::RefCell::new(Vec::new());
        let playing_albums = std::cell::RefCell::new(Vec::new());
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
                (_, Place::Genres) if artist.is_some() => {
                    index.genre_albums(artist.unwrap_or(0), "", from, own)
                }
                _ => index.albums(source, artist.filter(|_| place.by_artist()), "", from, own),
            };
            let found = found.unwrap_or_default();
            let mut rows: Vec<Vec<String>> = Vec::new();
            let all_shows = first == 0 && showing > 0;
            if all_shows {
                rows.push(all(pane, of));
            }
            let base = first + usize::from(all_shows);
            let (lent, held) = self.found.of(pane);
            let after = (from + found.len() + 1).saturating_sub(held);
            let lent: Vec<&(usize, alpaca_sources::Group)> =
                lent.iter().skip(after).take(most - found.len()).collect();
            if let Some(info) = active.as_ref() {
                let marked = info.matched_rows(pane, place, base, &found, &lent);
                match pane {
                    Pane::Artists => playing_artists.borrow_mut().extend(marked),
                    Pane::Albums => playing_albums.borrow_mut().extend(marked),
                    _ => {}
                }
            }
            rows.extend(found.iter().map(cells));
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
                let of = self.sources.iter().find(|shelf| shelf.key == *source);
                let of = of.map(|shelf| shelf.name.clone());
                vec![list.name.clone(), String::new(), of.unwrap_or_default()]
            });
            (first, rows.collect())
        } else if folders {
            groups(Pane::Artists, "folders", &|group| {
                vec![inside(&group.name, roots), some(group.tracks)]
            })
        } else if place == Place::Genres {
            groups(Pane::Artists, "genres", &|group| {
                let name = named(&group.name, "(no genre)");
                vec![name, some(group.tracks)]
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
        let plays = |track: &&Track| playing == Some(Path::new(&track.location));
        let rows = found.iter().zip(first..);
        let playing = rows.filter(|(track, _)| plays(track)).map(|(_, row)| row);
        Pages {
            artists,
            albums,
            ids: ids.into_inner(),
            lent: asks.into_inner(),
            tracks: (first, found.iter().map(|t| self.track_cells(t)).collect()),
            playing_artists: playing_artists.into_inner(),
            playing_albums: playing_albums.into_inner(),
            playing: playing.collect(),
            of: found
                .iter()
                .map(|track| (self.cover_of(track), track.location.clone()))
                .collect(),
        }
    }

    fn track_cells(&self, track: &Track) -> Vec<String> {
        self.cols
            .iter()
            .map(|col| match col {
                Col::Number => some(i64::from(track.track)),
                Col::Title => track.title.clone(),
                Col::Artist => track.artist.clone(),
                Col::Album => track.album.clone(),
                Col::Length => length(track.length_ms),
                Col::Year => some(i64::from(track.year)),
                Col::Plays => track.plays.to_string(),
                Col::Rating => format_stars(track.rating),
                Col::Source => self
                    .sources
                    .iter()
                    .find(|shelf| shelf.row == track.source)
                    .map(|shelf| shelf.name.clone())
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// Metadata of the currently active track, resolved from the index or `beyond`.
    fn playing_info(&self, index: &Index, playing: Option<&Path>) -> Option<PlayingInfo> {
        let path = playing?;
        let loc = path.to_string_lossy().into_owned();
        let track = index
            .at(std::slice::from_ref(&loc))
            .ok()
            .and_then(|mut found| found.pop())
            .or_else(|| {
                self.beyond
                    .iter()
                    .find(|t| Path::new(&t.location) == path)
                    .cloned()
            })?;
        let album_artist = if track.album_id != 0 {
            index
                .album_with_id(self.source(), track.album_id)
                .ok()
                .flatten()
                .map(|album| album.by)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let folder = Path::new(&track.location)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some(PlayingInfo {
            album_id: track.album_id,
            album: track.album,
            artist: track.artist,
            album_artist,
            genre: track.genre,
            folder,
        })
    }

    /// Resolves all tracks for an inline play (`play = true`) or enqueue (`play = false`)
    /// click on `row` of `pane` without disturbing the current selection when the index
    /// holds the tracks; for unindexed remote rows, selects the row and queues playback
    /// for [`Window::ready`].
    pub(crate) fn row_tracks(
        &mut self,
        index: &Index,
        pane: Pane,
        row: usize,
        play: bool,
    ) -> Vec<Track> {
        match pane {
            Pane::Albums if self.has_albums() => self.album_row_tracks(index, row, play),
            Pane::Artists => self.artist_row_tracks(index, row, play),
            _ => Vec::new(),
        }
    }

    fn queue_remote_row(
        &mut self,
        index: &Index,
        pane: Pane,
        row: usize,
        play: bool,
    ) -> Vec<Track> {
        self.browser.choose(pane, Some(row));
        self.picked(index, pane);
        (self.start, self.add) = (play, !play);
        Vec::new()
    }

    fn album_row_tracks(&mut self, index: &Index, row: usize, play: bool) -> Vec<Track> {
        if let Some(found) = self.found.at(Pane::Albums, row) {
            if self.found.album.as_ref() == Some(&found) && !self.asking {
                return self.tracks(index, 0, MOST);
            }
            return self.queue_remote_row(index, Pane::Albums, row, play);
        }
        let source = self.source();
        if row == 0 {
            let remote = self.found.artist.is_some() || self.artist_bare;
            let on_all = self.album.is_none() && self.found.album.is_none();
            if remote && on_all {
                if !self.asking {
                    return self.tracks(index, 0, MOST);
                }
                (self.start, self.add) = (play, !play);
                return Vec::new();
            }
            if remote {
                return self.queue_remote_row(index, Pane::Albums, 0, play);
            }
            let first = self.artist.as_ref().map(|(id, _)| *id);
            let place = self.place();
            let (scope, (sort, turned)) = place.tracks(place.narrowed(None, first));
            let view = View::of(scope)
                .sorted(sort, turned)
                .within(source)
                .searched(self.browser.field.text());
            let mut tracks = index.tracks(&view, 0, MOST).unwrap_or_default();
            if on_all {
                let rest = MOST.saturating_sub(tracks.len());
                tracks.extend(self.beyond.iter().take(rest).cloned());
            }
            return tracks;
        }
        let first = self.artist.as_ref().map(|(id, _)| *id);
        let place = self.place();
        let group = match (place, first) {
            (Place::Genres, Some(genre)) => index.genre_albums(genre, "", row - 1, 1).ok(),
            _ => index
                .albums(source, first.filter(|_| place.by_artist()), "", row - 1, 1)
                .ok(),
        }
        .and_then(|mut found| found.pop());
        let Some(group) = group else {
            return Vec::new();
        };
        let scope = place.narrowed(Some(group.id), first);
        let view = View::of(scope).within(source);
        index.tracks(&view, 0, MOST).unwrap_or_default()
    }

    fn artist_row_tracks(&mut self, index: &Index, row: usize, play: bool) -> Vec<Track> {
        let place = self.place();
        if place == Place::Playlists {
            if row >= self.lists.len() {
                return Vec::new();
            }
            if self.list == Some(row) && !self.asking && !self.beyond.is_empty() {
                return self.tracks(index, 0, MOST);
            }
            return self.queue_remote_row(index, Pane::Artists, row, play);
        }
        if let Some(found) = self.found.at(Pane::Artists, row) {
            if self.found.artist.as_ref() == Some(&found)
                && self.found.album.is_none()
                && !self.asking
            {
                return self.tracks(index, 0, MOST);
            }
            return self.queue_remote_row(index, Pane::Artists, row, play);
        }
        let source = self.source();
        if row == 0 {
            let (scope, (sort, turned)) = place.tracks(Scope::All);
            let view = View::of(scope)
                .sorted(sort, turned)
                .within(source)
                .searched(self.browser.field.text());
            return index.tracks(&view, 0, MOST).unwrap_or_default();
        }
        let found = match place {
            Place::Folders => index.folders("", row - 1, 1).ok(),
            Place::Genres => index.genres(row - 1, 1).ok(),
            _ => index.artists(source, "", row - 1, 1).ok(),
        };
        let Some(group) = found.and_then(|mut v| v.pop()) else {
            return Vec::new();
        };
        if group.tracks == 0 && self.by_artist() {
            let picked = self.artist.as_ref().map(|(id, _)| *id) == Some(group.id);
            if picked && self.album.is_none() && !self.asking {
                return self.tracks(index, 0, MOST);
            }
            return self.queue_remote_row(index, Pane::Artists, row, play);
        }
        let scope = place.narrowed(None, Some(group.id));
        let view = View::of(scope).within(source);
        index.tracks(&view, 0, MOST).unwrap_or_default()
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

    /// Scrolls the tracks pane to bring `playing` into sight when it appears in the
    /// current tracks list (desktop grouped views). Returns true when scrolled.
    pub fn reveal_track(&mut self, index: &Index, playing: &Path) -> bool {
        if self.browser.compact() {
            return false;
        }
        let Some(target) = playing.to_str() else {
            return false;
        };
        let mut offset = 0;
        let limit = self.indexed.min(MOST);
        let view = self.view();
        while offset < limit {
            let chunk = (limit - offset).min(512);
            let Ok(page) = index.tracks(&view, offset, chunk) else {
                break;
            };
            if page.is_empty() {
                break;
            }
            if let Some(pos) = page.iter().position(|t| t.location == target) {
                return self.browser.reveal(Pane::Tracks, offset + pos);
            }
            offset += page.len();
        }
        if let Some(pos) = self.beyond.iter().position(|t| t.location == target) {
            return self.browser.reveal(Pane::Tracks, self.indexed + pos);
        }
        false
    }

    /// What is to play: the tracks picked, or with none picked every track the window
    /// shows; a few thousand at most.
    pub fn chosen(&self, index: &Index) -> Vec<Track> {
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
    pub fn list_from(&self, index: &Index) -> Option<(Vec<Track>, usize)> {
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

/// Formats a `0..=100` listener rating as `★` stars (`""` when unrated).
fn format_stars(rating: u8) -> String {
    let stars = ((u16::from(rating.min(100)) + 10) / 20).min(5) as usize;
    if stars == 0 {
        String::new()
    } else {
        "★".repeat(stars)
    }
}

/// Resolved metadata of the currently playing track for matching artist and album rows.
struct PlayingInfo {
    album_id: i64,
    album: String,
    artist: String,
    album_artist: String,
    genre: String,
    folder: String,
}

impl PlayingInfo {
    fn matched_rows(
        &self,
        pane: Pane,
        place: Place,
        base: usize,
        found: &[Group],
        lent: &[&(usize, alpaca_sources::Group)],
    ) -> Vec<usize> {
        let mut out = Vec::new();
        for (offset, group) in found.iter().enumerate() {
            if self.matches_group(pane, place, group) {
                out.push(base + offset);
            }
        }
        let lent_base = base + found.len();
        for (offset, (_, group)) in lent.iter().enumerate() {
            if self.matches_remote(pane, place, group) {
                out.push(lent_base + offset);
            }
        }
        out
    }

    fn matches_group(&self, pane: Pane, place: Place, group: &Group) -> bool {
        match (pane, place) {
            (Pane::Albums, _) if place.has_albums() => {
                if self.album_id != 0 {
                    group.id == self.album_id
                } else {
                    !self.album.is_empty() && group.name.eq_ignore_ascii_case(&self.album)
                }
            }
            (Pane::Artists, Place::Folders) => !self.folder.is_empty() && group.name == self.folder,
            (Pane::Artists, Place::Genres) => group.name == self.genre,
            (Pane::Artists, Place::Audio | Place::Artists | Place::Source(_)) => {
                if self.album_artist.is_empty() && self.artist.is_empty() {
                    group.name.is_empty()
                } else {
                    (!self.album_artist.is_empty()
                        && group.name.eq_ignore_ascii_case(&self.album_artist))
                        || (!self.artist.is_empty()
                            && group.name.eq_ignore_ascii_case(&self.artist))
                }
            }
            _ => false,
        }
    }

    fn matches_remote(&self, pane: Pane, place: Place, group: &alpaca_sources::Group) -> bool {
        match (pane, place) {
            (Pane::Albums, _) if place.has_albums() => {
                !self.album.is_empty() && group.name.eq_ignore_ascii_case(&self.album)
            }
            (Pane::Artists, Place::Audio | Place::Artists | Place::Source(_)) => {
                (!self.album_artist.is_empty()
                    && group.name.eq_ignore_ascii_case(&self.album_artist))
                    || (!self.artist.is_empty() && group.name.eq_ignore_ascii_case(&self.artist))
            }
            _ => false,
        }
    }
}
