// SPDX-License-Identifier: GPL-3.0-or-later

//! One of the skin's windows on the desktop, and how it is made.

use std::rc::Rc;
use std::time::Instant;

use alpaca_app::Area;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Icon, Window, WindowAttributes, WindowLevel};

use super::groups::Composite;
use crate::present::{self, Surface};

/// One OS window as it shows: either a connected group of docked skin windows, or one
/// standalone app window.
pub(super) struct Shown {
    pub(super) window: Rc<Window>,
    pub(super) surface: Surface,
    /// Where it is on the desktop, as last placed.
    pub(super) frame: Area,
    /// Actual OS window position last reported by `WindowEvent::Moved` (tracks WM clamping).
    pub(super) os_pos: Option<(i32, i32)>,
    /// Composited pixel buffer and per-member generations, as last shown.
    pub(super) composite: Composite,
    /// Set once it has shown pixels and is in sight.
    pub(super) visible: bool,
    /// On X11, set while a newly mapped window stays at opacity 0 awaiting its first
    /// `RedrawRequested` (`Expose`) so pixels are painted before revealing and before any
    /// host cluster shrinks underneath.
    pub(super) staging: Option<Instant>,
    /// How much of it shows over what is behind, in percent, as the app last said.
    pub(super) opacity: i32,
    /// Whether it only shows, as a tooltip does: it takes no mouse and no keys.
    pub(super) passive: bool,
}

/// How an OS window participates in focus and compositor animations.
#[derive(Clone, Copy)]
pub(super) enum WindowKind {
    /// Normal app/main window.
    Normal,
    /// Detached secondary skin window (`WindowType::Utility` on X11, skipping open/close
    /// animations); `active` controls whether mapping requests immediate keyboard focus.
    Utility { active: bool },
    /// Tooltip-like overlay that takes neither mouse nor keys.
    Passive,
}

/// A window for one of the skin's at `frame`: no frame of the system's, out of sight until it
/// has its pixels. The others are owned by the main window, as Winamp's are: they have no
/// button on the taskbar, and are minimized and come back with it.
pub(super) fn make_window(
    event_loop: &ActiveEventLoop,
    frame: Area,
    on_top: bool,
    owner: Option<present::Handle>,
    kind: WindowKind,
    icon: Option<Icon>,
) -> Option<Shown> {
    let passive = matches!(kind, WindowKind::Passive);
    let active = match kind {
        WindowKind::Normal => true,
        WindowKind::Utility { active } => active,
        WindowKind::Passive => false,
    };
    let attributes = WindowAttributes::default()
        .with_title("Alpaca")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_active(active)
        .with_window_icon(icon.filter(|_| !passive))
        .with_window_level(level(on_top || passive))
        .with_position(present::position(frame.x, frame.y))
        .with_inner_size(present::size(frame.w, frame.h));
    let attributes = present::clear(present::owned_by(attributes, owner));
    let attributes = match kind {
        WindowKind::Passive => present::passive(attributes),
        WindowKind::Utility { .. } => present::utility(attributes),
        WindowKind::Normal => attributes,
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
        os_pos: None,
        composite: Composite::default(),
        visible: false,
        staging: None,
        opacity: 100,
        passive,
    })
}

pub(super) fn level(on_top: bool) -> WindowLevel {
    if on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}
