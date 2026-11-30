// SPDX-License-Identifier: GPL-3.0-or-later

//! The window the library is browsed in ([`alpaca_ui::browser`]): what its lists hold, what
//! a press and a key in it lead to, and its pixels for a shell, which shows it with the
//! skin's windows ([`App::windows`]).
//!
//! The lists hold nothing: the window keeps which artist and which album are picked, and
//! every drawing asks the index for the rows that show.

use std::path::{Path, PathBuf};
use std::time::Instant;

use alpaca_library::{Group, Index, Scope, Sort, Track, View, FILES};
use alpaca_skin as skin;
use alpaca_ui::browser::{Browser, Narrow, Outcome, Pane, Rows};
use alpaca_ui::list::{Column, PICTURE};
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::{Canvas, Rect};

use crate::screens::Area;
use crate::{App, Ask, Request};

/// The id of the library's window among the windows a shell shows.
pub const LIBRARY_WINDOW: u32 = 0x8000_0005;

/// The most tracks a search may find for the artists and the albums to be narrowed to
/// them: a search that finds more leaves those lists whole.
const NARROWED_BY: usize = 2000;
/// The most tracks that play or join the playlist in one go.
const MOST: usize = 5000;
/// A place down the side: a way to look at the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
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
}

/// The places, in the order the side list has them, each with its name.
const PLACES: [(Place, &str); 7] = [
    (Place::Audio, "Audio"),
    (Place::Folders, "Folders"),
    (Place::Genres, "Genres"),
    (Place::Added, "Recently Added"),
    (Place::MostPlayed, "Most Played"),
    (Place::LastPlayed, "Recently Played"),
    (Place::Unplayed, "Never Played"),
];
/// What the button says that adds a folder to those of the library.
const ADD_FOLDER: &str = "Add Folder…";
/// What the listener's files are called among the sources.
const FILES_NAME: &str = "Files";
/// The title of the column that says which source a track is of.
const SOURCE_COLUMN: &str = "Source";
/// The setting that keeps where the window is and how large: left, top, width, height.
const FRAME: &str = "library.frame";

/// The window as the app shows it.
pub(crate) struct Window {
    pub(super) browser: Browser,
    /// Its top left corner on the desktop, in points.
    pub(super) at: (i32, i32),
    pub(super) canvas: Canvas,
    shapes: Vec<Shape>,
    generation: u64,
    changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    pub(super) grab: Option<(i32, i32)>,
    /// Whether the mouse went down in it and is still down.
    pub(super) pressed: bool,
    /// Whether the keys go to it.
    pub(super) focused: bool,
    /// What is picked in the first list to narrow by, an artist or a folder, by its id in
    /// the index and its name; and the album picked.
    artist: Option<(i64, String)>,
    album: Option<i64>,
    /// The sources, each by its row in the index and its name: the files first, then the
    /// music sources in their order. Empty while the files are all the library has.
    sources: Vec<(i64, String)>,
    /// The index's generation the lists were last counted at; less than 0 for never.
    seen: i64,
    /// The track last pressed, and when.
    pub(super) last_track: Option<(usize, Instant)>,
    /// What is left of the wheel's turns, short of a row.
    pub(super) wheel: f32,
}

/// The rows of the lists that show, as last asked of the index.
#[derive(Default)]
struct Pages {
    artists: (usize, Vec<Vec<String>>),
    albums: (usize, Vec<Vec<String>>),
    /// The ids of the albums that show, row for row; `None` for the row of all of them.
    ids: Vec<Option<i64>>,
    tracks: (usize, Vec<Vec<String>>),
}

/// What the row `row` down the side is called: a place, or after those one of `sources`.
fn place_name(sources: &[(i64, String)], row: usize) -> &str {
    let source = row.checked_sub(PLACES.len());
    let source = source.and_then(|at| sources.get(at));
    match (PLACES.get(row), source) {
        (Some((_, name)), _) => name,
        (None, Some((_, name))) => name,
        (None, None) => "",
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
    fn new(browser: Browser, at: (i32, i32)) -> Window {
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
            sources: Vec::new(),
            seen: -1,
            last_track: None,
            wheel: 0.0,
        }
    }

    /// The place picked down the side: the sources come after the others.
    fn place(&self) -> Place {
        let row = self.browser.list(Pane::Side).chosen().unwrap_or(0);
        let source = row.checked_sub(PLACES.len());
        let source = source.and_then(|at| self.sources.get(at));
        match (PLACES.get(row), source) {
            (Some((place, _)), _) => *place,
            (None, Some((source, _))) => Place::Source(*source),
            (None, None) => Place::Audio,
        }
    }

    /// The one source the lists are of; `None` for all the music as one.
    fn source(&self) -> Option<i64> {
        match self.place() {
            Place::Source(source) => Some(source),
            _ => None,
        }
    }

    /// Whether the place picked has artists and albums to narrow its tracks by.
    fn by_artist(&self) -> bool {
        matches!(self.place(), Place::Audio | Place::Source(_))
    }

    /// The sources as the index has them now: a row each down the side, and a column
    /// that says which a track is of. With no music source there is neither.
    fn sources(&mut self, index: &Index) {
        let catalogs = index.catalogs().unwrap_or_default();
        let picked = self.place();
        self.sources.clear();
        if !catalogs.is_empty() {
            self.sources.push((FILES, FILES_NAME.to_string()));
        }
        self.sources
            .extend(catalogs.into_iter().map(|c| (c.id, c.name)));
        let side = self.browser.list_mut(Pane::Side);
        side.set_count(PLACES.len() + self.sources.len());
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
    fn view(&self) -> View {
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
    fn count(&mut self, index: &Index, from: Pane) {
        let place = self.place();
        if from == Pane::Side {
            let first = match place {
                Place::Audio | Place::Source(_) => {
                    index.artist_count(self.source(), "").unwrap_or(0) + 1
                }
                Place::Folders => index.folder_count("").unwrap_or(0) + 1,
                Place::Genres => index.genre_count().unwrap_or(0) + 1,
                _ => 0,
            };
            self.browser.list_mut(Pane::Artists).reset(first);
        }
        if matches!(from, Pane::Side | Pane::Artists) {
            let artist = self.artist.as_ref().map(|(id, _)| *id);
            let albums = match place {
                Place::Audio | Place::Source(_) => {
                    index.album_count(self.source(), artist, "").unwrap_or(0) + 1
                }
                _ => 0,
            };
            self.browser.list_mut(Pane::Albums).reset(albums);
        }
        let tracks = index.count(&self.view()).unwrap_or(0);
        self.browser.list_mut(Pane::Tracks).reset(tracks);
    }

    /// A row of a list was picked: the lists after it are of what it names.
    fn picked(&mut self, index: &Index, pane: Pane) {
        let row = self.browser.list(pane).chosen().unwrap_or(0);
        let place = self.place();
        match pane {
            Pane::Side => {
                self.browser.panes = match place {
                    Place::Audio | Place::Source(_) => Narrow::Two,
                    Place::Folders | Place::Genres => Narrow::One,
                    _ => Narrow::None,
                };
                let first = &mut self.browser.list_mut(Pane::Artists).columns;
                let (name, count) = match place {
                    Place::Folders => ("Folder", ""),
                    Place::Genres => ("Genre", ""),
                    _ => ("Artist", "Albums"),
                };
                first[0].title = name.to_string();
                first[1].title = count.to_string();
                (self.artist, self.album) = (None, None);
                self.browser.list_mut(Pane::Tracks).sorted = None;
                self.narrow(index);
            }
            Pane::Artists => {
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
                let artist = self.artist.as_ref().map(|(id, _)| *id);
                let source = self.source();
                let group = (row > 0).then(|| index.albums(source, artist, "", row - 1, 1).ok());
                self.album = group
                    .flatten()
                    .and_then(|mut found| found.pop())
                    .map(|g| g.id);
            }
            Pane::Tracks => return,
        }
        self.count(index, pane);
    }

    /// Narrows the artists and the albums to what the search finds, in the place that has
    /// them; anywhere else they are whole.
    fn narrow(&self, index: &Index) {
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
    fn searched(&mut self, index: &Index) {
        if self.by_artist() {
            self.narrow(index);
            (self.artist, self.album) = (None, None);
            self.count(index, Pane::Side);
        } else {
            self.count(index, Pane::Tracks);
        }
    }

    /// The index was put in order again since the lists were counted: ids are other ones
    /// now. The artist picked among all the music is found again by name; an album or a
    /// folder is not kept, nor an artist of one source.
    fn refresh(&mut self, index: &Index) {
        let generation = index.generation().unwrap_or(0);
        if generation == self.seen {
            return;
        }
        self.seen = generation;
        self.sources(index);
        let picked = self.artist.take().filter(|_| self.place() == Place::Audio);
        let again = picked.and_then(|(_, name)| {
            let found = index.artists(None, &name, 0, 20).ok()?;
            found.into_iter().find(|group| group.name == name)
        });
        self.album = None;
        self.narrow(index);
        self.count(index, Pane::Side);
        if let Some(group) = again {
            // artists are numbered in the list's order, after the row for all of them
            self.browser.choose(Pane::Artists, Some(group.id as usize));
            self.artist = Some((group.id, group.name));
            self.count(index, Pane::Artists);
        }
    }

    /// The rows that show, asked of the index. `roots` are the folders the listener
    /// picked: a folder shows by its path from the one it lies in.
    fn pages(&self, index: &Index, roots: &[PathBuf]) -> Pages {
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
            let found = match (pane, place) {
                (Pane::Artists, Place::Folders) => index.folders("", from, most),
                (Pane::Artists, Place::Genres) => index.genres(from, most),
                (Pane::Artists, _) => index.artists(source, "", from, most),
                _ => index.albums(source, artist, "", from, most),
            };
            let found = found.unwrap_or_default();
            let mut rows: Vec<Vec<String>> = Vec::new();
            let all_shows = first == 0 && showing > 0;
            if all_shows {
                rows.push(all(pane, of));
            }
            rows.extend(found.iter().map(cells));
            if pane == Pane::Albums {
                let mut ids = ids.borrow_mut();
                ids.extend(all_shows.then_some(None));
                ids.extend(found.iter().map(|group| Some(group.id)));
            }
            (first, rows)
        };
        let artists = if folders {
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
        let found = index
            .tracks(&self.view(), first, showing)
            .unwrap_or_default();
        let cells = |track: &Track| {
            let of = self.sources.iter().find(|(row, _)| *row == track.source);
            vec![
                some(i64::from(track.track)),
                track.title.clone(),
                track.artist.clone(),
                track.album.clone(),
                length(track.length_ms),
                some(i64::from(track.year)),
                some(i64::from(track.plays)),
                of.map(|(_, name)| name.clone()).unwrap_or_default(),
            ]
        };
        Pages {
            artists,
            albums,
            ids: ids.into_inner(),
            tracks: (first, found.iter().map(cells).collect()),
        }
    }

    /// What is to play: the tracks picked, or with none picked every track the window
    /// shows; a few thousand at most.
    fn chosen(&self, index: &Index) -> Vec<Track> {
        let view = self.view();
        let picked = self.browser.list(Pane::Tracks).picked();
        let all = [(0, MOST - 1)];
        let stretches = if picked.is_empty() { &all[..] } else { picked };
        let mut files = Vec::new();
        for (first, last) in stretches {
            let most = (last - first + 1).min(MOST - files.len());
            let tracks = index.tracks(&view, *first, most).unwrap_or_default();
            files.extend(tracks);
        }
        files
    }

    /// The list to play for the one track picked, and that track's place in it: every
    /// track the window shows, or of a longer list the few thousand from the track on.
    /// `None` unless one track is picked.
    fn list_from(&self, index: &Index) -> Option<(Vec<Track>, usize)> {
        let list = self.browser.list(Pane::Tracks);
        let [(row, last)] = list.picked() else {
            return None;
        };
        if row != last {
            return None;
        }
        let first = if list.count() > MOST { *row } else { 0 };
        let tracks = index.tracks(&self.view(), first, MOST).ok()?;
        Some((tracks, row - first))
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

/// A page's row at `row` of its list; empty cells for a row the page does not hold.
fn cells(page: &(usize, Vec<Vec<String>>), row: usize) -> Vec<String> {
    let at = row.checked_sub(page.0).and_then(|at| page.1.get(at));
    at.cloned().unwrap_or_default()
}

impl App {
    /// Whether the library's window is open.
    pub fn library_shown(&self) -> bool {
        self.library.window.is_some()
    }

    /// Opens the library's window, or closes it. Where it was and how large is kept.
    pub fn show_library(&mut self, show: bool) {
        if show == self.library_shown() {
            if show {
                self.focus(LIBRARY_WINDOW);
            }
            return;
        }
        self.library.moved = true;
        if !show {
            self.keep_library_frame();
            self.library.window = None;
            return;
        }
        let columns = vec![
            Column::new("#", 40).right(),
            Column::new("Title", 0),
            Column::new("Artist", 0),
            Column::new("Album", 0),
            Column::new("Length", 62).right(),
            Column::new("Year", 54).right(),
            Column::new("Plays", 54).right(),
        ];
        let mut browser = Browser::new("Library", columns, self.palette());
        browser.placeholder = "Search".into();
        browser.list_mut(Pane::Side).reset(PLACES.len());
        browser.list_mut(Pane::Albums).set_pictured(true);
        browser.choose(Pane::Side, Some(0));
        // where it was left, or in the middle of the screen the main window is on
        let kept: Vec<i32> = self
            .settings
            .get(FRAME)
            .map(|kept| {
                kept.split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        let view = self.view;
        let at = if let [x, y, w, h] = kept[..] {
            browser.set_size(w, h);
            (x, y)
        } else {
            let (w, h) = browser.size();
            (
                view.x + (view.w - w).max(0) / 2,
                view.y + (view.h - h).max(0) / 3,
            )
        };
        self.library.window = Some(Window::new(browser, at));
        self.focus(LIBRARY_WINDOW);
        // what is new in the folders shows without being asked for
        if !self.library_scanning() && self.library.done == alpaca_library::scan::Done::default() {
            self.scan_library();
        }
    }

    /// Writes down where the window is and how large, for the next time it opens.
    pub(crate) fn keep_library_frame(&mut self) {
        if let Some(window) = self.library.window.as_ref() {
            let (w, h) = window.browser.size();
            let kept = format!("{},{},{w},{h}", window.at.0, window.at.1);
            self.settings.set(FRAME, Some(&kept));
        }
    }

    /// Does what the mouse or a key in the window asked for.
    pub(super) fn library_did(&mut self, outcome: Outcome) {
        let (Some(mut window), index) = (self.library.window.take(), self.library.index.take())
        else {
            return;
        };
        let (mut tracks, mut from) = (Vec::new(), 0);
        if let Some(index) = index.as_ref() {
            match outcome {
                Outcome::Picked(pane) => window.picked(index, pane),
                Outcome::Typed => window.searched(index),
                // the tracks come in another order
                Outcome::Sorted => window.count(index, Pane::Tracks),
                Outcome::Play | Outcome::Enqueue => tracks = window.chosen(index),
                // one track: the list it is in, from it on; else as the button
                Outcome::Start => match window.list_from(index) {
                    Some(list) => (tracks, from) = list,
                    None => tracks = window.chosen(index),
                },
                _ => {}
            }
        }
        (self.library.window, self.library.index) = (Some(window), index);
        match outcome {
            Outcome::Close => self.show_library(false),
            Outcome::Extra => self.request(Request::Ask(Ask::LibraryFolders)),
            Outcome::Play | Outcome::Start if !tracks.is_empty() => {
                self.play_library(&tracks, Some(from));
            }
            Outcome::Enqueue if !tracks.is_empty() => self.play_library(&tracks, None),
            _ => {}
        }
    }

    /// Draws the window again where it changed, and follows the scan. Says what changed,
    /// as [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(crate) fn step_library(&mut self) -> u32 {
        self.follow_scan();
        self.count_play();
        let mut flags = 0;
        if std::mem::take(&mut self.library.moved) {
            flags |= skin::MOVED;
        }
        if self.library.window.is_none() {
            return flags;
        }
        self.library_index();
        let says = self.library_says();
        let (Some(mut window), index) = (self.library.window.take(), self.library.index.take())
        else {
            return flags;
        };
        window.browser.palette = self.palette();
        window.browser.status = says;
        // folders are added where the files are looked at, and while there is nothing
        let files = matches!(window.place(), Place::Folders | Place::Source(FILES));
        let offered = files || !self.library_has_music();
        window.browser.extra = offered.then(|| ADD_FOLDER.to_string());
        let roots = self.library_folders();
        let scale = self.panel_look.scale;
        let mut covers = std::mem::take(&mut self.library.covers);
        let pages = match index.as_ref() {
            Some(index) => {
                window.refresh(index);
                let pages = window.pages(index, &roots);
                // the covers of the albums in sight, asked for where they are not known yet
                let side = (PICTURE as f32 * scale).round() as i32;
                covers.fresh(index.generation().unwrap_or(0), side);
                covers.take();
                for album in pages.ids.iter().flatten() {
                    if covers.asked(*album) {
                        continue;
                    }
                    let first = index.tracks(&View::of(Scope::Album(*album)), 0, 1);
                    if let Some(track) = first.ok().and_then(|mut found| found.pop()) {
                        covers.ask(*album, PathBuf::from(track.location));
                    }
                }
                pages
            }
            None => Pages::default(),
        };
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (w, h) = window.browser.pixels(scale);
        let sources = &window.sources;
        let rows = Rows {
            side: &|row| vec![place_name(sources, row).to_string()],
            artists: &|row| cells(&pages.artists, row),
            albums: &|row| cells(&pages.albums, row),
            tracks: &|row| cells(&pages.tracks, row),
            covers: &|row| {
                let at = row.checked_sub(pages.albums.0)?;
                covers.of((*pages.ids.get(at)?)?)
            },
        };
        let shapes = window.browser.draw(&mut fonts, active, scale, &rows);
        let whole = window.canvas.w != w || window.canvas.h != h || window.generation == 0;
        if whole {
            window.canvas = Canvas::new(w, h);
            flags |= skin::MOVED;
        }
        let part = if whole {
            None
        } else {
            damage(&window.shapes, &shapes)
        };
        let all = Rect::new(0, 0, w, h);
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => None,
            Some(part) => Some(part.cut_to(&all)),
            None => Some(all),
        };
        if let Some(changed) = changed {
            draw(&mut window.canvas, &mut fonts, &shapes, Some(changed));
            window.shapes = shapes;
            window.generation += 1;
            window.changed = changed;
            flags |= skin::DRAWN;
        }
        self.ui_fonts = Some(fonts);
        (self.library.window, self.library.index) = (Some(window), index);
        self.library.covers = covers;
        flags
    }

    /// The line at the window's bottom: how many tracks it shows, and what the scan does.
    fn library_says(&self) -> String {
        let Some(window) = self.library.window.as_ref() else {
            return String::new();
        };
        if self.library.index.is_none() {
            return "The library has no place to keep its index".into();
        }
        if !self.library_has_music() {
            return "No music yet".into();
        }
        let list = window.browser.list(Pane::Tracks);
        let tracks = match list.picked_count() {
            0 | 1 => list.count().to_string(),
            picked => format!("{picked} picked of {}", list.count()),
        };
        let scan = if self.library_scanning() || !self.library.failed.is_empty() {
            format!("  ·  {}", self.scan_says())
        } else {
            String::new()
        };
        format!("{tracks} tracks{scan}")
    }

    /// The window for the shell: its id, its frame, its pixels.
    pub(crate) fn library_view(&self) -> Option<crate::View<'_>> {
        let window = self.library.window.as_ref().filter(|w| w.generation > 0)?;
        let look = self.panel_look;
        Some(crate::View {
            id: LIBRARY_WINDOW,
            frame: Area::new(
                window.at.0,
                window.at.1,
                look.points(window.canvas.w),
                look.points(window.canvas.h),
            ),
            w: window.canvas.w,
            h: window.canvas.h,
            pixels: &window.canvas.pixels,
            generation: window.generation,
            changed: window.changed,
            shadow: true,
            opacity: 100,
            passive: false,
        })
    }
}
