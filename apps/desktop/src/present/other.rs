// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux, and any other system winit and softbuffer know: the pixels through softbuffer. The
//! windows are opaque for now: a 32-bit visual and a shape for the clicks are to come
//! (PORTING.md, Linux). Popup menus are not shown yet.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use alpaca_app::{Area, MenuItem, Picker};
use winit::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use super::{scale, Part};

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

/// Files the system asks a running app to open: on this system they come on the command
/// line of a new start.
pub(crate) fn accept_files(_opened: Box<dyn Fn()>) {}

/// The files the system asked the app to open since the last call: none here.
pub(crate) fn take_opened() -> Vec<String> {
    Vec::new()
}

/// The menu bar: this system has none for the player, whose menus are popups.
pub(crate) fn menu_bar(_items: &[MenuItem], _picked: Box<dyn Fn(i32)>) {}

/// A window, as the calls here take it.
pub(crate) type Handle = usize;

/// A number for `window`, the same for as long as it lives.
pub(crate) fn handle(window: &Window) -> Handle {
    u64::from(window.id()) as usize
}

/// The pixels of one window.
pub(crate) struct Surface {
    window: Rc<Window>,
    buffer: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// The pixels as last shown, `zoom` times as large.
    pixels: Vec<u32>,
    size: (i32, i32),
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
        }
    }

    /// The window has what shadow the system gives a window without a frame.
    #[allow(clippy::unused_self)]
    pub(crate) fn set_shadow(&mut self, _shadow: bool) {}

    /// Shows `pixels`, `w` by `h`, `zoom` times as large at `frame` on the desktop. Only
    /// `changed` is copied again when the size is the same as before. The opacity is not
    /// shown yet.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        pixels: &[u32],
        w: i32,
        h: i32,
        zoom: i32,
        changed: Option<Part>,
        frame: Area,
        _opacity: i32,
    ) {
        let size = (w * zoom, h * zoom);
        let whole = Part { x: 0, y: 0, w, h };
        let part = if size == self.size {
            changed.unwrap_or(whole)
        } else {
            self.size = size;
            self.pixels = vec![0; (size.0 * size.1).max(0) as usize];
            let _ = self.window.request_inner_size(self::size(size.0, size.1));
            whole
        };
        scale(pixels, w, &mut self.pixels, zoom, part);
        self.place(frame);
        self.update(frame, 100);
    }

    /// Gives the system the pixels as they are.
    pub(crate) fn update(&mut self, _frame: Area, _opacity: i32) {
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

/// Puts the windows in this order, the first at the bottom: not done here yet.
pub(crate) fn order(_bottom_to_top: &[Handle]) {}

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

/// How soon and how near a second press is to make a double click.
pub(crate) fn double_click() -> (Duration, i32) {
    (Duration::from_millis(500), 4)
}

/// Shows `items` as a popup menu and gives the number picked: not done here yet, so none.
pub(crate) fn popup(_items: &[MenuItem], _at: Option<(i32, i32)>, _owner: Handle) -> i32 {
    eprintln!("alpaca: popup menus are not shown on this system yet");
    0
}

/// Tells the listener something: `title`, and `text` under it. On the terminal for now.
pub(crate) fn info(title: &str, text: &str) {
    eprintln!("alpaca: {title}\n{text}");
}

/// Lets the listener pick what `picker` asks for: not done here yet, so nothing.
pub(crate) fn ask(_picker: &Picker, _owner: Handle) -> Vec<String> {
    eprintln!("alpaca: nothing can be picked on this system yet");
    Vec::new()
}

/// The program that opens a file with what the system opens it with, and the one that shows
/// a file in its folder, which here opens the file too.
pub(crate) const OPEN: (&str, &[&str]) = ("xdg-open", &[]);
/// See [`OPEN`].
pub(crate) const REVEAL: (&str, &[&str]) = ("xdg-open", &[]);

/// Takes the window `other` into the group around `main`: nothing to do here, where a window
/// is owned by the main one from the start, or not grouped at all.
pub(crate) fn hold(_main: Handle, _other: Handle) {}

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

/// Gives the keys to `window`.
pub(crate) fn give_keys(window: &Window) {
    window.focus_window();
}

/// The system has no key of its own for the app's next window here: Ctrl+Tab is read from
/// the keys a window gets.
pub(crate) fn take_cycle_key(_pressed: Box<dyn Fn(bool)>) {}

/// Takes the app's windows out of sight: the main window is minimized, and what it owns
/// goes with it.
pub(crate) fn hide(main: &Window) {
    main.set_minimized(true);
}

/// Shows who made the app.
pub(crate) fn about() {
    info("Alpaca", concat!("Version ", env!("CARGO_PKG_VERSION")));
}
