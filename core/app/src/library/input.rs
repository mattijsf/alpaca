// SPDX-License-Identifier: GPL-3.0-or-later

//! The mouse and the keys on the library's window: each says whether the window took it.

use std::time::{Duration, Instant};

use alpaca_ui::browser::{Outcome, Pane, Spot, BY_BOTTOM, BY_LEFT, BY_RIGHT, BY_TOP};
use alpaca_ui::list::Hit;

use super::LIBRARY_WINDOW;
use crate::{command, App, Cursor, Menu, Request};

/// How soon a second press on a row follows the first to count as a double click.
const TWICE: Duration = Duration::from_millis(500);
/// How far from the first press, in the window's units, the second of a double click
/// may be.
const NEAR: i32 = 4;
/// How many rows the wheel moves a list a notch, and the points of a trackpad that are a
/// row.
const ROWS_A_NOTCH: f32 = 3.0;
const POINTS_A_ROW: f32 = 22.0;

impl App {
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

    /// Whether the mouse at `x`, `y` is on a name in the window that leads somewhere: a
    /// track's artist, album or source.
    pub(crate) fn library_link_at(&self, x: i32, y: i32) -> bool {
        let spot = self.library_local(x, y).and_then(|(x, y)| {
            // not while the mouse holds something of the window, as a list's handle
            let window = self.library.window.as_ref().filter(|w| !w.pressed)?;
            window.browser.spot(x, y)
        });
        matches!(spot, Some(Spot::In(_, Hit::Link(..))))
    }

    /// The cursor for the window's edge or corner at `x`, `y`, or the one the mouse holds:
    /// the system's for sizing that way; `None` elsewhere.
    pub(crate) fn library_edge_cursor(&self, x: i32, y: i32) -> Option<Cursor> {
        let window = self.library.window.as_ref()?;
        let local = if window.pressed {
            self.library_held(x, y)?
        } else {
            self.library_local(x, y)?
        };
        let sides = window.browser.edge(local.0, local.1)?;
        let (across, down) = (
            sides & (BY_LEFT | BY_RIGHT) != 0,
            sides & (BY_TOP | BY_BOTTOM) != 0,
        );
        Some(match (across, down) {
            (true, false) => Cursor::LeftRight,
            (false, true) => Cursor::UpDown,
            // the corners that go from top left to bottom right, and the others
            _ if sides == BY_LEFT | BY_TOP || sides == BY_RIGHT | BY_BOTTOM => Cursor::Diagonal,
            _ => Cursor::OtherDiagonal,
        })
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
            // the second press of a double click on a name that was followed at the first:
            // what is under the mouse now is not what was pressed
            let led = window.led_at.take();
            window.passed = led.is_some_and(|(when, at)| {
                let near = (at.0 - local.0).abs() <= NEAR && (at.1 - local.1).abs() <= NEAR;
                near && when.elapsed() <= TWICE
            });
        }
        let passed = |window: &alpaca_browse::Window| window.passed;
        if let Some(window) = self.library.window.as_mut().filter(|w| !passed(w)) {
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
                    (point.0 - gx)
                        .clamp(view.x + 40 - w, (view.x + view.w - 40).max(view.x + 40 - w)),
                    (point.1 - gy).clamp(view.y, (view.y + view.h - 16).max(view.y)),
                );
                self.library.moved |= at != window.at;
                window.at = at;
            } else {
                window
                    .browser
                    .drag(&mut fonts, local.0, local.1, look.scale);
                // sized by its left or top edge, it moves so that its other edges stay
                let (dx, dy) = window.browser.take_moved();
                if (dx, dy) != (0, 0) {
                    window.at.0 += look.points_of(dx);
                    window.at.1 += look.points_of(dy);
                    self.library.moved = true;
                }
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
        if std::mem::take(&mut window.passed) {
            return true;
        }
        // a row pressed twice in a short while plays, as by a double click
        let row = match window.browser.spot(local.0, local.1) {
            Some(Spot::In(pane, hit)) => hit.row().map(|row| (pane, row)),
            _ => None,
        };
        // not with a key held that picks more rows: that is picking, twice
        let picking = window.browser.held_keys != (false, false);
        let again = match (row, window.last_row) {
            (Some(row), Some((last, when))) => !picking && row == last && when.elapsed() <= TWICE,
            _ => false,
        };
        window.last_row = row.filter(|_| !again).map(|row| (row, Instant::now()));
        let outcome = window.browser.release(local.0, local.1, again);
        if matches!(outcome, Outcome::Follow(..)) {
            window.led_at = Some((Instant::now(), local));
        }
        self.keep_library_frame();
        self.library_did(outcome);
        true
    }

    /// A click of the other button at `x`, `y`: the row under it shows its menu. The row
    /// is picked first, as by a press, unless it is one of the tracks picked already:
    /// the menu is then about all of those. True when the window is there.
    pub(crate) fn library_right(&mut self, x: i32, y: i32) -> bool {
        let Some(local) = self.library_local(x, y) else {
            return false;
        };
        let Some(window) = self.library.window.as_mut() else {
            return false;
        };
        // the mark or inline button at a row's end is the row for this button
        let spot = window.browser.spot(local.0, local.1);
        let on = match spot {
            Some(Spot::In(pane, Hit::Fold(row))) => Some((pane, row)),
            Some(Spot::In(pane, hit)) => hit.on_row().map(|row| (pane, row)),
            _ => None,
        };
        let Some((pane, row)) = on else {
            return true;
        };
        let on_mark = matches!(
            spot,
            Some(Spot::In(_, Hit::Fold(_) | Hit::Play(_) | Hit::Enqueue(_)))
        );
        let list = window.browser.list(pane);
        let among = |(first, last): &(usize, usize)| (*first..=*last).contains(&row);
        let picked = pane == Pane::Tracks && list.picked().iter().any(among);
        window.menu_at = Some((pane, row));
        if !picked {
            // not the second half of a double click, whatever was pressed just before,
            // and alone, whatever key was held with the press before
            window.last_row = None;
            window.browser.held_keys = (false, false);
            window.led_at = None;
            if on_mark {
                // a press there picks nothing: the row is picked as a press on it does
                let outcome = window.browser.pick(pane, row);
                self.focus(LIBRARY_WINDOW);
                self.library_did(outcome);
            } else {
                self.library_down(x, y);
            }
            // let go with nothing done: a name under the click is not followed
            if let Some(window) = self.library.window.as_mut() {
                (window.pressed, window.grab) = (false, None);
                window.browser.let_go();
            }
        }
        if let Some(window) = self.library.window.as_mut() {
            window.last_row = None;
            // a row of another list is all its tracks: none of them picked apart
            if pane != Pane::Tracks {
                window.browser.choose(Pane::Tracks, None);
            }
        }
        self.focus(LIBRARY_WINDOW);
        self.request(Request::Popup {
            menu: Menu::LibraryRow,
            at: None,
        });
        true
    }

    /// Does what the library's menu asks, of the row it was shown for: plays it, adds it
    /// to the playlist, or shows the folder of the track.
    pub(crate) fn library_command(&mut self, id: i32) {
        let Some(window) = self.library.window.as_mut() else {
            return;
        };
        let tracks = window.menu_at.is_none_or(|(pane, _)| pane == Pane::Tracks);
        match id {
            // of another list than the tracks: every track of the row, once a source
            // that has yet to say them has
            command::LIBRARY_PLAY if !tracks => self.library_did(Outcome::PlayAll),
            command::LIBRARY_ENQUEUE if !tracks => {
                window.add = true;
                self.library_did(Outcome::Changed);
            }
            command::LIBRARY_PLAY => self.library_did(Outcome::Play),
            command::LIBRARY_ENQUEUE => self.library_did(Outcome::Enqueue),
            command::LIBRARY_REVEAL => {
                if let Some(file) = self.library_picked_file() {
                    self.request(Request::Reveal(file));
                }
            }
            command::LIBRARY_INFO => {
                if let Some(loc) = self.library_picked_location() {
                    self.show_file_info_for_location(&loc);
                }
            }
            command::LIBRARY_RATE_CLEAR..=command::LIBRARY_RATE_5 => {
                if let Some(loc) = self.library_picked_location() {
                    let stars = (id - command::LIBRARY_RATE_CLEAR) as u8;
                    let rating = stars.saturating_mul(20);
                    let path = std::path::PathBuf::from(&loc);
                    self.player.borrow_mut().set_rating_for_path(&path, rating);
                    self.persist_skin_rating(&path, rating);
                }
            }
            _ => {}
        }
    }

    /// Location string (local file path or `source:<id>/<track>`) of the picked track row.
    pub(crate) fn library_picked_location(&self) -> Option<String> {
        let (window, index) = (self.library.window.as_ref()?, self.library.index.as_ref()?);
        let row = match window.menu_at {
            Some((Pane::Tracks, row)) => row,
            Some(_) => return None,
            None => window.browser.list(Pane::Tracks).chosen()?,
        };
        let track = window.tracks(index, row, 1).pop()?;
        Some(track.location)
    }

    /// The file of the track the library's menu is about; `None` with no such track, and
    /// for a music source's track.
    pub(crate) fn library_picked_file(&self) -> Option<std::path::PathBuf> {
        let (window, index) = (self.library.window.as_ref()?, self.library.index.as_ref()?);
        // the track the menu was asked for, else the one chosen
        let row = match window.menu_at {
            Some((Pane::Tracks, row)) => row,
            Some(_) => return None,
            None => window.browser.list(Pane::Tracks).chosen()?,
        };
        let track = window.tracks(index, row, 1).pop()?;
        let file = std::path::PathBuf::from(track.location);
        alpaca_sources::parts(&file).is_none().then_some(file)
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
        if let Some(window) = self.library.window.as_mut() {
            let pixels = if precise {
                -delta
            } else {
                -delta * ROWS_A_NOTCH * alpaca_ui::list::ROW_H as f32
            };
            if window
                .browser
                .wheel_tiles(local.0, local.1, pixels)
                .is_some()
            {
                window.wheel = 0.0;
                return true;
            }
            // up is towards a list's start
            let rows = if precise {
                -delta / POINTS_A_ROW
            } else {
                -delta * ROWS_A_NOTCH
            };
            window.wheel += rows;
            let whole = window.wheel.trunc();
            window.wheel -= whole;
            if whole != 0.0 {
                window.browser.wheel(local.0, local.1, whole as i32);
            }
        }
        true
    }

    /// The keys held with the next presses, for the tracks of the library's window.
    pub(crate) fn library_keys_held(&mut self, add: bool, range: bool) {
        if let Some(window) = self.library.window.as_mut() {
            window.browser.held_keys = (add, range);
        }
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
