// SPDX-License-Identifier: GPL-3.0-or-later

//! The mouse over the skin's windows: where it is on the desktop, its buttons, and the
//! cursor the app names for its place.

use std::time::Instant;

use alpaca_app::Cursor;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use super::Shell;
use crate::present;

impl Shell {
    /// The mouse's place on the desktop for an event at `at` in `window`. It is where the
    /// system has the mouse, which stays right while a window moves under it. Input that
    /// another program sends the window (a check, a remote hand) comes while the system's
    /// mouse is somewhere else: then the place is the event's own, and stays so until the
    /// button that went down with it is up.
    pub(super) fn mouse_at(&mut self, window: WindowId, at: PhysicalPosition<f64>) -> (i32, i32) {
        let pressed = self.pressed;
        let held_at = self.sent_corner;
        let in_window = self
            .ids
            .get(&window)
            .and_then(|id| self.shown.get(id))
            .map(|shown| {
                let density = present::density(shown.window.scale_factor());
                let frame = shown.frame;
                // sent input counts from the window, which may move under a press: its
                // corner stays where it was when the button went down
                let corner = held_at.filter(|_| pressed).unwrap_or((frame.x, frame.y));
                let point = (
                    corner.0 + (at.x / density) as i32,
                    corner.1 + (at.y / density) as i32,
                );
                (frame, corner, point)
            });
        let system = present::cursor();
        if !self.pressed {
            self.sent = match (system, in_window) {
                (Some(mouse), Some((frame, _, _))) => !present::holds(frame, mouse),
                _ => false,
            };
            self.sent_corner = in_window.map(|(_, corner, _)| corner);
        }
        let point = match (self.sent, system, in_window) {
            (false, Some(mouse), _) => Some(mouse),
            (_, _, Some((_, _, point))) => Some(point),
            _ => None,
        };
        if let Some(point) = point {
            self.mouse = point;
        }
        self.mouse
    }

    /// The mouse's place as the app takes it, in layout pixels. The app is told the point
    /// as well, for its own windows.
    pub(super) fn layout_mouse(&mut self) -> (i32, i32) {
        let mouse = if self.sent {
            self.mouse
        } else {
            present::cursor().unwrap_or(self.mouse)
        };
        self.app.as_mut().map_or((0, 0), |app| {
            app.set_pointer_point(mouse.0, mouse.1);
            app.layout_point(mouse.0, mouse.1)
        })
    }

    /// Shows the cursor the app names for the mouse's place.
    pub(super) fn show_cursor(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let (x, y) = self.layout_mouse();
        let shown = self.ids.get(&window).and_then(|id| self.shown.get(id));
        let (Some(app), Some(shown)) = (self.app.as_mut(), shown) else {
            return;
        };
        let cursor = app.guarded(Cursor::Arrow, |app| app.cursor_at(x, y));
        let under = self.vis.under_mouse().unwrap_or(&shown.window);
        self.cursors.show(event_loop, app, under, cursor);
    }

    pub(super) fn mouse_button(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        state: ElementState,
        button: MouseButton,
    ) {
        let (x, y) = self.layout_mouse();
        let (add, range) = (self.held.control_key(), self.held.shift_key());
        let Some(app) = self.app.as_mut() else {
            return;
        };
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                self.touch += 1;
                self.pressed = true;
                let touch = self.touch;
                let (within, reach) = present::double_click();
                let double = self.last_press.is_some_and(|(when, (px, py))| {
                    when.elapsed() <= within && (px - x).abs() <= reach && (py - y).abs() <= reach
                });
                self.last_press = if double {
                    None
                } else {
                    Some((Instant::now(), (x, y)))
                };
                app.guarded((), |app| {
                    app.set_modifiers(add, range);
                    app.pointer_down(x, y, touch);
                    if double {
                        app.double_click(x, y, touch);
                    }
                });
            }
            (MouseButton::Left, ElementState::Released) if self.pressed => {
                self.pressed = false;
                app.guarded((), |app| app.pointer_up(x, y));
            }
            (MouseButton::Right, ElementState::Pressed) => {
                self.touch += 1;
                let touch = self.touch;
                app.guarded((), |app| app.right_click(x, y, touch));
            }
            _ => return,
        }
        self.pump(event_loop, false);
        self.show_cursor(event_loop, window);
    }
}
