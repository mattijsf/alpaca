// SPDX-License-Identifier: GPL-3.0-or-later

//! A window made inside another one.

use winit::raw_window_handle::RawWindowHandle;
use winit::window::WindowAttributes;

/// `attributes` for a window inside the window `parent` names.
pub(super) fn of(attributes: WindowAttributes, parent: RawWindowHandle) -> WindowAttributes {
    // the handle is that of a window of this app, alive while the caller makes the window
    unsafe { attributes.with_parent_window(Some(parent)) }
}
