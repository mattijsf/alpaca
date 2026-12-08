// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux, and any other system winit and softbuffer know: the pixels through softbuffer.
//! On X a window has the shape of what the skin draws: where the skin is clear, what is
//! behind the window shows and takes the mouse. A pixel that is partly clear lets what is
//! behind it through where the desktop composes its windows, and shows over black where
//! it does not. [`x11`] asks the X server for that and for the order of the windows; [`menu`]
//! shows popup menus, which the app draws; [`ask`] has the boxes that pick files; [`copy`]
//! keeps the text put on the clipboard.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use alpaca_app::{Area, MenuItem, Picker};
use winit::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::{scale, solid_boxes, solid_runs, Edit, Part};

mod ask;
// a window inside another is made from the other's raw handle
#[allow(unsafe_code)]
mod child;
mod copy;
mod ipc;
mod menu;
mod x11;

pub(crate) use menu::{look, popup};

/// A place on the desktop as winit takes it: in pixels here.
pub(crate) fn position(x: i32, y: i32) -> Position {
    PhysicalPosition::new(x, y).into()
}

/// The pixels a point of the desktop is, on a screen that shows everything `scale` times as
/// large: a point here is a pixel.
pub(crate) fn density(_scale: f64) -> f64 {
    1.0
}

/// A size on the desktop as winit takes it: in pixels here.
pub(crate) fn size(w: i32, h: i32) -> Size {
    PhysicalSize::new(w.max(1) as u32, h.max(1) as u32).into()
}

/// What is set before the app starts: nothing here.
pub(crate) fn prepare() {}

/// If another Alpaca instance is already running for this user, forwards `args` over a local
/// Unix socket and returns `true` so this process exits immediately.
pub(crate) fn handoff(args: &[String]) -> bool {
    ipc::handoff(args)
}

/// Starts listening on the single-instance Unix socket so file manager launches reach the running
/// Alpaca instance.
pub(crate) fn accept_files(opened: Box<dyn Fn() + Send>) {
    ipc::accept_files(opened);
}

/// The files forwarded from another Alpaca instance since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    ipc::take_opened()
}

/// The menu bar: this system has none for the player, whose menus are popups.
pub(crate) fn menu_bar(_items: &[MenuItem], _picked: Box<dyn Fn(i32)>) {}

/// A window, as the calls here take it: the number X has for it, and 0 for a window that
/// is not an X window.
pub(crate) type Handle = usize;

/// The number X has for `window`; 0 under Wayland.
pub(crate) fn handle(window: &Window) -> Handle {
    let number = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as usize,
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as usize,
        _ => 0,
    };
    if number != 0 {
        x11::windows_are_x();
    }
    number
}

/// The pixels of one window.
pub(crate) struct Surface {
    window: Rc<Window>,
    buffer: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// The pixels as last shown, `zoom` times as large.
    pixels: Vec<u32>,
    size: (i32, i32),
    /// The stretches of each row of the skin's picture that are not clear, as last seen.
    solid: Vec<Vec<(i32, i32)>>,
    /// The shape the window was last given; `None` for the box it starts as.
    shape: Option<Vec<Part>>,
    /// The percent of the window last asked to show.
    opacity: i32,
}

impl Surface {
    /// The pixels of `window`, to be shown with [`Surface::show`].
    pub(crate) fn new(window: &Rc<Window>) -> Surface {
        let buffer = softbuffer::Context::new(window.clone())
            .and_then(|context| softbuffer::Surface::new(&context, window.clone()))
            .map_err(|error| eprintln!("alpaca: a window cannot show pixels: {error}"))
            .ok();
        Surface {
            window: window.clone(),
            buffer,
            pixels: Vec::new(),
            size: (0, 0),
            solid: Vec::new(),
            shape: None,
            opacity: 100,
        }
    }

    /// Gives the window the shape of what is not clear in `pixels`, `w` a row, when the
    /// rows of `part` changed that. A picture with no clear pixel leaves the window the
    /// box it is.
    fn reshape(&mut self, pixels: &[u32], w: i32, zoom: i32, part: Part) {
        let Some(server) = x11::server() else {
            return;
        };
        let width = w.max(1) as usize;
        let rows = pixels.len() / width;
        self.solid.resize(rows, Vec::new());
        let mut changed = false;
        let last = ((part.y + part.h).max(0) as usize).min(rows);
        for y in (part.y.max(0) as usize)..last {
            let runs = solid_runs(&pixels[y * width..(y + 1) * width]);
            if runs != self.solid[y] {
                self.solid[y] = runs;
                changed = true;
            }
        }
        if !changed {
            return;
        }
        let boxes = solid_boxes(&self.solid, zoom);
        let whole = [Part {
            x: 0,
            y: 0,
            w: w * zoom,
            h: rows as i32 * zoom,
        }];
        let plain = self.shape.is_none() && boxes == whole;
        if !plain && self.shape.as_ref() != Some(&boxes) {
            server.shape(handle(&self.window) as u32, &boxes);
            self.shape = Some(boxes);
        }
    }

    /// The window has what shadow the system gives a window without a frame.
    #[allow(clippy::unused_self)]
    pub(crate) fn set_shadow(&mut self, _shadow: bool) {}

    /// Shows `pixels`, `w` by `h`, `zoom` times as large at `frame` on the desktop. Only
    /// `changed` is copied again when the size is the same as before, and `opacity`
    /// percent of it shows where the desktop composes its windows.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        pixels: &[u32],
        w: i32,
        h: i32,
        zoom: i32,
        changed: Option<Part>,
        frame: Area,
        opacity: i32,
    ) {
        let size = (w * zoom, h * zoom);
        let whole = Part { x: 0, y: 0, w, h };
        let part = if size == self.size {
            changed.unwrap_or(whole)
        } else {
            self.size = size;
            self.pixels = vec![0; (size.0 * size.1).max(0) as usize];
            self.solid.clear();
            let _ = self.window.request_inner_size(self::size(size.0, size.1));
            whole
        };
        self.reshape(pixels, w, zoom, part);
        scale(pixels, w, &mut self.pixels, zoom, part);
        self.place(frame);
        self.update(frame, opacity);
    }

    /// Gives the system the pixels as they are, to show `opacity` percent of.
    pub(crate) fn update(&mut self, _frame: Area, opacity: i32) {
        if opacity != self.opacity {
            self.opacity = opacity;
            if let Some(server) = x11::server() {
                server.opacity(handle(&self.window) as u32, opacity);
            }
        }
        let (Some(surface), Some(w), Some(h)) = (
            self.buffer.as_mut(),
            NonZeroU32::new(self.size.0 as u32),
            NonZeroU32::new(self.size.1 as u32),
        ) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        if let Ok(mut buffer) = surface.buffer_mut() {
            let n = buffer.len().min(self.pixels.len());
            buffer[..n].copy_from_slice(&self.pixels[..n]);
            let _ = buffer.present();
        }
    }

    /// Moves the window to `frame`'s corner.
    pub(crate) fn place(&self, frame: Area) {
        self.window.set_outer_position(position(frame.x, frame.y));
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(server) = x11::server() {
            server.gone(handle(&self.window) as u32);
        }
    }
}

/// Puts the windows in this order, the first at the bottom.
pub(crate) fn order(bottom_to_top: &[Handle]) {
    if let Some(server) = x11::server() {
        let windows: Vec<u32> = bottom_to_top.iter().map(|window| *window as u32).collect();
        server.order(&windows);
    }
}

/// The screens, as winit knows them: the main one first. They are whole screens, with any
/// panels on them.
pub(crate) fn screens(event_loop: &ActiveEventLoop) -> Vec<Area> {
    let main = event_loop.primary_monitor();
    let mut screens: Vec<(bool, Area)> = event_loop
        .available_monitors()
        .map(|monitor| {
            let (at, size) = (monitor.position(), monitor.size());
            let area = Area::new(at.x, at.y, size.width as i32, size.height as i32);
            (main.as_ref() == Some(&monitor), area)
        })
        .collect();
    screens.sort_by_key(|(main, _)| !*main);
    screens.into_iter().map(|(_, area)| area).collect()
}

/// Where the mouse is on the desktop, when the system says; here it does not.
pub(crate) fn cursor() -> Option<(i32, i32)> {
    None
}

/// Where on the desktop what was just dropped on a window fell: where the X server has
/// the mouse, asked for this once.
pub(crate) fn drop_point() -> Option<(i32, i32)> {
    x11::server()?.pointer()
}

/// How soon and how near a second press is to make a double click.
pub(crate) fn double_click() -> (Duration, i32) {
    (Duration::from_millis(500), 4)
}

/// Tells the listener something: `title`, and `text` under it.
pub(crate) fn info(title: &str, text: &str) {
    ask::info(title, text);
}

/// Lets the listener pick what `picker` asks for, and gives `done` what they picked once the
/// panel is gone: paths; nothing when they picked nothing. The panel here waits for its
/// answer before this returns.
pub(crate) fn ask(picker: &Picker, _owner: Handle, done: Box<dyn FnOnce(Vec<String>)>) {
    done(ask::ask(picker));
}

/// The program that opens a file with what the system opens it with, and the one that shows
/// a file in its folder, which here opens the file too.
pub(crate) const OPEN: (&str, &[&str]) = ("xdg-open", &[]);
/// See [`OPEN`].
pub(crate) const REVEAL: (&str, &[&str]) = ("xdg-open", &[]);

/// Takes the window `other` into the group around `main`: a window manager keeps it above
/// `main` and lists the two as one.
pub(crate) fn hold(main: Handle, other: Handle) {
    if let (Some(server), true) = (x11::server(), main != 0 && other != 0) {
        server.goes_with(other as u32, main as u32);
    }
}

/// Lets `other` go from the group around `main` before it moves: nothing to do here, where
/// the system moves no window along with another.
pub(crate) fn let_go(_main: Handle, _other: Handle) {}

/// Shows a window that only shows, as a tooltip does: the keys stay where they are (it was
/// made not to take them), and the mouse goes to what is under it.
pub(crate) fn show_passive(window: &Window) {
    let _ = window.set_cursor_hittest(false);
    window.set_visible(true);
}

/// What a window OpenGL draws in needs before its first frame: nothing here.
pub(crate) fn plain_pixels(_window: &Window) {}

/// The size OpenGL draws at in `window`, in pixels.
pub(crate) fn gl_size(window: &Window) -> (u32, u32) {
    let size = window.inner_size();
    (size.width, size.height)
}

/// Shows `opacity` percent of a window OpenGL draws in over what is behind it: not done here.
pub(crate) fn fade(_window: &Window, _opacity: i32) {}

/// Shows a window OpenGL draws in over one of the skin's: without the keys, and the mouse
/// goes to the skin's window under it.
pub(crate) fn show_over(window: &Window) {
    show_passive(window);
}

/// What a window that shows the app's pixels is made with: on X a visual with a clear
/// channel, so a desktop that composes its windows shows what is behind a pixel that is
/// partly clear. The pixels are as the app has them, each color already times how solid
/// the pixel is.
pub(crate) fn clear(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_transparent(true)
}

/// What a window that only shows, as a tooltip does, is made with: on X it is a window the
/// window manager leaves alone, which would otherwise hand it the keys when it shows.
pub(crate) fn passive(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    attributes
        .with_override_redirect(true)
        .with_x11_window_type(vec![WindowType::Tooltip])
}

/// What a window OpenGL draws in over a part of `host` is made with. On X it is a window
/// inside `host`, at `inside` from its corner: it moves with `host`, has its shape and is
/// none of the window manager's. Elsewhere it is a window at `frame` on the desktop.
pub(crate) fn over(
    attributes: WindowAttributes,
    host: &Window,
    frame: Area,
    inside: (i32, i32),
) -> WindowAttributes {
    let attributes = attributes.with_position(over_place(frame, inside));
    match host.window_handle() {
        Ok(inside_of) if handle(host) != 0 => child::of(attributes, inside_of.as_raw()),
        _ => attributes,
    }
}

/// Where such a window goes: `inside` its host on X, `frame` on the desktop elsewhere.
pub(crate) fn over_place(frame: Area, inside: (i32, i32)) -> Position {
    if x11::server().is_some() {
        position(inside.0, inside.1)
    } else {
        position(frame.x, frame.y)
    }
}

/// Gives the keys to `window`.
pub(crate) fn give_keys(window: &Window) {
    window.focus_window();
}

/// The system keeps no key from a window here: Ctrl+Tab and the keys that edit a field are
/// read from the keys a window gets.
pub(crate) fn take_keys(_cycle: Box<dyn Fn(bool)>, _edit: Box<dyn Fn(Edit)>) {}

/// Says whether the window the keys go to has a field being typed in: nothing to do here.
pub(crate) fn typing(_on: bool) {}

/// The text on the clipboard, when it holds text and the windows are X windows.
pub(crate) fn clipboard() -> Option<String> {
    x11::server()?.clipboard()
}

/// Puts `text` on the clipboard, when the windows are X windows.
pub(crate) fn set_clipboard(text: &str) {
    if x11::server().is_some() {
        copy::copy(text);
    }
}

/// Takes the app's windows out of sight: the main window is minimized, and what it owns
/// goes with it.
pub(crate) fn hide(main: &Window) {
    main.set_minimized(true);
}

/// Shows who made the app.
pub(crate) fn about() {
    info("Alpaca", concat!("Version ", env!("CARGO_PKG_VERSION")));
}

/// Linux relies on `LC_ALL`, `LC_MESSAGES`, and `LANG`, checked by [`super::system_locale`].
pub(crate) fn platform_locale() -> Option<String> {
    None
}
