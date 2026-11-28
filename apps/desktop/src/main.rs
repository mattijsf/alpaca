// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca for Windows and Linux: the shell around `alpaca_core`'s app.
//!
//! The app decides everything; this shows its windows where it says, hands it the mouse and
//! the keys, and does what it asks that only the system can do. winit gives the windows and
//! the events on both systems; [`present`] shows the pixels, which is the one part written for
//! each: layered windows on Windows, softbuffer elsewhere.

#![deny(unsafe_code)]
// no console window on Windows; what the app reports still goes to a redirected stderr
#![windows_subsystem = "windows"]

mod keys;
mod present;
mod shell;

use std::path::PathBuf;

use winit::event_loop::EventLoop;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("alpaca: no windows can be shown here: {error}");
            std::process::exit(1);
        }
    };
    let mut shell = shell::Shell::new(args, resources());
    if let Err(error) = event_loop.run_app(&mut shell) {
        eprintln!("alpaca: {error}");
        std::process::exit(1);
    }
}

/// The folder of what comes with the app: `resources` beside the program, or the core's own
/// folder in the repository for a program run from where it was built.
fn resources() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("resources")));
    match beside {
        Some(dir) if dir.is_dir() => dir,
        _ => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/resources"),
    }
}
