// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app asks of the index, each question a packed buffer and each answer one, with
//! no JNI in it.
//!
//! The app names things as the listener sees them: a catalog by its key, an artist by its
//! name, an album by its title and who it is by. The ids the index gives them are good only
//! until its next scan, and the app keeps what it shows for longer than that. A name is
//! found and its tracks are read at one moment of the index ([`Index::steady`]), so a scan
//! that ends between the two does not answer with another album.
//!
//! A view is packed as: the catalog's key, or an empty text for all the music; the kind of
//! scope ([`ALL`] and what follows it); two names (an artist's or a genre's name first,
//! or an album's title and then who it is by); what is searched for; the order, as its
//! place in [`Sort`]; and whether that is turned round.

use alpaca_library::scan::{Done, Page};
use alpaca_library::{Catalog, Group, Index, Read, Scope, Sort, Track, View};

use crate::packed::{In, Out};

/// The kinds of scope a packed view names: every track, an artist's, an album's, a
/// genre's, those played, those never played.
const ALL: i32 = 0;
const ARTIST: i32 = 1;
const ALBUM: i32 = 2;
const GENRE: i32 = 3;
const PLAYED: i32 = 4;
const UNPLAYED: i32 = 5;

/// The lists of groups [`groups`] gives: artists, albums, genres.
const ARTISTS: i32 = 0;
const ALBUMS: i32 = 1;
const GENRES: i32 = 2;

/// What a question that cannot be read is answered with: the two sides do not agree on
/// the packing, which is a mistake in one of them.
const UNREADABLE: &str = "what the app sent could not be read";

fn read<T>(read: Option<T>) -> Result<T, String> {
    read.ok_or_else(|| UNREADABLE.to_string())
}

/// Whose music a question is about.
enum Whose {
    /// All of it as one.
    Everyones,
    /// One catalog's, by its row.
    Catalogs(i64),
    /// A catalog the index does not have: it has nothing.
    Nobodys,
}

impl Whose {
    fn of(index: &Index, key: &str) -> Result<Whose, String> {
        if key.is_empty() {
            return Ok(Whose::Everyones);
        }
        let row = index.catalog_row(key)?;
        Ok(row.map_or(Whose::Nobodys, Whose::Catalogs))
    }
}

/// The catalogs a scan is told of: how many, then each one's key, name, place and stamp.
pub(crate) fn catalogs(bytes: &[u8]) -> Option<Vec<Catalog>> {
    let mut from = In::new(bytes);
    let mut catalogs = Vec::new();
    for _ in 0..from.count()? {
        catalogs.push(Catalog {
            key: from.text()?,
            name: from.text()?,
            place: from.text()?,
            stamp: from.text()?,
        });
    }
    Some(catalogs)
}

/// A page of a catalog's tracks: whether another follows, how many tracks, then each
/// one's id there, title, artist, album, album artist and genre, its year, number, disc
/// and length in milliseconds, when the listener got it, and the folder it lives in.
pub(crate) fn page(bytes: &[u8]) -> Option<Page> {
    let mut from = In::new(bytes);
    let more = from.int()? != 0;
    let mut tracks = Vec::new();
    for _ in 0..from.count()? {
        let id = from.text()?;
        let read = Read {
            title: from.text()?,
            artist: from.text()?,
            album: from.text()?,
            album_artist: from.text()?,
            genre: from.text()?,
            year: from.int()?,
            track: from.int()?,
            disc: from.int()?,
            length_ms: from.int()?,
            added: from.long()?,
            folder: from.text()?,
            rating: 0,
        };
        tracks.push((id, read));
    }
    Some((tracks, more))
}

/// What a scan did: the tracks listed, those written, those taken out, and whether it
/// was stopped.
pub(crate) fn done(done: Done) -> Vec<u8> {
    let mut out = Out::default();
    out.count(done.files);
    out.count(done.read);
    out.count(done.gone);
    out.int(i32::from(done.stopped));
    out.bytes()
}

/// The view a question packs; `None` for one of a catalog, an artist, an album or a genre
/// the index does not have, which has no tracks.
fn view(index: &Index, from: &mut In) -> Result<Option<View>, String> {
    let key = read(from.text())?;
    let kind = read(from.int())?;
    let (first, second) = (read(from.text())?, read(from.text())?);
    let search = read(from.text())?;
    let sort = match read(from.int())? {
        0 => Sort::Library,
        1 => Sort::Title,
        2 => Sort::Artist,
        3 => Sort::Album,
        4 => Sort::Year,
        5 => Sort::Length,
        6 => Sort::Added,
        7 => Sort::Plays,
        8 => Sort::LastPlayed,
        _ => return Err(UNREADABLE.into()),
    };
    let turned = read(from.int())? != 0;
    let source = match Whose::of(index, &key)? {
        Whose::Everyones => None,
        Whose::Catalogs(row) => Some(row),
        Whose::Nobodys => return Ok(None),
    };
    let row = |found: Option<(usize, Group)>| found.map(|(_, group)| group.id);
    let scope = match kind {
        ALL => Some(Scope::All),
        ARTIST => row(index.artist_named(source, &first)?).map(Scope::Artist),
        ALBUM => row(index.album_named(source, None, (&first, &second))?).map(Scope::Album),
        GENRE => row(index.genre_named(&first)?).map(Scope::Genre),
        PLAYED => Some(Scope::Played),
        UNPLAYED => Some(Scope::Unplayed),
        _ => return Err(UNREADABLE.into()),
    };
    Ok(scope.map(|scope| {
        View::of(scope)
            .within(source)
            .searched(&search)
            .sorted(sort, turned)
    }))
}

/// How many tracks the packed `view` has.
pub(crate) fn count(index: &Index, asked: &[u8]) -> Result<usize, String> {
    index.steady(|index| match view(index, &mut In::new(asked))? {
        Some(view) => index.count(&view),
        None => Ok(0),
    })
}

/// The tracks of the packed `view` from its row `from`, `most` of them at most.
pub(crate) fn tracks(
    index: &Index,
    asked: &[u8],
    from: usize,
    most: usize,
) -> Result<Vec<u8>, String> {
    let tracks = index.steady(|index| match view(index, &mut In::new(asked))? {
        Some(view) => index.tracks(&view, from, most),
        None => Ok(Vec::new()),
    })?;
    Ok(packed(&tracks))
}

/// The tracks at some locations, packed as how many and then each location.
pub(crate) fn at(index: &Index, asked: &[u8]) -> Result<Vec<u8>, String> {
    let mut from = In::new(asked);
    let mut locations = Vec::new();
    for _ in 0..read(from.count())? {
        locations.push(read(from.text())?);
    }
    Ok(packed(&index.steady(|index| index.at(&locations))?))
}

/// Tracks as an answer: how many, then each one's location, title, artist, album and
/// genre, its year, number and length in milliseconds, and how often it was played.
fn packed(tracks: &[Track]) -> Vec<u8> {
    let mut out = Out::default();
    out.count(tracks.len());
    for track in tracks {
        out.text(&track.location);
        out.text(&track.title);
        out.text(&track.artist);
        out.text(&track.album);
        out.text(&track.genre);
        out.int(track.year);
        out.int(track.track);
        out.int(track.length_ms);
        out.int(track.plays);
    }
    out.bytes()
}

/// A list of artists, albums or genres. The question: which list; the catalog's key, or
/// an empty text for all the music; whether the albums are one artist's, and that
/// artist's name; what their names have in them; the first row and how many rows at
/// most. The genres are those of all the music, whatever the key.
pub(crate) fn groups(index: &Index, asked: &[u8]) -> Result<Vec<u8>, String> {
    let mut from = In::new(asked);
    let kind = read(from.int())?;
    let key = read(from.text())?;
    let (of_one, artist) = (read(from.int())? != 0, read(from.text())?);
    let named = read(from.text())?;
    let (first, most) = (read(from.count())?, read(from.count())?);
    let source = match Whose::of(index, &key)? {
        Whose::Everyones => None,
        Whose::Catalogs(row) => Some(row),
        Whose::Nobodys => return Ok(grouped(&[])),
    };
    let rows = index.steady(|index| match kind {
        ARTISTS => index.artists(source, &named, first, most),
        ALBUMS if of_one => match index.artist_named(source, &artist)? {
            Some((_, artist)) => index.albums(source, Some(artist.id), &named, first, most),
            None => Ok(Vec::new()),
        },
        ALBUMS => index.albums(source, None, &named, first, most),
        GENRES => index.genres(first, most),
        _ => Err(UNREADABLE.into()),
    })?;
    Ok(grouped(&rows))
}

/// The album the track at `location` is on, as the catalog with the key `key` has it, or
/// all the music for an empty key: a list of one, or of none for a track the index does
/// not hold.
pub(crate) fn album_of(index: &Index, key: &str, location: &str) -> Result<Vec<u8>, String> {
    let source = match Whose::of(index, key)? {
        Whose::Everyones => None,
        Whose::Catalogs(row) => Some(row),
        Whose::Nobodys => return Ok(grouped(&[])),
    };
    let album = index.steady(|index| match index.at(&[location.to_string()])?.first() {
        Some(track) => index.album_with_id(source, track.album_id),
        None => Ok(None),
    })?;
    Ok(grouped(album.as_slice()))
}

/// The catalogs the index has, in their order: each with its name, its key where an
/// album says who it is by, and how many tracks it has.
pub(crate) fn listed(index: &Index) -> Result<Vec<u8>, String> {
    Ok(grouped(&index.catalogs()?))
}

/// Groups as an answer: how many, then each one's name, who an album is by, its year, how
/// many albums an artist has and how many tracks it has.
fn grouped(groups: &[Group]) -> Vec<u8> {
    let mut out = Out::default();
    out.count(groups.len());
    for group in groups {
        out.text(&group.name);
        out.text(&group.by);
        out.int(group.year);
        out.long(group.albums);
        out.long(group.tracks);
    }
    out.bytes()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use alpaca_library::scan::{no_artists, scan, Job};
    use alpaca_library::{Catalog, Index, Read};

    use super::{ALBUM, ALBUMS, ALL, ARTIST, ARTISTS, GENRE, GENRES};
    use crate::packed::{In, Out};

    const PLACE: &str = "content://media/external/audio/media/";

    fn track(id: &str, artist: &str, album: &str, number: i32, title: &str) -> (String, Read) {
        let read = Read {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            genre: if artist == "Sky" { "Ambient" } else { "Rock" }.into(),
            year: 1990 + number,
            track: number,
            length_ms: 200_000,
            added: 1_000 + i64::from(number),
            ..Read::default()
        };
        (id.to_string(), read)
    }

    /// A phone with three songs of two albums and one on no album.
    fn phone() -> Index {
        let index = Index::in_memory().unwrap();
        let catalogs = [Catalog {
            key: "phone".into(),
            name: "This phone".into(),
            place: PLACE.into(),
            stamp: "1".into(),
        }];
        let job = Job {
            folders: &[],
            list: &|_| None,
            read: &|_| None,
            stop: &AtomicBool::new(false),
            catalogs: &catalogs,
            page: &|_, _| {
                let tracks = vec![
                    track("11", "Apple", "Core", 2, "Pip"),
                    track("10", "Apple", "Core", 1, "Seed"),
                    track("20", "Sky", "Clouds", 1, "Mist"),
                    track("30", "Sky", "", 0, "Thunder"),
                ];
                Some((tracks, false))
            },
            artists: &no_artists,
        };
        scan(&index, &job, &mut |_| {}).unwrap();
        index
    }

    fn view(
        key: &str,
        scope: i32,
        names: (&str, &str),
        search: &str,
        sort: (i32, bool),
    ) -> Vec<u8> {
        let mut out = Out::default();
        out.text(key);
        out.int(scope);
        out.text(names.0);
        out.text(names.1);
        out.text(search);
        out.int(sort.0);
        out.int(i32::from(sort.1));
        out.bytes()
    }

    /// The location and the title of each track of an answer.
    fn titles(answer: &[u8]) -> Vec<(String, String)> {
        let mut from = In::new(answer);
        let mut titles = Vec::new();
        for _ in 0..from.count().unwrap() {
            let (location, title) = (from.text().unwrap(), from.text().unwrap());
            let _ = (from.text(), from.text(), from.text());
            let _ = (from.int(), from.int(), from.int(), from.int());
            titles.push((location.replace(PLACE, ""), title));
        }
        assert_eq!(from.int(), None, "nothing follows the tracks");
        titles
    }

    /// The name, who it is by and the tracks of each group of an answer.
    fn names(answer: &[u8]) -> Vec<(String, String, i64)> {
        let mut from = In::new(answer);
        let mut names = Vec::new();
        for _ in 0..from.count().unwrap() {
            let (name, by) = (from.text().unwrap(), from.text().unwrap());
            let (_, _, tracks) = (from.int(), from.long(), from.long().unwrap());
            names.push((name, by, tracks));
        }
        assert_eq!(from.int(), None, "nothing follows the groups");
        names
    }

    fn pairs(titles: &[(String, String)]) -> Vec<(&str, &str)> {
        let pairs = titles.iter();
        pairs
            .map(|(id, title)| (id.as_str(), title.as_str()))
            .collect()
    }

    fn list(kind: i32, key: &str, artist: Option<&str>, named: &str) -> Vec<u8> {
        let mut out = Out::default();
        out.int(kind);
        out.text(key);
        out.int(i32::from(artist.is_some()));
        out.text(artist.unwrap_or(""));
        out.text(named);
        out.count(0);
        out.count(1_000);
        out.bytes()
    }

    #[test]
    fn a_view_is_asked_by_names_and_answered_a_page_at_a_time() {
        let index = phone();
        let all = view("phone", ALL, ("", ""), "", (0, false));
        assert_eq!(super::count(&index, &all), Ok(4));
        let tracks = titles(&super::tracks(&index, &all, 0, 10).unwrap());
        assert_eq!(
            pairs(&tracks),
            [
                ("10", "Seed"),
                ("11", "Pip"),
                ("30", "Thunder"),
                ("20", "Mist")
            ]
        );
        let tracks = titles(&super::tracks(&index, &all, 1, 2).unwrap());
        assert_eq!(pairs(&tracks), [("11", "Pip"), ("30", "Thunder")]);
        // an album by its title and who it is by, an artist and a genre by their names,
        // capitals aside
        let core = view("phone", ALBUM, ("core", "apple"), "", (0, false));
        let tracks = titles(&super::tracks(&index, &core, 0, 10).unwrap());
        assert_eq!(pairs(&tracks), [("10", "Seed"), ("11", "Pip")]);
        let sky = view("", ARTIST, ("Sky", ""), "", (0, false));
        assert_eq!(super::count(&index, &sky), Ok(2));
        let ambient = view("phone", GENRE, ("Ambient", ""), "", (1, true));
        let tracks = titles(&super::tracks(&index, &ambient, 0, 10).unwrap());
        assert_eq!(pairs(&tracks), [("30", "Thunder"), ("20", "Mist")]);
        // searched, and in another order: the newest first
        let found = view("phone", ALL, ("", ""), "se", (0, false));
        let tracks = titles(&super::tracks(&index, &found, 0, 10).unwrap());
        assert_eq!(pairs(&tracks), [("10", "Seed")]);
        let newest = view("phone", ALL, ("", ""), "", (6, true));
        let tracks = titles(&super::tracks(&index, &newest, 0, 2).unwrap());
        assert_eq!(pairs(&tracks), [("11", "Pip"), ("10", "Seed")]);
    }

    #[test]
    fn what_the_index_does_not_have_has_no_tracks() {
        let index = phone();
        for nothing in [
            view("elsewhere", ALL, ("", ""), "", (0, false)),
            view("phone", ARTIST, ("Nobody", ""), "", (0, false)),
            view("phone", ALBUM, ("Core", "Sky"), "", (0, false)),
            view("phone", GENRE, ("Polka", ""), "", (0, false)),
        ] {
            assert_eq!(super::count(&index, &nothing), Ok(0));
            assert!(titles(&super::tracks(&index, &nothing, 0, 10).unwrap()).is_empty());
        }
        let elsewhere = list(ARTISTS, "elsewhere", None, "");
        assert!(names(&super::groups(&index, &elsewhere).unwrap()).is_empty());
        let nobodys = list(ALBUMS, "phone", Some("Nobody"), "");
        assert!(names(&super::groups(&index, &nobodys).unwrap()).is_empty());
    }

    #[test]
    fn the_lists_come_whole_or_narrowed_to_a_name() {
        let index = phone();
        let name = |(name, by, tracks): &(String, String, i64)| (name.clone(), by.clone(), *tracks);
        let of = |asked: &[u8]| -> Vec<(String, String, i64)> {
            names(&super::groups(&index, asked).unwrap())
                .iter()
                .map(name)
                .collect()
        };
        let row = |name: &str, by: &str, tracks: i64| (name.to_string(), by.to_string(), tracks);
        assert_eq!(
            of(&list(ARTISTS, "phone", None, "")),
            [row("Apple", "", 2), row("Sky", "", 2)]
        );
        assert_eq!(
            of(&list(ARTISTS, "phone", None, "pp")),
            [row("Apple", "", 2)]
        );
        assert_eq!(
            of(&list(ALBUMS, "phone", None, "")),
            [
                row("Core", "Apple", 2),
                row("", "Sky", 1),
                row("Clouds", "Sky", 1)
            ]
        );
        assert_eq!(
            of(&list(ALBUMS, "phone", Some("sky"), "")),
            [row("", "Sky", 1), row("Clouds", "Sky", 1)]
        );
        assert_eq!(
            of(&list(GENRES, "phone", None, "")),
            [row("Ambient", "", 2), row("Rock", "", 2)]
        );
        // the catalogs themselves
        let catalogs = names(&super::listed(&index).unwrap());
        assert_eq!(catalogs, [row("This phone", "phone", 4)]);
    }

    #[test]
    fn a_track_is_found_at_its_location_with_the_album_it_is_on() {
        let index = phone();
        let mut asked = Out::default();
        asked.count(3);
        for id in ["20", "none", "10"] {
            asked.text(&format!("{PLACE}{id}"));
        }
        let tracks = titles(&super::at(&index, &asked.bytes()).unwrap());
        assert_eq!(pairs(&tracks), [("10", "Seed"), ("20", "Mist")]);
        let album = super::album_of(&index, "phone", &format!("{PLACE}11")).unwrap();
        assert_eq!(
            names(&album),
            [("Core".to_string(), "Apple".to_string(), 2)]
        );
        let none = super::album_of(&index, "phone", &format!("{PLACE}none")).unwrap();
        assert!(names(&none).is_empty());
    }

    #[test]
    fn what_cannot_be_read_is_said_so_and_a_cut_page_is_no_page() {
        let index = phone();
        assert!(super::count(&index, &[1, 2, 3]).is_err());
        assert!(super::tracks(&index, &view("phone", 9, ("", ""), "", (0, false)), 0, 1).is_err());
        assert!(
            super::tracks(&index, &view("phone", ALL, ("", ""), "", (99, false)), 0, 1).is_err()
        );
        assert!(super::groups(&index, &list(7, "phone", None, "")).is_err());
        assert!(super::at(&index, &[9, 0, 0, 0]).is_err());
        assert_eq!(super::page(&[1, 0, 0, 0, 2, 0, 0, 0]), None);
        assert_eq!(super::catalogs(&[1, 0, 0, 0]), None);
        // what a scan did, as the app reads it
        let done = alpaca_library::scan::Done {
            files: 4,
            read: 3,
            gone: 1,
            stopped: true,
        };
        let packed = super::done(done);
        let mut from = In::new(&packed);
        let numbers = [from.int(), from.int(), from.int(), from.int()];
        assert_eq!(numbers, [Some(4), Some(3), Some(1), Some(1)]);
    }
}
