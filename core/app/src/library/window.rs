// SPDX-License-Identifier: GPL-3.0-or-later

//! The window the library is browsed in ([`alpaca_ui::browser`]): what its lists hold, what
//! a press and a key in it lead to, and its pixels for a shell, which shows it with the
//! skin's windows ([`App::windows`]).
//!
//! The lists hold nothing: the window keeps which artist and which album are picked, and
//! every drawing asks the index for the rows that show.

use std::time::{Duration, Instant};

use alpaca_library::{Group, Index, Scope, Sort, Track, View};
use alpaca_skin as skin;
use alpaca_ui::browser::{Browser, Outcome, Pane, Rows, Spot};
use alpaca_ui::list::{Column, Hit};
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::{Canvas, Rect};

use crate::screens::Area;
use crate::App;

/// The id of the library's window among the windows a shell shows.
pub const LIBRARY_WINDOW: u32 = 0x8000_0005;

/// How soon a second press on a track follows the first to count as a double click.
const TWICE: Duration = Duration::from_millis(500);
/// How many rows the wheel moves a list a notch, and the points of a trackpad that are a
/// row.
const ROWS_A_NOTCH: f32 = 3.0;
const POINTS_A_ROW: f32 = 22.0;
/// The most tracks that play or join the playlist in one go.
const MOST: usize = 5000;
/// The places down the side: all the music with artists and albums to narrow it by, and
/// the tracks by when they joined the library, the newest first.
const PLACES: [&str; 2] = ["Audio", "Recently Added"];
/// The setting that keeps where the window is and how large: left, top, width, height.
const FRAME: &str = "library.frame";

/// The window as the app shows it.
pub(crate) struct Window {
    browser: Browser,
    /// Its top left corner on the desktop, in points.
    at: (i32, i32),
    canvas: Canvas,
    shapes: Vec<Shape>,
    generation: u64,
    changed: Rect,
    /// While it is dragged by its title: where in it the mouse took hold, in points.
    grab: Option<(i32, i32)>,
    /// Whether the mouse went down in it and is still down.
    pressed: bool,
    /// Whether the keys go to it.
    focused: bool,
    /// The artist and the album picked, each by its id in the index and its name.
    artist: Option<(i64, String)>,
    album: Option<i64>,
    /// The index's generation the lists were last counted at; less than 0 for never.
    seen: i64,
    /// The track last pressed, and when.
    last_track: Option<(usize, Instant)>,
    /// What is left of the wheel's turns, short of a row.
    wheel: f32,
}

/// The rows of the lists that show, as last asked of the index.
#[derive(Default)]
struct Pages {
    artists: (usize, Vec<Vec<String>>),
    albums: (usize, Vec<Vec<String>>),
    tracks: (usize, Vec<Vec<String>>),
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
            seen: -1,
            last_track: None,
            wheel: 0.0,
        }
    }

    /// Whether the place picked down the side has the artists and the albums.
    fn narrowed(&self) -> bool {
        self.browser.list(Pane::Side).chosen().unwrap_or(0) == 0
    }

    /// The tracks the window shows: of the album or the artist picked, or all, searched
    /// for what the field holds, in the order a column's title asked for.
    fn view(&self) -> View {
        if !self.narrowed() {
            let view = View::of(Scope::All).sorted(Sort::Added, true);
            return view.searched(self.browser.field.text());
        }
        let scope = match (self.album, &self.artist) {
            (Some(album), _) => Scope::Album(album),
            (None, Some((artist, _))) => Scope::Artist(*artist),
            (None, None) => Scope::All,
        };
        // the number, the artist and the album are the library's own order
        let (sort, turned) = match self.browser.list(Pane::Tracks).sorted {
            Some((1, turned)) => (Sort::Title, turned),
            Some((4, turned)) => (Sort::Length, turned),
            Some((5, turned)) => (Sort::Year, turned),
            Some((_, turned)) => (Sort::Library, turned),
            None => (Sort::Library, false),
        };
        let view = View::of(scope).sorted(sort, turned);
        view.searched(self.browser.field.text())
    }

    /// Counts the lists again from `from` on: a pick in one list changes those after it.
    fn count(&mut self, index: &Index, from: Pane) {
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        if from == Pane::Side {
            let artists = index.artist_count("").unwrap_or(0);
            self.browser.list_mut(Pane::Artists).reset(artists + 1);
        }
        if matches!(from, Pane::Side | Pane::Artists) {
            let albums = index.album_count(artist, "").unwrap_or(0);
            self.browser.list_mut(Pane::Albums).reset(albums + 1);
        }
        let tracks = index.count(&self.view()).unwrap_or(0);
        self.browser.list_mut(Pane::Tracks).reset(tracks);
    }

    /// A row of a list was picked: the lists after it are of what it names.
    fn picked(&mut self, index: &Index, pane: Pane) {
        let row = self.browser.list(pane).chosen().unwrap_or(0);
        match pane {
            Pane::Side => {
                self.browser.panes = self.narrowed();
                (self.artist, self.album) = (None, None);
                self.browser.list_mut(Pane::Tracks).sorted = None;
            }
            Pane::Artists => {
                let group = (row > 0)
                    .then(|| index.artists("", row - 1, 1).ok())
                    .flatten();
                let group = group.and_then(|mut found| found.pop());
                self.artist = group.map(|group| (group.id, group.name));
                self.album = None;
            }
            Pane::Albums => {
                let artist = self.artist.as_ref().map(|(id, _)| *id);
                let group = (row > 0).then(|| index.albums(artist, "", row - 1, 1).ok());
                self.album = group
                    .flatten()
                    .and_then(|mut found| found.pop())
                    .map(|g| g.id);
            }
            Pane::Tracks => return,
        }
        self.count(index, pane);
    }

    /// The index was put in order again since the lists were counted: ids are other ones
    /// now. The artist picked is found again by name; the album is not kept.
    fn refresh(&mut self, index: &Index) {
        let generation = index.generation().unwrap_or(0);
        if generation == self.seen {
            return;
        }
        self.seen = generation;
        let again = self.artist.take().and_then(|(_, name)| {
            let found = index.artists(&name, 0, 20).ok()?;
            found.into_iter().find(|group| group.name == name)
        });
        self.album = None;
        self.count(index, Pane::Side);
        if let Some(group) = again {
            // artists are numbered in the list's order, after the row for all of them
            self.browser.choose(Pane::Artists, Some(group.id as usize));
            self.artist = Some((group.id, group.name));
            self.count(index, Pane::Artists);
        }
    }

    /// The rows that show, asked of the index.
    fn pages(&self, index: &Index) -> Pages {
        let artist = self.artist.as_ref().map(|(id, _)| *id);
        let all = |list: Pane, of: &str| {
            let count = self.browser.list(list).count().saturating_sub(1);
            vec![format!("All ({count} {of})"), String::new(), String::new()]
        };
        let groups = |pane: Pane, of: &str, cells: &dyn Fn(&Group) -> Vec<String>| {
            let (first, showing) = self.browser.shown(pane);
            // the first row stands for all of them; the index's rows start after it
            let from = first.saturating_sub(1);
            let most = showing.saturating_sub(usize::from(first == 0));
            let found = match pane {
                Pane::Artists => index.artists("", from, most),
                _ => index.albums(artist, "", from, most),
            };
            let mut rows: Vec<Vec<String>> = Vec::new();
            if first == 0 && showing > 0 {
                rows.push(all(pane, of));
            }
            rows.extend(found.unwrap_or_default().iter().map(cells));
            (first, rows)
        };
        let artists = groups(Pane::Artists, "artists", &|group| {
            let name = named(&group.name, "(no artist)");
            vec![name, some(group.albums), some(group.tracks)]
        });
        let albums = groups(Pane::Albums, "albums", &|group| {
            let name = named(&group.name, "(no album)");
            vec![name, some(i64::from(group.year)), some(group.tracks)]
        });
        let (first, showing) = self.browser.shown(Pane::Tracks);
        let found = index
            .tracks(&self.view(), first, showing)
            .unwrap_or_default();
        let cells = |track: &Track| {
            vec![
                some(i64::from(track.track)),
                track.title.clone(),
                track.artist.clone(),
                track.album.clone(),
                length(track.length_ms),
                some(i64::from(track.year)),
            ]
        };
        Pages {
            artists,
            albums,
            tracks: (first, found.iter().map(cells).collect()),
        }
    }

    /// The files of what is to play: the track chosen, or with none chosen every track
    /// the window shows, up to a few thousand.
    fn files(&self, index: &Index) -> Vec<String> {
        let (from, most) = match self.browser.list(Pane::Tracks).chosen() {
            Some(row) => (row, 1),
            None => (0, MOST),
        };
        let tracks = index.tracks(&self.view(), from, most).unwrap_or_default();
        tracks.into_iter().map(|track| track.location).collect()
    }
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
        ];
        let mut browser = Browser::new("Library", columns, self.palette());
        browser.placeholder = "Search".into();
        browser.list_mut(Pane::Side).reset(PLACES.len());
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
    fn library_did(&mut self, outcome: Outcome) {
        let (Some(mut window), index) = (self.library.window.take(), self.library.index.take())
        else {
            return;
        };
        let mut files = Vec::new();
        if let Some(index) = index.as_ref() {
            match outcome {
                Outcome::Picked(pane) => window.picked(index, pane),
                // the tracks are other ones, or in another order
                Outcome::Typed | Outcome::Sorted => window.count(index, Pane::Tracks),
                Outcome::Play | Outcome::Enqueue => files = window.files(index),
                _ => {}
            }
        }
        (self.library.window, self.library.index) = (Some(window), index);
        match outcome {
            Outcome::Close => self.show_library(false),
            Outcome::Play if !files.is_empty() => self.play(&files),
            Outcome::Enqueue if !files.is_empty() => {
                self.add(&files);
            }
            _ => {}
        }
    }

    /// Draws the window again where it changed, and follows the scan. Says what changed,
    /// as [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(crate) fn step_library(&mut self) -> u32 {
        self.follow_scan();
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
        let pages = match index.as_ref() {
            Some(index) => {
                window.refresh(index);
                window.pages(index)
            }
            None => Pages::default(),
        };
        let scale = self.panel_look.scale;
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (w, h) = window.browser.pixels(scale);
        let rows = Rows {
            side: &|row| vec![PLACES.get(row).copied().unwrap_or_default().to_string()],
            artists: &|row| cells(&pages.artists, row),
            albums: &|row| cells(&pages.albums, row),
            tracks: &|row| cells(&pages.tracks, row),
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
        if self.library_folders().is_empty() {
            return "No folders yet: add one in Preferences, under Library".into();
        }
        let tracks = window.browser.list(Pane::Tracks).count();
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

    // the mouse and the keys on the window; each says whether the window took it

    /// The point `x`, `y` of the viewport, in layout pixels, in the window's units; `None`
    /// when the window is not there.
    fn library_local(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let window = self.library.window.as_ref()?;
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let (w, h) = (look.points(window.canvas.w), look.points(window.canvas.h));
        let inside =
            x >= window.at.0 && x < window.at.0 + w && y >= window.at.1 && y < window.at.1 + h;
        inside.then(|| (look.units(x - window.at.0), look.units(y - window.at.1)))
    }

    /// Whether the window is at `x`, `y` on the viewport, in layout pixels.
    pub(crate) fn library_at(&self, x: i32, y: i32) -> bool {
        self.library_local(x, y).is_some()
    }

    /// The units of the window the mouse is at while it is held down in it, also outside.
    fn library_held(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let window = self
            .library
            .window
            .as_ref()
            .filter(|window| window.pressed)?;
        let (point, look) = (self.point(x, y), self.panel_look);
        Some((
            look.units(point.0 - window.at.0),
            look.units(point.1 - window.at.1),
        ))
    }

    pub(crate) fn library_down(&mut self, x: i32, y: i32) -> bool {
        let Some(local) = self.library_local(x, y) else {
            if let Some(window) = self.library.window.as_mut() {
                window.focused = false;
            }
            return false;
        };
        let point = self.point(x, y);
        let scale = self.panel_look.scale;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let mut outcome = Outcome::Nothing;
        if let Some(window) = self.library.window.as_mut() {
            window.pressed = true;
            if window.browser.spot(local.0, local.1) == Some(Spot::Title) {
                window.grab = Some((point.0 - window.at.0, point.1 - window.at.1));
            }
            outcome = window.browser.press(&mut fonts, local.0, local.1, scale);
        }
        self.ui_fonts = Some(fonts);
        self.focus(LIBRARY_WINDOW);
        self.library_did(outcome);
        true
    }

    pub(crate) fn library_move(&mut self, x: i32, y: i32) -> bool {
        let Some(local) = self.library_held(x, y) else {
            return false;
        };
        let point = self.point(x, y);
        let (look, view) = (self.panel_look, self.view);
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        if let Some(window) = self.library.window.as_mut() {
            if let Some((gx, gy)) = window.grab {
                // its top stays where a screen shows it
                let w = look.points(window.canvas.w);
                let at = (
                    (point.0 - gx).clamp(view.x + 40 - w, view.x + view.w - 40),
                    (point.1 - gy).clamp(view.y, view.y + view.h - 16),
                );
                self.library.moved |= at != window.at;
                window.at = at;
            } else {
                window
                    .browser
                    .drag(&mut fonts, local.0, local.1, look.scale);
            }
        }
        self.ui_fonts = Some(fonts);
        true
    }

    pub(crate) fn library_up(&mut self, x: i32, y: i32) -> bool {
        let Some(local) = self.library_held(x, y) else {
            return false;
        };
        let Some(window) = self.library.window.as_mut() else {
            return false;
        };
        window.pressed = false;
        window.grab = None;
        // a track pressed twice in a short while plays, as by a double click
        let track = match window.browser.spot(local.0, local.1) {
            Some(Spot::In(Pane::Tracks, Hit::Row(row))) => Some(row),
            _ => None,
        };
        let again = match (track, window.last_track) {
            (Some(row), Some((last, when))) => row == last && when.elapsed() <= TWICE,
            _ => false,
        };
        window.last_track = track.filter(|_| !again).map(|row| (row, Instant::now()));
        let outcome = window.browser.release(local.0, local.1, again);
        self.keep_library_frame();
        self.library_did(outcome);
        true
    }

    pub(crate) fn library_hover(&mut self, x: i32, y: i32) -> bool {
        let local = self.library_local(x, y);
        if let Some(window) = self.library.window.as_mut() {
            match local {
                Some((x, y)) => window.browser.hover(x, y),
                None => window.browser.leave(),
            };
        }
        local.is_some()
    }

    pub(crate) fn library_leave(&mut self) {
        if let Some(window) = self.library.window.as_mut() {
            window.browser.leave();
        }
    }

    /// The wheel turned over the window: the list under it moves. True when the window is
    /// under `at`.
    pub(crate) fn library_wheel(&mut self, at: (i32, i32), delta: f32, precise: bool) -> bool {
        let Some(local) = self.library_local(at.0, at.1) else {
            return false;
        };
        // up is towards a list's start
        let rows = if precise {
            -delta / POINTS_A_ROW
        } else {
            -delta * ROWS_A_NOTCH
        };
        if let Some(window) = self.library.window.as_mut() {
            window.wheel += rows;
            let whole = window.wheel.trunc();
            window.wheel -= whole;
            if whole != 0.0 {
                window.browser.wheel(local.0, local.1, whole as i32);
            }
        }
        true
    }

    /// The keys go to window `window` now: the library shows whether that is itself.
    pub(crate) fn library_focus(&mut self, window: u32) -> bool {
        if let Some(library) = self.library.window.as_mut() {
            library.focused = window == LIBRARY_WINDOW;
        }
        window == LIBRARY_WINDOW
    }

    /// A key pressed in window `window`. True when the window is the library, which takes
    /// every key while it has them.
    pub(crate) fn library_key(&mut self, window: u32, key: &str) -> bool {
        if window != LIBRARY_WINDOW {
            return false;
        }
        let pressed = self
            .library
            .window
            .as_mut()
            .map(|window| window.browser.key(key));
        self.library_did(pressed.unwrap_or(Outcome::Nothing));
        true
    }

    /// What is typed in the library's window, into its search. False when it is not open.
    pub(crate) fn library_typed(&mut self, text: &str) -> bool {
        let typed = self
            .library
            .window
            .as_mut()
            .map(|window| window.browser.typed(text));
        typed.map(|outcome| self.library_did(outcome)).is_some()
    }

    /// The text selected in the library's search, for a shell to copy.
    pub(crate) fn library_selected(&self) -> Option<String> {
        let window = self
            .library
            .window
            .as_ref()
            .filter(|window| window.focused)?;
        Some(window.browser.field.selected().to_string())
    }
}
