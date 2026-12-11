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
    AtomEnum, ClientMessageEvent, ClipOrdering, ConfigureWindowAux, ConnectionExt as _,
    CreateWindowAux, EventMask, PropMode, Rectangle, Screen, StackMode, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::present::Part;
use alpaca_app::Area;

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
    /// Cached `_NET_WORKAREA` (or root window bounds fallback) from the most recent query.
    bounds: Cell<Option<Area>>,
    /// Cached per-monitor work areas from [`crate::present::other::screens`].
    screens: RefCell<Vec<Area>>,
    /// Cached `_GTK_FRAME_EXTENTS` atom so off-screen moves never pay an `intern_atom` round-trip.
    gtk_frame_extents: OnceCell<Option<u32>>,
    /// Cached `_NET_ACTIVE_WINDOW` atom for focusing X11 windows reliably across composited WMs.
    net_active_window: OnceCell<Option<u32>>,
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
                    bounds: Cell::new(None),
                    screens: RefCell::default(),
                    gtk_frame_extents: OnceCell::new(),
                    net_active_window: OnceCell::new(),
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

    /// Waits for the X server to process all queued requests on this connection (used when a
    /// property update must be visible before a request sent on winit's separate connection).
    pub(super) fn sync(&self) {
        let _ = self
            .conn
            .get_input_focus()
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        while let Ok(Some(_)) = self.conn.poll_for_event() {}
    }

    /// Sets `_GTK_FRAME_EXTENTS` `(left, right, top, bottom)` on `window` without flushing.
    fn write_frame_extents(&self, window: Window, extents: [u32; 4]) {
        let Some(atom) = *self
            .gtk_frame_extents
            .get_or_init(|| self.atom(b"_GTK_FRAME_EXTENTS"))
        else {
            return;
        };
        let _ = self.conn.change_property32(
            PropMode::REPLACE,
            window,
            atom,
            AtomEnum::CARDINAL,
            &extents,
        );
    }

    /// Updates `_GTK_FRAME_EXTENTS` and syncs the connection so a subsequent resize on winit's
    /// connection sees the updated extents.
    pub(super) fn set_frame_extents(&self, window: Window, extents: [u32; 4]) {
        self.write_frame_extents(window, extents);
        self.sync();
    }

    /// Atomically updates `_GTK_FRAME_EXTENTS` (when `extents` is `Some`) and sends
    /// `ConfigureWindow(x, y, w, h)` on the same X11 connection so Mutter moves the window past
    /// `_NET_WORKAREA` edges without clamping or intermediate resizes.
    pub(super) fn place_with_extents(
        &self,
        window: Window,
        frame: Area,
        extents: Option<[u32; 4]>,
    ) {
        if let Some(extents) = extents {
            self.write_frame_extents(window, extents);
        }
        let aux = ConfigureWindowAux::new()
            .x(frame.x)
            .y(frame.y)
            .width(frame.w.max(1) as u32)
            .height(frame.h.max(1) as u32);
        let _ = self.conn.configure_window(window, &aux);
        self.done();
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

    /// Requests keyboard focus for `window` via `_NET_ACTIVE_WINDOW` directly on the X server,
    /// bypassing `winit`'s `VisibilityNotify` gate that silently drops `focus_window()` under
    /// composited X11 window managers such as `xfwm4`.
    pub(super) fn focus(&self, window: Window) {
        let Some(atom) = *self
            .net_active_window
            .get_or_init(|| self.atom(b"_NET_ACTIVE_WINDOW"))
        else {
            return;
        };
        let event = ClientMessageEvent::new(32, window, atom, [1, x11rb::CURRENT_TIME, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.screen().root, mask, event);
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
        if let (Some(state), Some(skip_bar), Some(skip_pager)) = (
            self.atom(b"_NET_WM_STATE"),
            self.atom(b"_NET_WM_STATE_SKIP_TASKBAR"),
            self.atom(b"_NET_WM_STATE_SKIP_PAGER"),
        ) {
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                window,
                state,
                AtomEnum::ATOM,
                &[skip_bar, skip_pager],
            );
        }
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

    /// The part of the desktop that docks and top bars leave free for windows, from
    /// `_NET_WORKAREA` on the current desktop; `None` when the window manager does not set it.
    pub(super) fn work_area(&self) -> Option<Area> {
        let work = self.atom(b"_NET_WORKAREA")?;
        let root = self.screen().root;
        let reply = self
            .conn
            .get_property(false, root, work, AtomEnum::CARDINAL, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        let values: Vec<u32> = reply.value32()?.collect();
        let desktop = self
            .atom(b"_NET_CURRENT_DESKTOP")
            .and_then(|atom| {
                self.conn
                    .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 1)
                    .ok()?
                    .reply()
                    .ok()?
                    .value32()?
                    .next()
            })
            .unwrap_or(0) as usize;
        let at = desktop * 4;
        let slice = values.get(at..at + 4).or_else(|| values.get(0..4))?;
        let (x, y, w, h) = (
            slice[0] as i32,
            slice[1] as i32,
            slice[2] as i32,
            slice[3] as i32,
        );
        let result = (w > 0 && h > 0).then_some(Area::new(x, y, w, h));
        if result.is_some() {
            self.bounds.set(result);
        }
        result
    }

    /// The usable area of the desktop right now: `_NET_WORKAREA` when the window manager sets
    /// it, else the live root window size (which follows screen resizes, unlike `screen()`).
    pub(super) fn bounds(&self) -> Area {
        if let Some(work) = self.work_area() {
            return work;
        }
        let screen = self.screen();
        let area = self
            .conn
            .get_geometry(screen.root)
            .ok()
            .and_then(|asked| asked.reply().ok())
            .map_or_else(
                || {
                    Area::new(
                        0,
                        0,
                        i32::from(screen.width_in_pixels),
                        i32::from(screen.height_in_pixels),
                    )
                },
                |reply| Area::new(0, 0, i32::from(reply.width), i32::from(reply.height)),
            );
        self.bounds.set(Some(area));
        area
    }

    /// The last usable desktop area observed (`_NET_WORKAREA`, falling back to root bounds when
    /// a WM like `KWin` leaves `_NET_WORKAREA` unset), avoiding an X11 round-trip per motion frame.
    pub(super) fn cached_bounds(&self) -> Area {
        self.bounds.get().unwrap_or_else(|| self.bounds())
    }

    /// Updates the cached per-monitor work areas (called when `present::screens` refreshes).
    pub(super) fn set_screens(&self, screens: &[Area]) {
        let mut stored = self.screens.borrow_mut();
        stored.clear();
        stored.extend_from_slice(screens);
    }

    /// Runs `f` with the cached per-monitor work areas (falling back to `[cached_bounds()]`
    /// before `screens` has been populated).
    pub(super) fn with_screens<R>(&self, f: impl FnOnce(&[Area]) -> R) -> R {
        let stored = self.screens.borrow();
        if stored.is_empty() {
            drop(stored);
            f(&[self.cached_bounds()])
        } else {
            f(&stored)
        }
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
