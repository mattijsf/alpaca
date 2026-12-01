// SPDX-License-Identifier: GPL-3.0-or-later

//! What a music source says, as a library lists it beside what the index holds.

use alpaca_library::Track;

use crate::Shelf;

/// A source's track as a list has it, played from its place at the source `shelf`.
pub fn track(shelf: &Shelf, track: &alpaca_sources::Track) -> Track {
    let location = alpaca_sources::address(&shelf.key, &track.id);
    Track {
        id: 0,
        location: location.to_string_lossy().into_owned(),
        source: shelf.row,
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        genre: track.genre.clone(),
        year: track.year,
        track: track.number,
        length_ms: track.length_ms,
        plays: 0,
        album_id: 0,
    }
}

/// Whether the two names are one, however they are capitalized.
pub fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// Whether every word of `typed` is in the track's title, artist or album.
pub fn has(track: &alpaca_sources::Track, typed: &str) -> bool {
    let all = format!("{} {} {}", track.title, track.artist, track.album).to_lowercase();
    let typed = typed.to_lowercase();
    typed.split_whitespace().all(|word| all.contains(word))
}
