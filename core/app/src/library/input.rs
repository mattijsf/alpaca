// SPDX-License-Identifier: GPL-3.0-or-later

//! The mouse and the keys on the library's window: each says whether the window took it.

use std::time::{Duration, Instant};

use alpaca_ui::browser::{Outcome, Spot};
use alpaca_ui::list::Hit;

use super::window::LIBRARY_WINDOW;
use crate::App;

/// How soon a second press on a row follows the first to count as a double click.
const TWICE: Duration = Duration::from_millis(500);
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
        // a row pressed twice in a short while plays, as by a double click
        let row = match window.browser.spot(local.0, local.1) {
            Some(Spot::In(pane, Hit::Row(row))) => Some((pane, row)),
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
