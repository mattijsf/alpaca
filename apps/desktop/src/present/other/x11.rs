// SPDX-License-Identifier: GPL-3.0-or-later

//! The X server, asked directly for what winit and softbuffer do not do: a window's shape,
//! the order of the windows, which window goes with which, and the windows of a popup menu.
//! It is a second connection to the server, made the first time it is needed and only when
//! the app's windows are X windows. Under Wayland there is none, and what needs it is left
//! out.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, PropMode,
    Rectangle, Screen, StackMode, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::present::Part;

/// The connection, and what the server said of itself.
pub(super) struct Server {
    pub(super) conn: RustConnection,
    screen: usize,
    /// Whether the server can give a window another shape than a box.
    shapes: bool,
    /// Which window each window was last said to go with.
    kept: RefCell<HashMap<Window, Window>>,
    /// The window the clipboard's text is asked onto, once there is one.
    asker: Cell<Option<Window>>,
}

thread_local! {
    /// Set once a window of the app is seen to be an X window.
    static ON_X: Cell<bool> = const { Cell::new(false) };
    static SERVER: OnceCell<Option<Rc<Server>>> = const { OnceCell::new() };
}

/// Says the app's windows are X windows: from then on [`server`] gives the connection.
pub(super) fn windows_are_x() {
    ON_X.set(true);
}

/// The connection to the X server; `None` when the app's windows are not X windows, or the
/// server could not be reached a second time.
pub(super) fn server() -> Option<Rc<Server>> {
    if !ON_X.get() {
        return None;
    }
    SERVER.with(|server| {
        server
            .get_or_init(|| {
                let (conn, screen) = x11rb::connect(None)
                    .map_err(|error| eprintln!("alpaca: the X server: {error}"))
                    .ok()?;
                let shapes = conn
                    .shape_query_version()
                    .ok()
                    .and_then(|asked| asked.reply().ok())
                    .is_some();
                Some(Rc::new(Server {
                    conn,
                    screen,
                    shapes,
                    kept: RefCell::default(),
                    asker: Cell::new(None),
                }))
            })
            .clone()
    })
}

impl Server {
    /// The screen the app is on, as the server describes it.
    pub(super) fn screen(&self) -> &Screen {
        &self.conn.setup().roots[self.screen]
    }

    /// Sends what was asked, and takes what the server has said in the meantime off the
    /// connection: an error for a window that went away in between, which nothing waits for.
    pub(super) fn done(&self) {
        let _ = self.conn.flush();
        while let Ok(Some(_)) = self.conn.poll_for_event() {}
    }

    /// Gives `window` the shape of `boxes`: it shows there and takes the mouse there, and
    /// what is behind it shows and takes the mouse everywhere else.
    pub(super) fn shape(&self, window: Window, boxes: &[Part]) {
        if !self.shapes {
            return;
        }
        let far = |n: i32| n.clamp(0, i32::from(u16::MAX)) as u16;
        let near = |n: i32| n.clamp(0, i32::from(i16::MAX)) as i16;
        let boxes: Vec<Rectangle> = boxes
            .iter()
            .map(|part| Rectangle {
                x: near(part.x),
                y: near(part.y),
                width: far(part.w),
                height: far(part.h),
            })
            .collect();
        let order = ClipOrdering::YX_BANDED;
        let _ = self
            .conn
            .shape_rectangles(SO::SET, SK::BOUNDING, order, window, 0, 0, &boxes);
        self.done();
    }

    /// Puts the windows in this order, the first at the bottom, by raising each in turn.
    pub(super) fn order(&self, bottom_to_top: &[Window]) {
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        for window in bottom_to_top {
            let _ = self.conn.configure_window(*window, &above);
        }
        self.done();
    }

    /// Says `window` goes with `main`: a window manager then keeps it above `main`, shows
    /// one entry for both where it lists windows, and takes it along when `main` is
    /// minimized.
    pub(super) fn goes_with(&self, window: Window, main: Window) {
        if self.kept.borrow_mut().insert(window, main) == Some(main) {
            return;
        }
        let _ = self.conn.change_property32(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[main],
        );
        self.done();
    }

    /// Asks the desktop to show `percent` of `window`, where it composes its windows: all
    /// of it at 100, which is said by taking the request away.
    pub(super) fn opacity(&self, window: Window, percent: i32) {
        let Some(name) = self.atom(b"_NET_WM_WINDOW_OPACITY") else {
            return;
        };
        if percent >= 100 {
            let _ = self.conn.delete_property(window, name);
        } else {
            let part = (f64::from(percent.max(0)) / 100.0 * f64::from(u32::MAX)) as u32;
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                window,
                name,
                AtomEnum::CARDINAL,
                &[part],
            );
        }
        self.done();
    }

    /// Where the mouse is on the screen.
    pub(super) fn pointer(&self) -> Option<(i32, i32)> {
        let root = self.screen().root;
        let mouse = self.conn.query_pointer(root).ok()?.reply().ok()?;
        Some((i32::from(mouse.root_x), i32::from(mouse.root_y)))
    }

    /// The number the server has for `name`.
    fn atom(&self, name: &[u8]) -> Option<u32> {
        Some(self.conn.intern_atom(false, name).ok()?.reply().ok()?.atom)
    }

    /// The text on the clipboard, asked of whichever program has it; `None` when none has
    /// text, or it does not answer in half a second.
    pub(super) fn clipboard(&self) -> Option<String> {
        let conn = &self.conn;
        let (board, utf8) = (self.atom(b"CLIPBOARD")?, self.atom(b"UTF8_STRING")?);
        let answer = self.atom(b"ALPACA_CLIPBOARD")?;
        // the program that has the text writes it onto a window of the one that asks
        let window = if let Some(window) = self.asker.get() {
            window
        } else {
            let window = conn.generate_id().ok()?;
            let root = self.screen().root;
            let (class, made) = (WindowClass::INPUT_ONLY, CreateWindowAux::new());
            conn.create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &made)
                .ok()?;
            self.asker.set(Some(window));
            window
        };
        conn.convert_selection(window, board, utf8, answer, x11rb::CURRENT_TIME)
            .ok()?;
        conn.flush().ok()?;
        for _ in 0..50 {
            match conn.poll_for_event().ok()? {
                Some(Event::SelectionNotify(told)) if told.requestor == window => {
                    if told.property == x11rb::NONE {
                        return None;
                    }
                    let whole = u32::MAX / 4;
                    let read = conn
                        .get_property(true, window, answer, AtomEnum::ANY, 0, whole)
                        .ok()?
                        .reply()
                        .ok()?;
                    return Some(String::from_utf8_lossy(&read.value).into_owned());
                }
                Some(_) => {}
                None => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        None
    }

    /// The window `window` is gone: what was kept of it is forgotten.
    pub(super) fn gone(&self, window: Window) {
        self.kept.borrow_mut().remove(&window);
    }
}
