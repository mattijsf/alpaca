// SPDX-License-Identifier: GPL-3.0-or-later

//! The audio device as the player needs it: the one part of playing that differs from
//! system to system, so it is not in the player. Whoever makes the player hands it a way to
//! open the system's device ([`Open`]).
//!
//! A [`Device`] is opened for a sample rate with something to fill its blocks: stereo, 32-bit
//! float, left and right in turn, at that rate. It calls it on the audio thread while it is
//! started, and not at all while it is stopped.

/// Fills a block: as many samples as it has room for, left and right in turn.
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;

/// An open audio device.
pub trait Device {
    /// Starts it; false when it did not start.
    fn start(&mut self) -> bool;
    /// Stops it: no callback, no wakeups.
    fn stop(&mut self);
}

/// Opens the system's default output for stereo float at a sample rate, filled by a [`Fill`];
/// or says why it did not open.
pub type Open = fn(u32, Fill) -> Result<Box<dyn Device>, String>;
