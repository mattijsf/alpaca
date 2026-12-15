// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca for Windows and Linux: the shell around the app (`alpaca_app`).
//!
//! The app decides everything; this shows its windows where it says, hands it the mouse and
//! the keys, and does what it asks that only the system can do. winit gives the windows and
//! the events on both systems; [`present`] shows the pixels, which is the one part written for
//! each: layered windows on Windows, a layer and the system's menus on the Mac, softbuffer
//! elsewhere.

#![deny(unsafe_code)]
// no console window on Windows; what the app reports still goes to a redirected stderr
#![windows_subsystem = "windows"]

mod avs;
mod keys;
mod milkdrop;
mod present;
mod shell;

use std::path::{Path, PathBuf};

use winit::error::EventLoopError;
use winit::event_loop::EventLoop;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if present::handoff(&args) {
        return;
    }
    present::prepare();
    let event_loop = match event_loop() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("alpaca: no windows can be shown here: {error}");
            std::process::exit(1);
        }
    };
    let wake = event_loop.create_proxy();
    present::accept_files(Box::new(move || {
        let _ = wake.send_event(shell::Wake::Opened);
    }));
    let wake = event_loop.create_proxy();
    present::take_media_keys(std::sync::Arc::new(move |key| {
        let _ = wake.send_event(shell::Wake::Media(key));
    }));
    let (wake, also) = (event_loop.create_proxy(), event_loop.create_proxy());
    present::take_keys(
        Box::new(move |back| {
            let _ = wake.send_event(shell::Wake::Cycle(back));
        }),
        Box::new(move |edit| {
            let _ = also.send_event(shell::Wake::Edit(edit));
        }),
    );
    let mut shell = shell::Shell::new(args, resources(), event_loop.create_proxy());
    if let Err(error) = event_loop.run_app(&mut shell) {
        eprintln!("alpaca: {error}");
        std::process::exit(1);
    }
}

/// The event loop, which the menu bar's picks wake.
#[cfg(windows)]
fn event_loop() -> Result<EventLoop<shell::Wake>, EventLoopError> {
    EventLoop::with_user_event().build()
}

/// The event loop on Linux: X (and `XWayland` on a Wayland desktop) whenever an X display is
/// there, where a window can be placed, shaped and ordered; Wayland otherwise.
#[cfg(not(any(windows, target_os = "macos")))]
fn event_loop() -> Result<EventLoop<shell::Wake>, EventLoopError> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let mut builder = EventLoop::with_user_event();
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("WINIT_UNIX_BACKEND").is_none() {
        builder.with_x11();
    }
    builder.build()
}

/// The event loop, which the menu bar's picks wake. The menu bar is the app's own, not the
/// one winit would make.
#[cfg(target_os = "macos")]
fn event_loop() -> Result<EventLoop<shell::Wake>, EventLoopError> {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    EventLoop::with_user_event()
        .with_default_menu(false)
        .build()
}

/// The folder of what comes with the app: `resources` beside the program, the `Resources`
/// of a Mac's app bundle, or the core's own folder in the repository for a program run from
/// where it was built.
fn resources() -> PathBuf {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let found = folder.and_then(|dir| {
        [dir.join("resources"), dir.join("../Resources")]
            .into_iter()
            .find(|resources| resources.join("skins").is_dir())
    });
    found.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/resources"))
}
