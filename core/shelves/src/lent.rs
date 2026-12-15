// SPDX-License-Identifier: GPL-3.0-or-later

//! What a music source says, as a library lists it beside what the index holds.

use alpaca_library::Track;

use crate::Shelf;

/// A source's track as a list has it, played from its place at the source `shelf`.
pub(crate) fn track(shelf: &Shelf, track: &alpaca_sources::Track) -> Track {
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
        rating: track.rating,
        album_id: 0,
    }
}

/// Whether the two names are one, however they are capitalized.
pub(crate) fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// Whether every word of `typed` is in the track's title, artist or album.
pub(crate) fn has(track: &alpaca_sources::Track, typed: &str) -> bool {
    let all = format!("{} {} {}", track.title, track.artist, track.album).to_lowercase();
    let typed = typed.to_lowercase();
    typed.split_whitespace().all(|word| all.contains(word))
}

#[cfg(test)]
mod tests {
    use super::{has, same, track};
    use crate::Shelf;

    fn mist() -> alpaca_sources::Track {
        alpaca_sources::Track {
            id: "s1".into(),
            title: "Mist".into(),
            artist: "Sky".into(),
            album: "Clouds".into(),
            length_ms: 200_000,
            number: 3,
            year: 1999,
            genre: "Ambient".into(),
            ..alpaca_sources::Track::default()
        }
    }

    #[test]
    fn a_sources_track_is_listed_at_its_place_there() {
        let shop = Shelf {
            row: 3,
            key: "shop".into(),
            name: "The Shop".into(),
        };
        let listed = track(&shop, &mist());
        assert_eq!(listed.location, "source:shop/s1");
        assert_eq!((listed.source, listed.id, listed.album_id), (3, 0, 0));
        let said = (
            listed.title.as_str(),
            listed.artist.as_str(),
            listed.album.as_str(),
        );
        assert_eq!(said, ("Mist", "Sky", "Clouds"));
        assert_eq!(
            (listed.track, listed.year, listed.length_ms),
            (3, 1999, 200_000)
        );
        assert_eq!((listed.genre.as_str(), listed.plays), ("Ambient", 0));
    }

    #[test]
    fn a_track_has_what_is_typed_when_every_word_is_in_it_somewhere() {
        assert!(has(&mist(), "clou MIST") && has(&mist(), ""));
        assert!(!has(&mist(), "mist rain"));
        assert!(same("The Band", "the band") && !same("The Band", "The Bands"));
    }
}
