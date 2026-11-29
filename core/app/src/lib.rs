// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca for the desktop, less what only a system can do: the app, the player and the skin
//! engine's host, the same on macOS, Windows and Linux.
//!
//! - [`app`] is the app itself: its command line, its menu, what each command does, what it
//!   keeps between runs. A shell written in Rust starts here.
//! - [`skin`] runs a skin in the walkit engine with its windows set out apart, [`host`]
//!   decodes its pictures and fonts, [`fonts`] finds Arial and Tahoma, and [`render`] draws
//!   each window into a buffer of pixels.
//! - [`panel`] is a window of controls the core draws itself, as the Preferences are.
//! - [`player`] is the playlist, decoding and the audio output; [`dsp`] the effects.
//! - [`sources`] is music from somewhere else than a file: a program that lists its tracks
//!   and hands over their sound.
//! - [`settings`] is the file kept between runs, [`vis`] the Visualizer's presets.
//! - [`ffi`] is the same as a C interface (`include/alpaca_core.h`), for a shell in another
//!   language. It is the only module with unsafe code.
//!
//! The engine is not shared across threads: everything but the audio runs on the thread the
//! shell calls from. ENGINEERING.md in the repository has the rules.

#![warn(missing_docs)]
#![deny(unsafe_code)]

pub mod app;
pub use alpaca_audio as audio;
// until every user names the crate itself
pub use alpaca_dsp as dsp;
#[allow(unsafe_code)]
pub mod ffi;
pub use alpaca_player as player;
pub use alpaca_skin as skin;
pub use alpaca_skin::{fonts, host, render};
pub use alpaca_ui as ui;
pub use alpaca_ui::{paint, panel, text};
pub mod settings;
pub use alpaca_sources as sources;
pub mod vis;
