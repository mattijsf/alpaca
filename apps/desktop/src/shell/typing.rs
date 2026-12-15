// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys a window gets: what is typed goes into a field where the window has one, the
//! keys that edit text go to the clipboard, and the rest are the app's by their names.

use alpaca_app::App;
use winit::event::KeyEvent;
use winit::event_loop::ActiveEventLoop;

use super::Shell;
use crate::keys;
use crate::present;

impl Shell {
    /// A key went down in the window the app numbers `id`.
    pub(super) fn key_pressed(&mut self, event_loop: &ActiveEventLoop, id: u32, event: &KeyEvent) {
        if let Some(back) = keys::cycles(event, self.held) {
            self.cycle(back);
            self.pump(event_loop, true);
            return;
        }
        if keys::closes(event, self.held) && id >= 0x8000_0000 {
            if let Some(app) = self.app.as_mut() {
                app.guarded((), |app| {
                    if id == alpaca_app::LIBRARY_WINDOW {
                        app.show_library(false);
                    } else {
                        let _ = app.key_in(id, "escape");
                    }
                });
            }
            self.pump(event_loop, true);
            return;
        }
        // in a window with a field, what is typed goes into the field
        if self.app.as_ref().is_some_and(|app| app.takes_text(id)) {
            let typed = keys::typed(event, self.held);
            let edits = keys::edits(event, self.held);
            if let Some(edit) = edits {
                self.edit(edit);
            } else if let (Some(text), Some(app)) = (&typed, self.app.as_mut()) {
                app.guarded(false, |app| app.type_text(id, text));
            }
            if edits.is_some() || typed.is_some() {
                self.pump(event_loop, true);
                return;
            }
        }
        let Some(key) = keys::name(event, self.held) else {
            return;
        };
        let took = self
            .app
            .as_mut()
            .is_some_and(|app| app.guarded(false, |app| app.key_in(id, &key)));
        if took {
            self.pump(event_loop, true);
        }
    }

    /// The window the keys go to as the app numbers it: the one with the focus, or a
    /// window of the app's own that asks for typing, which has the keys when it opens.
    pub(crate) fn keys_window(&self) -> u32 {
        let asking = self.app.as_ref().and_then(|app| {
            let windows = app.windows();
            let last = windows.iter().rev().find(|view| !view.passive)?;
            app.takes_text(last.id).then_some(last.id)
        });
        asking.or(self.focused).unwrap_or(0)
    }

    /// Does what a key that edits text asks, in the field of the window that has the keys.
    pub(super) fn edit(&mut self, edit: present::Edit) {
        let window = self.keys_window();
        let Some(app) = self.app.as_mut().filter(|app| app.takes_text(window)) else {
            return;
        };
        let copy = |app: &App| {
            let selected = app.selected_text();
            if !selected.is_empty() {
                present::set_clipboard(&selected);
            }
            !selected.is_empty()
        };
        match edit {
            present::Edit::Copy => {
                copy(app);
            }
            present::Edit::Cut => {
                if copy(app) {
                    app.guarded(false, |app| app.key_in(window, "delete"));
                }
            }
            present::Edit::Paste => {
                if let Some(text) = present::clipboard() {
                    app.guarded(false, |app| app.type_text(window, &text));
                }
            }
            present::Edit::All => {
                app.guarded(false, |app| app.key_in(window, "ctrl+a"));
            }
        }
    }
}
