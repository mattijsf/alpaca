// SPDX-License-Identifier: GPL-3.0-or-later

//! The library's window in the app: it opens and closes, a press or a key in it is acted
//! on, each step draws it again where it changed, and a shell gets its pixels to show
//! with the skin's windows ([`App::windows`]).

use std::path::PathBuf;

use alpaca_library::{Scope, View, FILES};
use alpaca_skin as skin;
use alpaca_ui::browser::{Browser, Outcome, Pane, Rows};
use alpaca_ui::list::{Column, PICTURE};
use alpaca_ui::paint::{damage, draw};
use alpaca_ui::{Canvas, Rect};

use super::art::From;
use super::window::{
    place_at, Pages, Place, Window, ADD_FOLDER, FRAME, LIBRARY_WINDOW, MOST, PLACES,
};
use crate::screens::Area;
use crate::{App, Ask, Request};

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
        self.library.window = Some(Window::new(browser, at));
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
            self.settings.set(FRAME, Some(&kept));
        }
    }

    /// Does what the mouse or a key in the window asked for.
    pub(super) fn library_did(&mut self, outcome: Outcome) {
        // the window first: with none there is nothing to do, and the index stays
        let Some(mut window) = self.library.window.take() else {
            return;
        };
        let index = self.library.index.take();
        let (mut tracks, mut from) = (Vec::new(), 0);
        // what waits for a source to play is let go by anything else that is asked for
        let idle = matches!(
            outcome,
            Outcome::Nothing | Outcome::Changed | Outcome::Resized
        );
        window.start = outcome == Outcome::PlayAll || (window.start && idle);
        if let Some(index) = index.as_ref() {
            match outcome {
                Outcome::Picked(pane) => window.picked(index, pane),
                Outcome::Typed => window.searched(index),
                // a playlist keeps the order its source gave it
                Outcome::Sorted if window.place() == Place::Playlists => {
                    window.browser.list_mut(Pane::Tracks).sorted = None;
                }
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
        self.follow_library();
        self.play_shown();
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

    /// Brings what the window shows up to date with the index as it is ordered now
    /// ([`Window::refresh`]) and with what the sources answered ([`Window::follow`]).
    fn follow_library(&mut self) {
        let sources = self.player.borrow().sources().to_vec();
        let library = &mut self.library;
        if let (Some(window), Some(index)) = (library.window.as_mut(), library.index.as_ref()) {
            window.refresh(index);
            window.follow(index, &mut library.asks, &sources);
        }
    }

    /// Plays every track the window shows, when a row of the lists over the tracks was
    /// pressed twice: at once, or when the sources have said which tracks those are.
    fn play_shown(&mut self) {
        let library = &mut self.library;
        let (Some(window), Some(index)) = (library.window.as_mut(), library.index.as_ref()) else {
            return;
        };
        if !window.start || window.asking {
            return;
        }
        window.start = false;
        let tracks = window.tracks(index, 0, MOST);
        if !tracks.is_empty() {
            self.play_library(&tracks, Some(0));
        }
    }

    /// The rows of the window's tracks that show the track that plays: they stand out
    /// from the others. Empty while nothing plays, and when its row is not in sight.
    pub fn library_playing(&self) -> Vec<usize> {
        let window = self.library.window.as_ref();
        window.map_or(Vec::new(), |window| {
            window.browser.list(Pane::Tracks).marked().to_vec()
        })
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
        self.play_shown();
        let says = self.library_says();
        let Some(mut window) = self.library.window.take() else {
            return flags;
        };
        let index = self.library.index.take();
        window.browser.palette = self.palette();
        window.browser.status = says;
        // folders are added where the files are looked at, and while there is nothing
        let files = matches!(window.place(), Place::Folders | Place::Source(FILES));
        let offered = files || !self.library_has_music();
        window.browser.extra = offered.then(|| ADD_FOLDER.to_string());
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
        let pages = match index.as_ref() {
            Some(index) => {
                let pages = window.pages(index, &roots, playing.as_deref());
                // the covers of the albums in sight, asked for where they are not known yet
                let side = (PICTURE as f32 * scale).round() as i32;
                covers.fresh(index.generation().unwrap_or(0), side);
                covers.take();
                for album in pages.ids.iter().flatten() {
                    if covers.asked(*album) {
                        continue;
                    }
                    let first = index.tracks(&View::of(Scope::Album(*album)), 0, 1);
                    let Some(track) = first.ok().and_then(|mut found| found.pop()) else {
                        continue;
                    };
                    // a source's track: the source is asked for the picture
                    let file = PathBuf::from(track.location);
                    let from = match alpaca_sources::parts(&file) {
                        None => Some(From::File(file)),
                        Some((source, track)) => {
                            let source = sources.iter().find(|s| s.id() == source);
                            source.map(|source| From::Source(source.clone(), track))
                        }
                    };
                    if let Some(from) = from {
                        covers.ask(*album, from);
                    }
                }
                pages
            }
            None => Pages::default(),
        };
        window.browser.list_mut(Pane::Tracks).mark(&pages.playing);
        let active = self.active && window.focused;
        let mut fonts = match self.ui_fonts.take() {
            Some(fonts) => fonts,
            None => self.ui_fonts(),
        };
        let (w, h) = window.browser.pixels(scale);
        let sources = &window.sources;
        let rows = Rows {
            side: &|row| vec![place_at(sources, row).map_or("", |at| at.1).to_string()],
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
        let list = window.browser.list(Pane::Tracks);
        let asking = if window.asking {
            "  ·  asking the sources…"
        } else {
            ""
        };
        // a source nobody is signed in to lists and plays nothing
        let out = self.signed_out();
        let out = if out.is_empty() {
            String::new()
        } else {
            format!("  ·  not signed in to {}", out.join(", "))
        };
        if window.place() == Place::Playlists && window.list.is_none() {
            return format!("{} playlists{asking}{out}", window.lists.len());
        }
        let tracks = match (list.picked_count(), list.count()) {
            (0 | 1, 1) => "1 track".to_string(),
            (0 | 1, count) => format!("{count} tracks"),
            (picked, count) => format!("{picked} picked of {count} tracks"),
        };
        // what a search found at the sources, under what the library holds of it
        let found = match (window.found.picked(), window.beyond.len()) {
            // an album or an artist a source found: all of them are that source's
            (Some((at, _)), _) => {
                let of = window.sources.get(*at);
                of.map(|shelf| format!(" at {}", shelf.name))
                    .unwrap_or_default()
            }
            (None, more) if more > 0 && window.place() != Place::Playlists => {
                if window.browser.field.text().trim().is_empty() {
                    // what the sources have of the artist picked, after the library's
                    let mut rows = window.beyond.iter().map(|track| track.source);
                    let one = rows.next().filter(|first| rows.all(|row| row == *first));
                    let of = one.and_then(|row| window.sources.iter().find(|s| s.row == row));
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
        let scan = if self.library_scanning() || !self.library.failed.is_empty() {
            format!("  ·  {}", self.scan_says())
        } else {
            String::new()
        };
        // a song that could not be played just now, and why
        let trouble = self.player.borrow().trouble(crate::TROUBLE_SHOWS);
        let trouble = trouble.map_or(String::new(), |trouble| format!("{trouble}  ·  "));
        // the trouble first: the end of the line is what goes when there is no room
        format!("{trouble}{tracks}{found}{asking}{scan}{out}")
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
