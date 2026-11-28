// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux, and any other system winit and softbuffer know: the pixels through softbuffer. The
//! windows are opaque for now: a 32-bit visual and a shape for the clicks are to come
//! (PORTING.md, Linux). Popup menus are not shown yet.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use alpaca_core::app::{Area, MenuItem};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use super::{scale, Part};

/// A window, as the calls here take it.
pub type Handle = usize;

/// A number for `window`, the same for as long as it lives.
pub fn handle(window: &Window) -> Handle {
    u64::from(window.id()) as usize
}

/// The pixels of one window.
pub struct Surface {
    window: Rc<Window>,
    buffer: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// The pixels as last shown, `zoom` times as large.
    pixels: Vec<u32>,
    size: (i32, i32),
}

impl Surface {
    /// The pixels of `window`, to be shown with [`Surface::show`].
    pub fn new(window: &Rc<Window>) -> Surface {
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

    /// Shows `pixels`, `w` by `h`, `zoom` times as large at `frame` on the desktop. Only
    /// `changed` is copied again when the size is the same as before. The opacity is not
    /// shown yet.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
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
            let _ = self
                .window
                .request_inner_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
            whole
        };
        scale(pixels, w, &mut self.pixels, zoom, part);
        self.place(frame);
        self.update(frame, 100);
    }

    /// Gives the system the pixels as they are.
    pub fn update(&mut self, _frame: Area, _opacity: i32) {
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
    pub fn place(&self, frame: Area) {
        self.window
            .set_outer_position(PhysicalPosition::new(frame.x, frame.y));
    }
}

/// Puts the windows in this order, the first at the bottom: not done here yet.
pub fn order(_bottom_to_top: &[Handle]) {}

/// The screens, as winit knows them: the main one first. They are whole screens, with any
/// panels on them.
pub fn screens(event_loop: &ActiveEventLoop) -> Vec<Area> {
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
pub fn cursor() -> Option<(i32, i32)> {
    None
}

/// How soon and how near a second press is to make a double click.
pub fn double_click() -> (Duration, i32) {
    (Duration::from_millis(500), 4)
}

/// Shows `items` as a popup menu and gives the number picked: not done here yet, so none.
pub fn popup(_items: &[MenuItem], _at: Option<(i32, i32)>, _owner: Handle) -> i32 {
    eprintln!("alpaca: popup menus are not shown on this system yet");
    0
}

/// Tells the listener something went wrong.
pub fn message(text: &str) {
    eprintln!("alpaca: {text}");
}
