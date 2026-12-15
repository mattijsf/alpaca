// SPDX-License-Identifier: GPL-3.0-or-later

//! The library's window in the app: it opens and closes, a press or a key in it is acted
//! on, each step draws it again where it changed, and a shell gets its pixels to show
//! with the skin's windows ([`App::windows`]).

use alpaca_browse::{Art, Asked, Covers, Window, FRAME, OPEN, PLACE};
use alpaca_shelves::Place;
use alpaca_skin as skin;
use alpaca_ui::browser::{Browser, Outcome, Pane};

use super::art::Files;
use super::Put;
use crate::screens::Area;
use crate::{App, Ask, Request};

use super::LIBRARY_WINDOW;

/// How far from the screen's edges the window keeps when it opens, in points.
const MARGIN: i32 = 16;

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
            self.tell_switches();
            return;
        }
        let mut browser = Browser::new("Library", Vec::new(), self.palette());
        browser.placeholder = "Search".into();
        browser.list_mut(Pane::Albums).set_pictured(true);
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
        let (view, look) = (self.view, self.panel_look);
        // no larger than the screen shows it, its edges in reach: a smaller screen than
        // the one it was left on, or one whose taskbar takes part of it
        let fits = |browser: &mut Browser, (w, h): (i32, i32)| {
            let most = (
                look.units(view.w - 2 * MARGIN),
                look.units(view.h - 2 * MARGIN),
            );
            browser.set_size(w.min(most.0), h.min(most.1));
        };
        let at = if let [x, y, w, h] = kept[..] {
            fits(&mut browser, (w, h));
            // all of it where a screen shows it: the screen it was left on may be gone
            let (w, h) = browser.size();
            let (w, h) = (look.points_of(w), look.points_of(h));
            (
                x.clamp(view.x, (view.x + view.w - w).max(view.x)),
                y.clamp(view.y, (view.y + view.h - h).max(view.y)),
            )
        } else {
            let size = browser.size();
            fits(&mut browser, size);
            let (w, h) = browser.size();
            let (w, h) = (look.points_of(w), look.points_of(h));
            (
                view.x + (view.w - w).max(0) / 2,
                view.y + (view.h - h).max(0) / 3,
            )
        };
        let mut window = Window::new(browser, at);
        // the place it was left at, picked again once the sources are known
        window.wanted = self.settings.get(PLACE).map(str::to_string);
        // the sources whose playlists showed under them
        let open = self.settings.get(OPEN).unwrap_or_default();
        window.open = open.lines().map(str::to_string).collect();
        self.library.window = Some(window);
        // a cover as large as the card over the tracks has it: one shows at a time
        self.library.cover = Covers::few(4, Files::default());
        // what the sources said the last time the window was open may be old
        self.library.asks.forget();
        self.focus(LIBRARY_WINDOW);
        self.tell_switches();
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
            let place = window.kept_place().to_string();
            self.settings.set(FRAME, Some(&kept));
            self.settings.set(PLACE, Some(&place));
            let open = window.open.join("\n");
            let open = Some(open.as_str()).filter(|open| !open.is_empty());
            self.settings.set(OPEN, open);
        }
    }

    /// Does what the mouse or a key in the window asked for.
    pub(super) fn library_did(&mut self, outcome: Outcome) {
        // the window first: with none there is nothing to do, and the index stays
        let Some(mut window) = self.library.window.take() else {
            return;
        };
        let index = self.library.index.take();
        let sources = self.player.borrow().sources().to_vec();
        let asked = window.act(outcome, index.as_ref(), (&mut self.library.asks, &sources));
        (self.library.window, self.library.index) = (Some(window), index);
        self.follow_library();
        match asked {
            Asked::Close => self.show_library(false),
            Asked::Folders => self.request(Request::Ask(Ask::LibraryFolders)),
            asked => self.play_asked(asked),
        }
    }

    /// Plays what the window asked to play, or adds it to the playlist.
    fn play_asked(&mut self, asked: Asked) {
        match asked {
            Asked::Play(tracks, from) => {
                let whole = from.is_none();
                self.play_library(&tracks, from.map_or(Put::Whole, Put::From));
                if whole {
                    let playing = self.player.borrow().entry().map(|entry| entry.path.clone());
                    if let (Some(path), Some(window), Some(index)) = (
                        playing,
                        self.library.window.as_mut(),
                        self.library.index.as_ref(),
                    ) {
                        window.reveal_track(index, &path);
                    }
                }
            }
            Asked::Enqueue(tracks) => self.play_library(&tracks, Put::After),
            _ => {}
        }
    }

    /// Brings what the window shows up to date with the index as it is ordered now and
    /// with what the sources answered ([`Window::ready`]), and plays what waited for
    /// them.
    fn follow_library(&mut self) {
        let sources = self.player.borrow().sources().to_vec();
        let out = sources.iter().filter(|s| self.accounts.out(s.id()));
        let out: Vec<String> = out.map(|source| source.id().to_string()).collect();
        let library = &mut self.library;
        let (Some(window), Some(index)) = (library.window.as_mut(), library.index.as_ref()) else {
            return;
        };
        let asked = window.ready(index, &mut library.asks, (&sources, &out));
        self.play_asked(asked);
    }

    /// The rows of the window's tracks that show the track that plays: they stand out
    /// from the others. Empty while nothing plays, and when its row is not in sight.
    pub fn library_playing(&self) -> Vec<usize> {
        self.library_playing_in(Pane::Tracks)
    }

    /// The marked rows of `pane` in the library's window: tracks that play, or the
    /// active artist and album rows and tiles. Empty while nothing plays or none is in
    /// sight.
    pub fn library_playing_in(&self, pane: Pane) -> Vec<usize> {
        let window = self.library.window.as_ref();
        window.map_or(Vec::new(), |window| {
            window.browser.list(pane).marked().to_vec()
        })
    }

    /// What the place picked down the window's side is called; empty with no window.
    pub fn library_place(&self) -> String {
        let window = self.library.window.as_ref();
        window.map_or(String::new(), |window| window.place_name().to_string())
    }

    /// What the window says in the place of its tracks while there are none, as it was
    /// last drawn; empty with tracks, and with no window.
    pub fn library_note(&self) -> String {
        let window = self.library.window.as_ref();
        window.map_or(String::new(), |window| window.browser.note.clone())
    }

    /// What the card over the window's tracks says: the album picked, or the playlist
    /// picked down the side, and more of it in a line. `None` with neither picked.
    pub fn library_head(&self) -> Option<(String, String)> {
        let head = self.library.window.as_ref()?.browser.head.as_ref()?;
        Some((head.title.clone(), head.detail.clone()))
    }

    /// Whether the window waits for a music source to answer, or for the typing to rest
    /// before it asks one.
    pub fn library_asking(&self) -> bool {
        let window = self.library.window.as_ref();
        window.is_some_and(|window| window.asking || self.library.asks.waiting())
    }

    /// Draws the window again where it changed, and follows the scan. Says what changed,
    /// as [`Skin::step`](alpaca_skin::Skin::step) does.
    pub(crate) fn step_library(&mut self) -> u32 {
        self.follow_scan();
        self.count_play();
        self.tell_plays();
        let mut flags = 0;
        if std::mem::take(&mut self.library.moved) {
            flags |= skin::MOVED;
        }
        if self.library.window.is_none() {
            return flags;
        }
        self.library_index();
        self.follow_library();
        let says = self.library_says();
        let Some(mut window) = self.library.window.take() else {
            return flags;
        };
        let index = self.library.index.take();
        window.browser.palette = self.palette();
        (window.browser.status, window.browser.note) = (says, window.note());
        window.browser.extra = window.offer(self.library_has_music());
        let roots = self.library_folders();
        let scale = self.panel_look.scale;
        let sources = self.player.borrow().sources().to_vec();
        let mut covers = std::mem::take(&mut self.library.covers);
        covers.reader().keep_in(self.config.as_deref());
        covers.reader().sources.clone_from(&sources);
        // where the track that plays is played from: its rows stand out and animate while playing
        let (playing, active_play) = {
            let player = self.player.borrow();
            let status = player.status();
            let stopped = status == alpaca_player::Status::Stopped;
            let entry = player.entry().filter(|_| !stopped);
            (
                entry.map(|entry| entry.path.clone()),
                status == alpaca_player::Status::Playing,
            )
        };
        window.browser.set_playing_active(active_play);
        window.browser.animate(std::time::Instant::now());
        let mut large = std::mem::take(&mut self.library.cover);
        large.reader().keep_in(self.config.as_deref());
        large.reader().sources = sources;
        // a scan that goes on changes what a track says before it changes the order
        let done = self.library.done;
        let changes = self.library.counted + (done.read + done.gone) as u64;
        let (stamp, pages) = window.shows(index.as_ref(), (changes, playing.as_deref(), &roots));
        let art = match index.as_ref() {
            Some(index) => window.pictures((index, &pages), (&mut covers, &mut large), scale),
            None => Art::default(),
        };
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let of = |album| covers.of(album);
        let shown = art.with(&of);
        let painted = window.paint(&mut fonts, (active, scale), (stamp, pages), &shown);
        if painted.whole {
            flags |= skin::MOVED;
        }
        if painted.changed.is_some() {
            flags |= skin::DRAWN;
        }
        self.ui_fonts = Some(fonts);
        (self.library.window, self.library.index) = (Some(window), index);
        self.library.covers = covers;
        self.library.cover = large;
        flags
    }

    /// The line at the window's bottom: how many tracks it shows, and what the scan does.
    pub fn library_says(&self) -> String {
        let Some(window) = self.library.window.as_ref() else {
            return String::new();
        };
        if self.library.index.is_none() {
            // why it could not be opened, when it was tried
            return match self.library.failed.as_str() {
                "" => "The library has no place to keep its index".into(),
                why => why.to_string(),
            };
        }
        if !self.library_has_music() {
            return "No music yet".into();
        }
        let says = window.says();
        // a source nobody is signed in to lists and plays nothing
        let out = self.signed_out();
        let out = if out.is_empty() {
            String::new()
        } else {
            format!("  ·  not signed in to {}", out.join(", "))
        };
        if window.place() == Place::Playlists && window.list.is_none() {
            return format!("{says}{out}");
        }
        let scan = if self.library_scanning() || !self.library.failed.is_empty() {
            format!("  ·  {}", self.scan_says())
        } else {
            String::new()
        };
        // a song that could not be played just now, and why
        let trouble = self.player.borrow().trouble(crate::TROUBLE_SHOWS);
        let trouble = trouble.map_or(String::new(), |trouble| format!("{trouble}  ·  "));
        // the trouble first: the end of the line is what goes when there is no room
        format!("{trouble}{says}{scan}{out}")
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

    /// Milliseconds until the library window has a brief button confirmation to clear, if any.
    pub(crate) fn library_due_ms(&self) -> Option<i64> {
        let window = self.library.window.as_ref()?;
        window.browser.next_due_ms(std::time::Instant::now())
    }

    /// Translates the library window by `(dx, dy)` points when open.
    pub(crate) fn move_library_by(&mut self, dx: i32, dy: i32) {
        if let Some(window) = self.library.window.as_mut() {
            window.at.0 += dx;
            window.at.1 += dy;
        }
    }
}
