// SPDX-License-Identifier: GPL-3.0-or-later

//! What a Media Library shows beside its index, with no window in it: the places a
//! listener looks at the library from and the tracks each has ([`Place`], [`side_rows`]),
//! what is asked of the music sources while a library shows and what they answered
//! ([`Asks`]), a source's track as the library lists it ([`lent`]), and what the place of
//! the tracks says while it is empty ([`note`]).
//!
//! A window lays these out and draws them, as the desktop's does in `alpaca-app`; it
//! does not decide what a place holds.
//!
//! ```
//! use alpaca_shelves::{side_rows, Place, SideRow};
//!
//! // a library of files alone has no sources down its side, and no playlists
//! let rows = side_rows(&[], &[], &[]);
//! assert!(rows.contains(&SideRow::At(Place::Audio, "Music".into())));
//! assert!(!rows.iter().any(|row| matches!(row, SideRow::At(Place::Playlists, _))));
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod asks;
pub mod lent;
mod notes;
mod places;

pub use asks::{Asks, Spawn};
pub use notes::{note, Asked};
pub use places::{shelves, side_rows, Place, Shelf, SideRow};
