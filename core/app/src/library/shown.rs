// SPDX-License-Identifier: GPL-3.0-or-later

//! The library's window in the app: it opens and closes, a press or a key in it is acted
//! on, each step draws it again where it changed, and a shell gets its pixels to show
//! with the skin's windows ([`App::windows`]).

use std::path::PathBuf;

use std::sync::Arc;

use alpaca_browse::{Asked, Pages, Pictures, Window, FRAME, OPEN, PLACE};
use alpaca_library::{Index, Scope, View};
use alpaca_shelves::Place;
use alpaca_skin as skin;
use alpaca_sources::MusicSource;
use alpaca_ui::browser::{Browser, Outcome, Pane, HEAD_PICTURE};
use alpaca_ui::list::{PICTURE, THUMB, TILE_PICTURE};
use alpaca_ui::paint::Picture;

use super::art::{Covers, From};
use super::Put;
use crate::screens::Area;
use crate::{App, Ask, Request};

use super::LIBRARY_WINDOW;

/// The pictures the window shows beside the covers in its list of albums.
#[derive(Default)]
struct Art {
    /// The small picture of each track that shows, row for row; none for a list whose
    /// tracks have no pictures.
    thumbs: Vec<Option<Arc<Picture>>>,
    /// The cover of the album picked, for the card over its tracks.
    cover: Option<Arc<Picture>>,
    /// The cover of each album that shows, row for row, made as large as its tile shows
    /// it; empty for albums in rows, whose covers show as they were read.
    tiles: Vec<Option<Arc<Picture>>>,
}

/// Asks for the covers the `window` shows on `pages` where they are not known yet, of
/// `covers` for its lists and of `large` for the card over the tracks, and gives those
/// that are there. A cover is read from a track of its album: a file, or a track of one
/// of `sources`. `scale` is how many pixels a unit is.
fn pictures(
    (window, index, pages): (&Window, &Index, &Pages),
    (covers, large): (&mut Covers, &mut Covers),
    sources: &[Arc<dyn MusicSource>],
    scale: f32,
) -> Art {
    let from = |location: &str| {
        let file = PathBuf::from(location);
        match alpaca_sources::parts(&file) {
            None => Some(From::File(file)),
            Some((source, track)) => {
                let source = sources.iter().find(|s| s.id() == source);
                source.map(|source| From::Source(source.clone(), track))
            }
        }
    };
    // a track of an album, for its cover to be read from
    let first = |album: i64| {
        let first = index.tracks(&View::of(Scope::Album(album)), 0, 1);
        let track = first.ok().and_then(|mut found| found.pop())?;
        from(&track.location)
    };
    let px = |units: i32| (units as f32 * scale).round() as i32;
    let generation = index.generation().unwrap_or(0);
    // albums as tiles show their covers larger
    let tiles = window.browser.list(Pane::Albums).tiles();
    // no larger than a sharp screen shows them: on a sharper one they are drawn up
    let side = if tiles {
        px(TILE_PICTURE).min(2 * TILE_PICTURE)
    } else {
        px(PICTURE)
    };
    covers.fresh(generation, side);
    covers.at_least(pages.ids.len() + pages.of.len());
    covers.take();
    large.fresh(generation, px(HEAD_PICTURE));
    large.take();
    // an album a source found, by its id there
    let lent = |shelf: usize, id: &str| {
        let key = &window.sources.get(shelf)?.key;
        let source = sources.iter().find(|source| source.id() == key)?;
        Some(From::Source(source.clone(), id.to_string()))
    };
    // the albums in sight
    for album in pages.ids.iter().flatten() {
        if covers.asked(*album) {
            continue;
        }
        let found = pages.lent.iter().find(|(key, ..)| key == album);
        let from = match found {
            Some((_, shelf, id)) => lent(*shelf, id),
            None => first(*album),
        };
        if let Some(from) = from {
            covers.ask(*album, from);
        }
    }
    let mut art = Art::default();
    // a tile's cover as large as the tile shows it
    if tiles {
        let side = px(window.browser.list(Pane::Albums).tile_picture());
        let made = pages.ids.iter().map(|album| covers.small((*album)?, side));
        art.tiles = made.collect();
    }
    // the albums the tracks in sight are on, small at each track's start
    if window.browser.list(Pane::Tracks).pictured() {
        for (album, location) in &pages.of {
            if *album != 0 && !covers.asked(*album) {
                if let Some(from) = from(location) {
                    covers.ask(*album, from);
                }
            }
            art.thumbs.push(covers.small(*album, px(THUMB)));
        }
    }
    // the album picked, large in the card over its tracks: the index's, or one a
    // source found
    let found = window.found.album.as_ref().and_then(|(shelf, group)| {
        let key = super::art::key(&window.sources.get(*shelf)?.key, &group.id);
        Some((key, lent(*shelf, &group.id)))
    });
    let picked = match (found, window.album) {
        (Some(found), _) => Some(found),
        (None, Some(album)) => Some((album, None)),
        (None, None) => None,
    };
    if let Some((album, from)) = picked.filter(|_| window.browser.head.is_some()) {
        if !large.asked(album) {
            // an album of the index is read from a track of it
            if let Some(from) = from.or_else(|| first(album)) {
                large.ask(album, from);
            }
        }
        // until it is read, the small one the list of albums has
        art.cover = large.of(album).or_else(|| covers.of(album));
    }
    art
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
        let view = self.view;
        let at = if let [x, y, w, h] = kept[..] {
            browser.set_size(w, h);
            // where a screen shows its top: the screen it was left on may be gone
            let w = browser.size().0;
            let (left, top) = (view.x + 40 - w, view.y);
            (
                x.clamp(left, (view.x + view.w - 40).max(left)),
                y.clamp(top, (view.y + view.h - 16).max(top)),
            )
        } else {
            let (w, h) = browser.size();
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
        self.library.cover = Covers::few(4);
        // what the sources said the last time the window was open may be old
        self.library.asks.forget();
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
                self.play_library(&tracks, from.map_or(Put::Whole, Put::From));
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
        let window = self.library.window.as_ref();
        window.map_or(Vec::new(), |window| {
            window.browser.list(Pane::Tracks).marked().to_vec()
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
        let mut covers = std::mem::take(&mut self.library.covers);
        covers.keep_in(self.config.as_deref());
        let sources = self.player.borrow().sources().to_vec();
        // where the track that plays is played from: its row stands out
        let playing = {
            let player = self.player.borrow();
            let stopped = player.status() == alpaca_player::Status::Stopped;
            let entry = player.entry().filter(|_| !stopped);
            entry.map(|entry| entry.path.clone())
        };
        let mut large = std::mem::take(&mut self.library.cover);
        large.keep_in(self.config.as_deref());
        // a scan that goes on changes what a track says before it changes the order
        let done = self.library.done;
        let changes = self.library.counted + (done.read + done.gone) as u64;
        let (stamp, pages) = window.shows(index.as_ref(), (changes, playing.as_deref(), &roots));
        let art = match index.as_ref() {
            Some(index) => pictures(
                (&window, index, &pages),
                (&mut covers, &mut large),
                &sources,
                scale,
            ),
            None => Art::default(),
        };
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let shown = Pictures {
            covers: &|album| covers.of(album),
            thumbs: art.thumbs,
            cover: art.cover,
            tiles: art.tiles,
        };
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
}
