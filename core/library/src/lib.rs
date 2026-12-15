// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca's Media Library: every song the listener has, by artist, album and genre, searched
//! as one types, for hundreds of thousands of tracks.
//!
//! The index is one SQLite file ([`Index`]). Nothing of it is read into memory whole: a
//! window asks for the rows it shows ([`Index::tracks`], [`Index::artists`] and the like),
//! and every such question is answered from an index of the file in well under a
//! millisecond, whatever the size of the library.
//!
//! Beside the listener's files the index keeps what music sources have, a [`Catalog`]
//! each. Among all the music an album shows once: the files' copy before a catalog's, and
//! the catalogs in the order a scan is told them. A view of one catalog alone, or of the
//! files alone ([`View::within`]), has all of it.
//!
//! That works because every track has its place in the library's own order (album artist,
//! album, disc, track) as a number, 1 for the first: a page of the list is a range of
//! places, and the words of every track are filed under its place, so what a search finds
//! comes out in the list's order with no sorting. The places are worked out again after a
//! scan that changed something ([`scan::scan`]), which is where the time goes instead:
//! some seconds for 300,000 tracks, on the thread that scans.
//!
//! The crate reads no tags and starts no thread: a scan is handed a function that reads a
//! file, and runs on the thread that calls it. Two [`Index`]es of the same file, one that
//! scans and one that a window asks, do not wait for each other.
//!
//! ```
//! use alpaca_library::{Index, Scope, View};
//!
//! let index = Index::in_memory()?;
//! assert_eq!(index.count(&View::of(Scope::All))?, 0);
//! # Ok::<(), String>(())
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod ask;
mod catalogs;
mod gone;
mod groups;
mod guess;
mod kept;
mod names;
mod order;
pub mod scan;
mod schema;

pub use ask::{Group, Scope, Sort, Track, View, FILES};
pub use groups::{By, Kind};
pub use guess::guess;
pub use schema::Index;

/// What is known of a file or of a source's track before it is filed: what its tags say,
/// or what its place among the folders suggests. Empty text and 0 stand for not known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// The song's title.
    pub title: String,
    /// Who plays it.
    pub artist: String,
    /// The album it is on.
    pub album: String,
    /// Who the album is by, when that is said apart from the song's artist.
    pub album_artist: String,
    /// Its genre.
    pub genre: String,
    /// The year it came out.
    pub year: i32,
    /// Its number on the album.
    pub track: i32,
    /// The disc of the album it is on.
    pub disc: i32,
    /// Its length in milliseconds.
    pub length_ms: i32,
    /// When the listener got it, in seconds since 1970, where a catalog says so of a
    /// track: it then joined the library at that time and not when a scan first listed
    /// it. A file joins when a scan finds it.
    pub added: i64,
    /// The folder the track lives in, where a catalog says so (such as a phone's media
    /// index); empty when the catalog does not name one.
    pub folder: String,
    /// Listener rating on a `0..=100` scale; `0` when unrated or unknown.
    pub rating: u8,
}

/// Music from somewhere else than the listener's folders, filed beside it: what a music
/// source has. The index keeps a list of its tracks, so they show and are found while the
/// catalog itself is slow or away.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    /// What it is known by between scans.
    pub key: String,
    /// What it is called.
    pub name: String,
    /// What the location of each of its tracks starts with; the track's id there follows.
    pub place: String,
    /// A text the catalog gives that stays the same while all it has is as it was; empty
    /// when it gives none. A catalog whose stamp is the one it had when it was last
    /// listed whole is not listed again.
    pub stamp: String,
}

/// Who an album with songs by several artists is by, when no tag says.
pub const VARIOUS: &str = "Various Artists";

/// SQLite's error as the text the crate's calls give.
#[expect(
    clippy::needless_pass_by_value,
    reason = "it is what map_err hands over"
)]
fn said(error: rusqlite::Error) -> String {
    error.to_string()
}
