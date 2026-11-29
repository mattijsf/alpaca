// SPDX-License-Identifier: GPL-3.0-or-later

//! The system's audio device, for the player ([`alpaca_player::device`]).
//!
//! - On macOS it is the default output unit (`coreaudio`), which converts the song's
//!   sample rate for the device itself.
//! - Everywhere else it is the `cpal` crate (`portable`): WASAPI on Windows, ALSA on Linux.
//!   A song at another rate than the device's is converted here.
//!
//! The feature `portable-output` takes the portable one on macOS too, so that it can be built,
//! run and measured on a Mac.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

use alpaca_player::device::{Device, Fill};

#[cfg(all(target_os = "macos", not(feature = "portable-output")))]
mod coreaudio;
#[cfg(all(target_os = "macos", not(feature = "portable-output")))]
use coreaudio::Output;

#[cfg(any(not(target_os = "macos"), feature = "portable-output"))]
mod portable;
#[cfg(any(not(target_os = "macos"), feature = "portable-output"))]
use portable::Output;

pub mod resample;

/// Opens the system's default output for stereo float at `sample_rate`, filled by `fill`.
///
/// # Errors
/// Says why the device did not open.
pub fn open(sample_rate: u32, fill: Fill) -> Result<Box<dyn Device>, String> {
    Ok(Box::new(Output::open(sample_rate, fill)?))
}
