// SPDX-License-Identifier: GPL-3.0-or-later

//! The orders the index gives its lists in: a view of tracks in another order than the
//! library's, the lists of artists, albums, genres and folders by a column, and names
//! compared without their accents.

mod common;

use alpaca_library::{By, Index, Kind, Scope, Sort, View};

use common::*;

#[test]
fn a_view_in_another_order_is_a_list_that_pages_and_follows_the_library() {
    let (music, index) = small("kept-list");
    let by_title = all().sorted(Sort::Title, false);
    assert_eq!(
        titles(&index, &by_title),
        ["Early", "Hoof", "Late", "Mane", "Seed"]
    );
    let page = |from, most| -> Vec<String> {
        let tracks = index.tracks(&by_title, from, most).unwrap();
        tracks.into_iter().map(|track| track.title).collect()
    };
    assert_eq!(page(1, 2), ["Hoof", "Late"]);
    assert_eq!(page(4, 10), ["Seed"]);
    assert!(page(5, 10).is_empty());
    // another view in between does not mix the two up
    assert_eq!(index.count(&View::of(Scope::Unplayed)).unwrap(), 5);
    assert_eq!(page(0, 1), ["Early"]);
    // a play is seen by the list of what was never played
    index
        .played(&music.root.join("a/apple/Core/01 Seed.mp3"), 1000)
        .unwrap();
    assert_eq!(index.count(&View::of(Scope::Unplayed)).unwrap(), 4);
    // and a scan that changes the library by the list in its order
    music.song("a/apple/Core/02 Flesh.mp3", "apple", "Core", 2, "Flesh");
    music.scan(&index);
    assert_eq!(page(0, 3), ["Early", "Flesh", "Hoof"]);
}

#[test]
fn names_are_sorted_and_told_apart_without_their_accents() {
    let music = Music::new("accents");
    music.song("1/1.mp3", "Zebra", "Stripes", 1, "Mane");
    music.song("2/1.mp3", "Ólafur", "Eldur", 1, "Ash");
    music.song("3/1.mp3", "BJÖRK", "Debut", 1, "One");
    music.song("3/2.mp3", "Björk", "Debut", 2, "Two");
    music.song("4/1.mp3", "apple", "Core", 1, "Élan");
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let artists = index.artists(None, "", 0, 10).unwrap();
    let names: Vec<String> = artists.iter().map(|a| a.name.to_lowercase()).collect();
    assert_eq!(names, ["apple", "björk", "ólafur", "zebra"]);
    assert_eq!((artists[1].albums, artists[1].tracks), (1, 2));
    // an artist is found by its name however it is spelled
    assert!(index.artist_named(None, "bjork").unwrap().is_some());
    // and a list is narrowed to the names that have what is typed in them, likewise
    let narrowed = |typed: &str| -> Vec<String> {
        let artists = index.artists(None, typed, 0, 10).unwrap();
        artists.iter().map(|a| a.name.to_lowercase()).collect()
    };
    assert_eq!(narrowed("JOR"), ["björk"]);
    assert_eq!(narrowed("ola"), ["ólafur"]);
    assert_eq!(index.artist_count(None, "jö").unwrap(), 1);
    let albums = index.albums(None, None, "ELD", 0, 10).unwrap();
    assert_eq!(albums.len(), 1);
    // and a list by title has the accented title among the plain ones
    let by_title = titles(&index, &all().sorted(Sort::Title, false));
    assert_eq!(by_title, ["Ash", "Élan", "Mane", "One", "Two"]);
}

#[test]
fn the_lists_come_in_the_order_asked_for_and_a_row_is_found_in_it() {
    let (_music, index) = small("arranged");
    let names = |groups: Vec<alpaca_library::Group>| -> Vec<String> {
        groups.into_iter().map(|group| group.name).collect()
    };
    let artists = |index: &Index| names(index.artists(None, "", 0, 10).unwrap());
    let albums = |index: &Index| names(index.albums(None, None, "", 0, 10).unwrap());
    // their own order: artists in the alphabet, an artist's albums by year
    assert_eq!(artists(&index), ["apple", "Zebra"]);
    assert_eq!(albums(&index), ["Core", "Both Sides", "Stripes"]);
    let row = |index: &Index, name: &str| index.artist_named(None, name).unwrap().unwrap().0;
    assert_eq!((row(&index, "apple"), row(&index, "zebra")), (0, 1));

    index.arrange(Kind::Artists, By::Name, true);
    assert_eq!(artists(&index), ["Zebra", "apple"]);
    assert_eq!((row(&index, "apple"), row(&index, "zebra")), (1, 0));
    // by how much there is of each, the most first: apple has three tracks, Zebra two
    index.arrange(Kind::Artists, By::Tracks, false);
    assert_eq!(artists(&index), ["apple", "Zebra"]);
    index.arrange(Kind::Artists, By::Tracks, true);
    assert_eq!(artists(&index), ["Zebra", "apple"]);
    index.arrange(Kind::Artists, By::Own, false);

    index.arrange(Kind::Albums, By::Name, false);
    assert_eq!(albums(&index), ["Both Sides", "Core", "Stripes"]);
    let stripes = index.album_named(None, None, ("stripes", "ZEBRA")).unwrap();
    assert_eq!(
        stripes.map(|(row, album)| (row, album.tracks)),
        Some((2, 2))
    );
    // by year, those with none after it; and the newest first
    index.arrange(Kind::Albums, By::Year, false);
    assert_eq!(albums(&index), ["Both Sides", "Core", "Stripes"]);
    index.arrange(Kind::Albums, By::Year, true);
    assert_eq!(albums(&index)[0], "Both Sides");
    // by tracks: two albums of two, in their own order, before the one of one
    index.arrange(Kind::Albums, By::Tracks, false);
    assert_eq!(albums(&index), ["Both Sides", "Stripes", "Core"]);
    // an artist's albums alone are ordered the same way
    let apple = index.artist_named(None, "apple").unwrap().unwrap().1.id;
    let of_apple = names(index.albums(None, Some(apple), "", 0, 10).unwrap());
    assert_eq!(of_apple, ["Both Sides", "Core"]);

    // genres and folders: by name, or by how many tracks
    let genres = |index: &Index| names(index.genres(0, 10).unwrap());
    assert_eq!(genres(&index), ["Folk", ""]);
    index.arrange(Kind::Genres, By::Tracks, false);
    assert_eq!(genres(&index), ["", "Folk"]);
    assert_eq!(
        index.genre_named("folk").unwrap().map(|(row, _)| row),
        Some(1)
    );
    index.arrange(Kind::Folders, By::Tracks, false);
    let folders = index.folders("", 0, 10).unwrap();
    assert_eq!(
        folders.iter().map(|f| f.tracks).collect::<Vec<_>>(),
        [2, 2, 1]
    );
    let core = folders[2].name.clone();
    assert_eq!(
        index.folder_named(&core).unwrap().map(|(row, _)| row),
        Some(2)
    );

    // a search narrows the genres and the folders too, to those of what it finds
    assert!(index.narrow(None, "late", 2000).unwrap());
    assert_eq!(genres(&index), ["Folk"]);
    assert_eq!(
        (
            index.genre_count().unwrap(),
            index.folder_count("").unwrap()
        ),
        (1, 1)
    );
    assert!(index.folders("", 0, 10).unwrap()[0]
        .name
        .ends_with("Both Sides"));
    index.narrow(None, "", 2000).unwrap();
    assert_eq!(index.folder_count("").unwrap(), 3);

    // tracks by who plays them and by their album's title
    let by_album = titles(&index, &all().sorted(Sort::Album, false));
    assert_eq!(by_album, ["Early", "Late", "Seed", "Mane", "Hoof"]);
    let by_artist = titles(&index, &all().sorted(Sort::Artist, true));
    assert_eq!(by_artist[..2], ["Mane", "Hoof"]);
}
