// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library as the core draws it: a window of [`alpaca_ui::browser`] over the
//! index ([`alpaca_library`]) and the music sources ([`alpaca_shelves`]). It keeps what is
//! picked and searched, lays the window out for the place picked, asks the index for the
//! rows that show and the sources for what the index does not hold, and the host's reader
//! for the covers of the albums in sight ([`Covers`]).
//!
//! A shell hosts it: the desktop's app shows it as one of its windows, a phone as its
//! screen. The host hands it the index, the sources and the presses, and draws what it
//! lays out; playing what is picked is the host's.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod again;
mod art;
mod beyond;
mod covers;
mod laid;
mod leads;
mod screen;
mod window;

pub use again::Keep;
pub use art::Art;
pub use beyond::Found;
pub use covers::{Answer, Ask, Covers, Read, Reader, Where};
pub use laid::Col;
pub use screen::{Asked, Painted, Pictures, Sources};
pub use window::{
    named, some, Pages, Window, ADD_FOLDER, BROADLY, FRAME, MOST, NARROWED_BY, OPEN, PLACE, REFRESH,
};

/// What the cover of something the index does not hold is kept by: an album or a track
/// a source named, by the source's id and the name it gave. Less than 0, where the
/// index's albums count from 1.
pub fn key(source: &str, what: &str) -> i64 {
    // FNV-1a over both, a line end between them
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source.bytes().chain(*b"\n").chain(what.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    -((hash >> 1) as i64) - 1
}
