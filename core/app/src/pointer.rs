// SPDX-License-Identifier: GPL-3.0-or-later

//! The mouse on the skin: presses, drags and clicks as a shell reports them.
//!
//! A shell hands over what the mouse does at once. A tap on a trackpad is over in a few
//! milliseconds, before the screen has shown the button pressed, so the app holds such a
//! release back until the press has shown for a moment: the button is seen to go down, and
//! what it does comes that moment later.

use std::time::{Duration, Instant};
use walkit::host::PointerShape;

use super::{App, Menu, Request};

/// How long a press shows at least.
const SHORTEST_PRESS: Duration = Duration::from_millis(90);

/// A release held back: where the mouse let go, and when the skin is told.
#[derive(Debug, Clone, Copy)]
pub(super) struct Release {
    at: (i32, i32),
    due: Instant,
}

/// The cursor a shell shows over a place of the skin: one of the system's, by what a press
/// there takes hold of, or a picture the skin brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// The plain arrow.
    Arrow,
    /// The hand that points: over a name that leads somewhere when pressed.
    Hand,
    /// Dragged left and right: a divider between panes side by side, a window's side.
    LeftRight,
    /// Dragged up and down: a divider between panes one over the other, a window's top or
    /// bottom.
    UpDown,
    /// A window's bottom right or top left corner.
    Diagonal,
    /// A window's bottom left or top right corner.
    OtherDiagonal,
    /// A cursor a classic skin brings, by its number among the 29 a skin can bring;
    /// [`App::skin_cursor`] gives its pictures.
    Skin(u32),
}

/// One picture of a skin's cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// The pixel that points, from the left and from the top.
    pub tip: (u32, u32),
    /// Its pixels row by row from the top, four bytes each: red, green, blue and alpha,
    /// the color not multiplied by the alpha.
    pub rgba: Vec<u8>,
}

/// A cursor a classic skin brings: its pictures, and the steps an animated one shows
/// them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinCursor {
    /// The pictures.
    pub images: Vec<CursorImage>,
    /// Which picture each step shows and for how many milliseconds; one step with no time
    /// for a cursor that stands still.
    pub steps: Vec<(usize, u32)>,
}

impl App {
    /// Whether one of the windows the app draws itself is at `x`, `y` on the viewport.
    fn own_at(&self, x: i32, y: i32) -> bool {
        self.dialog_at(x, y) || self.info_at(x, y) || self.panel_at(x, y) || self.library_at(x, y)
    }

    /// The cursor for the mouse at `x`, `y` on the viewport, in layout pixels. Over a name
    /// in the library's window that leads somewhere it is the hand. A classic skin
    /// that brings a cursor for the place shows it; without one, and on a modern skin, it is
    /// the system's for what a press there sizes, else the arrow. While a divider or a
    /// window's edge is dragged it stays that drag's, wherever the mouse is.
    pub fn cursor_at(&mut self, x: i32, y: i32) -> Cursor {
        if self.panel_pressed.is_none() && self.library_link_at(x, y) {
            // not under a dialog or a panel that lies over the library
            let over = self.dialog_at(x, y) || self.panel_at(x, y);
            return if over { Cursor::Arrow } else { Cursor::Hand };
        }
        // the library's edges size it, as a system's windows do
        let over = self.dialog_at(x, y) || self.panel_at(x, y);
        let free = self.panel_pressed.is_none() && !over;
        if let Some(edge) = self.library_edge_cursor(x, y).filter(|_| free) {
            return edge;
        }
        if self.panel_pressed.is_some() || self.own_at(x, y) {
            return Cursor::Arrow;
        }
        let Some(skin) = self.skin.as_mut() else {
            return Cursor::Arrow;
        };
        if let Some(slot) = skin.runtime.classic_cursor_at(x, y) {
            if skin.runtime.classic_cursor(slot).is_some() {
                return Cursor::Skin(slot as u32);
            }
        }
        match skin.runtime.pointer_shape_at(x, y) {
            PointerShape::Arrow => Cursor::Arrow,
            PointerShape::LeftRight => Cursor::LeftRight,
            PointerShape::UpDown => Cursor::UpDown,
            PointerShape::Diagonal => Cursor::Diagonal,
            PointerShape::OtherDiagonal => Cursor::OtherDiagonal,
        }
    }

    /// The skin's cursor `slot`, as [`Cursor::Skin`] numbers it. `None` when the skin worn
    /// has no such cursor.
    pub fn skin_cursor(&mut self, slot: u32) -> Option<SkinCursor> {
        let cursor = self.skin.as_mut()?.runtime.classic_cursor(slot as usize)?;
        let images = cursor
            .frames
            .iter()
            .map(|frame| CursorImage {
                width: frame.width,
                height: frame.height,
                tip: (frame.hot_x, frame.hot_y),
                rgba: frame
                    .argb
                    .iter()
                    .flat_map(|argb| {
                        let [a, r, g, b] = argb.to_be_bytes();
                        [r, g, b, a]
                    })
                    .collect(),
            })
            .collect();
        Some(SkinCursor {
            images,
            steps: cursor.steps.clone(),
        })
    }

    /// The mouse went down at `x`, `y` on the viewport, in layout pixels; `touch` numbers the
    /// press.
    pub fn pointer_down(&mut self, x: i32, y: i32, touch: i32) {
        self.let_go();
        if self.dialog_down(x, y)
            || self.info_down(x, y)
            || self.panel_down(x, y)
            || self.library_down(x, y)
        {
            return;
        }
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.pointer_down(x, y, touch);
            self.pressed_at = Some(Instant::now());
        }
    }

    /// The keys held with the next presses: `add`, the system's key for picking rows one by
    /// one (Command on a Mac, Control elsewhere, which Winamp's playlist calls Ctrl), and
    /// `range`, Shift, for picking the rows from the last one picked. As in Winamp's playlist.
    pub fn set_modifiers(&mut self, add: bool, range: bool) {
        self.panel_fine(range);
        self.library_keys_held(add, range);
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.set_pointer_modifiers(add, range);
        }
    }

    /// The mouse moved to `x`, `y` with no button down: the skin gets the hover events, as
    /// in Winamp, and a modern skin's button shows its hover picture.
    pub fn hover(&mut self, x: i32, y: i32) {
        self.hovered = self.point(x, y);
        if self.dialog_hover(x, y) {
            self.info_leave();
            self.panel_leave();
            self.library_leave();
            return;
        }
        if self.info_hover(x, y) {
            self.panel_leave();
            self.library_leave();
            return;
        }
        if self.panel_hover(x, y) {
            self.library_leave();
            return;
        }
        if self.library_hover(x, y) {
            return;
        }
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.pointer_hover(x, y);
        }
    }

    /// The tooltip to show beside the mouse now, as Winamp shows it: 350 ms after the mouse came
    /// onto an object with one, for 3 s. Over a panel it is what the row under the mouse
    /// says of itself, half a second after the mouse came to it. Empty for none.
    pub fn tooltip(&mut self) -> String {
        let skins = self.skin.as_mut().and_then(|skin| skin.runtime.tooltip());
        match skins.filter(|text| !text.is_empty()) {
            Some(text) => text,
            None => self.rest_text().unwrap_or_default().to_string(),
        }
    }

    /// The mouse left the skin's windows.
    pub fn pointer_leave(&mut self) {
        self.panel_leave();
        self.info_leave();
        self.dialog_leave();
        self.library_leave();
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.pointer_leave();
        }
    }

    /// The mouse moved to `x`, `y` while down.
    pub fn pointer_move(&mut self, x: i32, y: i32) {
        if self.dialog_move(x, y)
            || self.info_move(x, y)
            || self.panel_move(x, y)
            || self.library_move(x, y)
        {
            return;
        }
        // after the mouse let go there is nothing to drag, also while the skin does not know yet
        if self.release.is_some() {
            return;
        }
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.pointer_move(x, y);
        }
    }

    /// The mouse let go at `x`, `y`. After a press too short to have been seen, the skin is
    /// told when it has shown long enough: at the next [`App::step`] after that moment, which
    /// [`App::next_due_ms`] counts down to.
    pub fn pointer_up(&mut self, x: i32, y: i32) {
        if self.dialog_up(x, y)
            || self.info_up(x, y)
            || self.panel_up(x, y)
            || self.library_up(x, y)
        {
            return;
        }
        // a window dragged is kept where a screen shows it once the skin has the release
        self.unsettled = true;
        let shown_until = self.pressed_at.take().map(|at| at + SHORTEST_PRESS);
        match shown_until {
            Some(due) if Instant::now() < due => self.release = Some(Release { at: (x, y), due }),
            _ => {
                if let Some(skin) = self.skin.as_mut() {
                    skin.runtime.pointer_up(x, y);
                }
            }
        }
    }

    /// The press `touch` at `x`, `y` was the second of a double click.
    pub fn double_click(&mut self, x: i32, y: i32, touch: i32) {
        if self.panel_double_click(x, y) {
            return;
        }
        if self.panel_pressed.is_some() || self.own_at(x, y) {
            return;
        }
        // finish the drag/capture started by the preceding pointer_down BEFORE double_tap
        // switches layouts (e.g. shading or unshading Main), otherwise the later pointer_up
        // would replay the stale drag group and pull docked windows back to their old y
        self.pressed_at = None;
        self.release = None;
        self.unsettled = true;
        if let Some(skin) = self.skin.as_mut() {
            skin.runtime.pointer_up(x, y);
            skin.runtime.double_tap(x, y, touch);
        }
    }

    /// A click of the other mouse button at `x`, `y`: what is under it shows its menu.
    pub fn right_click(&mut self, x: i32, y: i32, touch: i32) {
        self.let_go();
        // a row of the library shows the library's menu, unless a window of the app's
        // lies over it there
        let over = self.dialog_at(x, y) || self.panel_at(x, y);
        if over || self.library_right(x, y) || self.own_at(x, y) {
            return;
        }
        // the engine takes a right click as one on what a press lands on, and a press moves a
        // slider: the volume and the balance go back to where they were
        let (volume, pan) = {
            let player = self.player.borrow();
            (player.volume(), player.pan())
        };
        self.menu_shown.set(false);
        let Some(skin) = self.skin.as_mut() else {
            return;
        };
        let asked = skin.asked();
        skin.runtime.pointer_down(x, y, touch);
        skin.runtime.right_click(touch);
        skin.runtime.pointer_up(x, y);
        let answered = skin.asked() != asked || self.menu_shown.get();
        {
            let mut player = self.player.borrow_mut();
            if player.volume() != volume {
                player.set_volume(volume);
            }
            if player.pan() != pan {
                player.set_pan(pan);
            }
        }
        // what has no menu of its own shows the main menu, as anywhere on Winamp's windows
        if !answered {
            self.request(Request::Popup {
                menu: Menu::Popup,
                at: None,
            });
        }
    }

    /// Tells the skin of a release held back, whether or not its moment has come.
    fn let_go(&mut self) {
        if let (Some(release), Some(skin)) = (self.release.take(), self.skin.as_mut()) {
            skin.runtime.pointer_up(release.at.0, release.at.1);
        }
    }

    /// Tells the skin of a release held back once the press has shown long enough.
    pub(super) fn let_go_when_due(&mut self) {
        if self
            .release
            .is_some_and(|release| Instant::now() >= release.due)
        {
            self.let_go();
        }
    }

    /// Milliseconds until a release held back is due; `None` when none is.
    pub(super) fn release_due_ms(&self) -> Option<i64> {
        let release = self.release?;
        Some(
            release
                .due
                .saturating_duration_since(Instant::now())
                .as_millis() as i64,
        )
    }
}
