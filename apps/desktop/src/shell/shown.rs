// SPDX-License-Identifier: GPL-3.0-or-later

//! One of the skin's windows on the desktop, and how it is made.

use std::rc::Rc;

use alpaca_app::Area;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Icon, Window, WindowAttributes, WindowLevel};

use crate::present::{self, Surface};

/// One of the skin's windows as it shows.
pub(super) struct Shown {
    pub(super) window: Rc<Window>,
    pub(super) surface: Surface,
    /// Where it is on the desktop, as last placed.
    pub(super) frame: Area,
    /// The skin's count of its drawings, as last shown; 0 for never.
    pub(super) generation: u64,
    /// Set once it has shown pixels and is in sight.
    pub(super) visible: bool,
    /// How much of it shows over what is behind, in percent, as the app last said.
    pub(super) opacity: i32,
    /// Whether it only shows, as a tooltip does: it takes no mouse and no keys.
    pub(super) passive: bool,
}

/// A window for one of the skin's at `frame`: no frame of the system's, out of sight until it
/// has its pixels. The others are owned by the main window, as Winamp's are: they have no
/// button on the taskbar, and are minimized and come back with it.
pub(super) fn make_window(
    event_loop: &ActiveEventLoop,
    frame: Area,
    on_top: bool,
    owner: Option<present::Handle>,
    passive: bool,
    icon: Option<Icon>,
) -> Option<Shown> {
    let attributes = WindowAttributes::default()
        .with_title("Alpaca")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_active(!passive)
        .with_window_icon(icon.filter(|_| !passive))
        .with_window_level(level(on_top || passive))
        .with_position(present::position(frame.x, frame.y))
        .with_inner_size(present::size(frame.w, frame.h));
    let attributes = present::clear(owned_by(attributes, owner));
    let attributes = if passive {
        present::passive(attributes)
    } else {
        attributes
    };
    let window = match event_loop.create_window(attributes) {
        Ok(window) => Rc::new(window),
        Err(error) => {
            eprintln!("alpaca: a window did not open: {error}");
            return None;
        }
    };
    let surface = Surface::new(&window);
    Some(Shown {
        window,
        surface,
        frame,
        generation: 0,
        visible: false,
        opacity: 100,
        passive,
    })
}

#[cfg(windows)]
fn owned_by(attributes: WindowAttributes, owner: Option<present::Handle>) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    match owner {
        Some(owner) => attributes.with_owner_window(owner),
        None => attributes,
    }
}

// not grouped elsewhere yet
#[cfg(not(windows))]
fn owned_by(attributes: WindowAttributes, _owner: Option<present::Handle>) -> WindowAttributes {
    attributes
}

pub(super) fn level(on_top: bool) -> WindowLevel {
    if on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}
