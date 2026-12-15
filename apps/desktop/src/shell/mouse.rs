// SPDX-License-Identifier: GPL-3.0-or-later

//! The mouse over the skin's windows: where it is on the desktop, its buttons, and the
//! cursor the app names for its place.

use std::time::Instant;

use alpaca_app::{App, Area, Cursor};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use super::{DragState, Shell};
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

    /// Shows the cursor the app names for the mouse's place, using the already-resolved
    /// [`Shell::mouse`] so every motion event does not perform a second X11 pointer query.
    pub(super) fn show_cursor(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let shown = self.ids.get(&window).and_then(|id| self.shown.get(id));
        let (Some(app), Some(shown)) = (self.app.as_mut(), shown) else {
            return;
        };
        app.set_pointer_point(self.mouse.0, self.mouse.1);
        let (x, y) = app.layout_point(self.mouse.0, self.mouse.1);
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
        let mut released_window = None;
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                if let Some(app) = self.app.as_mut() {
                    let screens = present::screens(event_loop);
                    if screens != app.screens() {
                        app.set_screens(&screens);
                    }
                }
                self.touch += 1;
                self.pressed = true;
                self.split_out.clear();
                self.drag = self
                    .ids
                    .get(&window)
                    .copied()
                    .map_or(DragState::Idle, DragState::Pending);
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
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| {
                        app.set_modifiers(add, range);
                        app.pointer_down(x, y, touch);
                        if double {
                            app.double_click(x, y, touch);
                        }
                    });
                }
                if double && self.ids.get(&window).is_some_and(|&id| id < 0x8000_0000) {
                    // double_click already ended the skin press/drag; unlock clustering immediately
                    // so a shaded/unshaded window stays merged with its docked neighbors
                    self.pressed = false;
                    self.drag = DragState::Idle;
                    self.split_out.clear();
                    self.stale = true;
                }
            }
            (MouseButton::Left, ElementState::Released) if self.pressed => {
                self.pressed = false;
                released_window = match self.drag {
                    DragState::Window(group) => Some(group),
                    _ => None,
                };
                if self.drag.is_active() || !self.split_out.is_empty() {
                    self.drag = DragState::Idle;
                    self.split_out.clear();
                    self.stale = true;
                }
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.pointer_up(x, y));
                }
            }
            (MouseButton::Right, ElementState::Pressed) => {
                self.touch += 1;
                let touch = self.touch;
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.right_click(x, y, touch));
                }
            }
            _ => return,
        }
        self.pump(event_loop, false);
        if released_window.is_some() && present::x11() {
            self.reconcile_clamped(event_loop);
        }
        if let Some(group) = released_window {
            self.restore_drag_focus(group);
        }
        self.show_cursor(event_loop, window);
    }

    /// Classifies a `DragState::Pending` press once `pointer_move` + `App::step` ran:
    /// transitions to `Widget` or live-snapping `Window` (splitting a detached subset out of
    /// its docked cluster so the stationary host never moves or shakes).
    fn classify_pending_drag(&mut self, group: u32, before: &[(u32, Area)], changed: bool) {
        if before.is_empty() {
            self.drag = DragState::Widget;
            return;
        }
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let after: Vec<(u32, Area)> = app.windows().iter().map(|v| (v.id, v.frame)).collect();
        let mut uniform: Option<(i32, i32)> = None;
        let mut all_same = true;
        let mut moved = Vec::new();
        for &(id, old) in before {
            let Some(&(_, now)) = after.iter().find(|(aid, _)| *aid == id) else {
                self.drag = DragState::Widget;
                return;
            };
            if (now.w, now.h) != (old.w, old.h) {
                self.drag = DragState::Widget;
                return;
            }
            let d = (now.x - old.x, now.y - old.y);
            if d != (0, 0) {
                moved.push(id);
            }
            if let Some(prev) = uniform {
                if prev != d {
                    all_same = false;
                }
            } else {
                uniform = Some(d);
            }
        }
        if moved.is_empty() {
            if changed {
                self.drag = DragState::Widget;
            }
            return;
        }
        if !all_same || moved.len() < before.len() {
            self.split_out = moved;
        }
        self.drag = DragState::Window(group);
    }

    /// Handles a `CursorMoved` event on `window` (belonging to group `id`), driving live
    /// magnetic snapping across all platforms.
    pub(super) fn cursor_moved(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        id: u32,
        position: PhysicalPosition<f64>,
    ) {
        let mouse = self.mouse_at(window, position);
        let pressed = self.pressed;
        let pending = matches!(self.drag, DragState::Pending(group) if pressed && group == id);
        let before: Vec<(u32, Area)> = if pending {
            self.members
                .iter()
                .filter(|(_, (g, _))| *g == id)
                .map(|(&mid, &(_, frame))| (mid, frame))
                .collect()
        } else {
            Vec::new()
        };
        let Some(app) = self.app.as_mut() else {
            return;
        };
        app.set_pointer_point(mouse.0, mouse.1);
        let (x, y) = app.layout_point(mouse.0, mouse.1);
        if pressed {
            app.guarded((), |app| app.pointer_move(x, y));
        } else {
            app.guarded((), |app| app.hover(x, y));
        }
        if pending {
            let changed = app.guarded(0, App::step);
            if changed != 0 {
                self.stale = true;
            }
            self.classify_pending_drag(id, &before, changed != 0);
        }
        self.pump(event_loop, false);
        self.show_cursor(event_loop, window);
    }

    /// Processes the latest coalesced pointer-motion event.
    pub(super) fn flush_pending(&mut self, event_loop: &ActiveEventLoop) {
        if let Some((window, id, position)) = self.pending_cursor.take() {
            if self.ids.get(&window) == Some(&id) {
                self.cursor_moved(event_loop, window, id, position);
            }
        }
    }
}
