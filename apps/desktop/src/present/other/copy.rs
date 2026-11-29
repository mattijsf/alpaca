// SPDX-License-Identifier: GPL-3.0-or-later

//! Text put on the clipboard. On X the clipboard holds no text: the program that copied
//! keeps it and answers every program that asks. So the text stays here, with a thread
//! that waits on a third connection to the X server for those who ask. It sleeps until
//! one does, and it is started with the first text copied.

use std::sync::{Arc, Mutex, OnceLock};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// The text copied, and what answers for it.
struct Copied {
    conn: RustConnection,
    /// The window that has the clipboard: never shown.
    window: Window,
    text: Mutex<String>,
    /// `CLIPBOARD`, and the kinds of answer asked for: which kinds there are, and text as
    /// UTF-8 by its two names.
    clipboard: Atom,
    kinds: Atom,
    utf8: Atom,
    plain: Atom,
}

static COPIED: OnceLock<Option<Arc<Copied>>> = OnceLock::new();

/// Puts `text` on the clipboard: from now on this app answers for it, until another
/// program copies something.
pub(super) fn copy(text: &str) {
    let Some(copied) = COPIED.get_or_init(start) else {
        return;
    };
    if let Ok(mut kept) = copied.text.lock() {
        text.clone_into(&mut kept);
    }
    let _ = copied
        .conn
        .set_selection_owner(copied.window, copied.clipboard, x11rb::CURRENT_TIME);
    let _ = copied.conn.flush();
}

/// The connection, the window and the thread; `None` when the server is not reached.
fn start() -> Option<Arc<Copied>> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let (clipboard, kinds) = (atom(b"CLIPBOARD")?, atom(b"TARGETS")?);
    let (utf8, plain) = (atom(b"UTF8_STRING")?, atom(b"text/plain;charset=utf-8")?);
    let window = conn.generate_id().ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let (class, made) = (WindowClass::INPUT_ONLY, CreateWindowAux::new());
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &made)
        .ok()?;
    let copied = Arc::new(Copied {
        conn,
        window,
        text: Mutex::default(),
        clipboard,
        kinds,
        utf8,
        plain,
    });
    let serving = Arc::clone(&copied);
    std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            while let Ok(event) = serving.conn.wait_for_event() {
                if let Event::SelectionRequest(asked) = event {
                    serving.answer(&asked);
                }
            }
        })
        .ok()?;
    Some(copied)
}

impl Copied {
    /// Answers a program that asks for the clipboard: the kinds of answer there are, or
    /// the text, written onto the window it asks with; then it is told, also when what it
    /// asked for is not to be had.
    fn answer(&self, asked: &SelectionRequestEvent) {
        // a program from before 1989 names no property: the kind asked for is used
        let property = if asked.property == x11rb::NONE {
            asked.target
        } else {
            asked.property
        };
        let (to, replace) = (asked.requestor, PropMode::REPLACE);
        let text: Atom = AtomEnum::STRING.into();
        let written = if asked.target == self.kinds {
            let kinds = [self.kinds, self.utf8, self.plain, text];
            self.conn
                .change_property32(replace, to, property, AtomEnum::ATOM, &kinds)
                .is_ok()
        } else if [self.utf8, self.plain, text].contains(&asked.target) {
            let kept = self
                .text
                .lock()
                .map(|kept| kept.clone())
                .unwrap_or_default();
            self.conn
                .change_property8(replace, to, property, asked.target, kept.as_bytes())
                .is_ok()
        } else {
            false
        };
        let told = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: asked.time,
            requestor: to,
            selection: asked.selection,
            target: asked.target,
            property: if written { property } else { x11rb::NONE },
        };
        let _ = self.conn.send_event(false, to, EventMask::NO_EVENT, told);
        let _ = self.conn.flush();
    }
}
