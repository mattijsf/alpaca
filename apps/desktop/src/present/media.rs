// SPDX-License-Identifier: GPL-3.0-or-later

//! The song in the system's media controls, and the keys those send back: Control Center,
//! the lock screen and the keyboard's play, next and previous on a Mac, the media overlay
//! on Windows, a desktop's media controls on Linux. Each system's module has the same three
//! functions: `take_media_keys`, `media_window` and `tell_now_playing`.

use std::sync::Arc;

use alpaca_app::MediaKey;

/// What is called for each key the system sends, on whichever thread the system uses.
pub(crate) type Pressed = Arc<dyn Fn(MediaKey) + Send + Sync>;

#[cfg(target_os = "macos")]
// the Mac's media controls are Objective-C
#[allow(unsafe_code)]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) use mac::*;

#[cfg(windows)]
mod smtc;
#[cfg(windows)]
pub(crate) use smtc::*;

#[cfg(not(any(windows, target_os = "macos")))]
mod mpris;
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) use mpris::*;

/// The controls belong to the app as a whole here, not to a window.
#[cfg(not(windows))]
pub(crate) fn media_window(_window: crate::present::Handle) {}
