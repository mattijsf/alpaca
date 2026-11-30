// SPDX-License-Identifier: GPL-3.0-or-later

//! The index from the outside: folders of files made here are scanned, with what each
//! file's tags say written in the test, and the index is asked as a window asks it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use alpaca_library::scan::{listed, no_artists, no_page, scan, Done, Entry, Job};
use alpaca_library::{guess, Index, Read, Scope, Sort, View, VARIOUS};

fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

/// What a folder on the disk holds, with the files ending in `.mp3` as its music.
fn on_disk(folder: &Path) -> Option<Vec<Entry>> {
    listed(folder, &|file| file.extension().is_some_and(|e| e == "mp3"))
}

/// A music folder and what its files' tags say.
struct Music {
    root: PathBuf,
    tags: RefCell<HashMap<PathBuf, Read>>,
    /// The files read since the last look.
    read: RefCell<Vec<PathBuf>>,
}

impl Music {
    fn new(name: &str) -> Music {
        Music {
            root: scratch(name),
            tags: RefCell::default(),
            read: RefCell::default(),
        }
    }

    /// A file at `path` under the folder, with the tags `artist`, `album`, track `number`
    /// and `title`.
    fn song(&self, path: &str, artist: &str, album: &str, number: i32, title: &str) -> PathBuf {
        let read = Read {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            track: number,
            length_ms: 200_000,
            ..Read::default()
        };
        self.file(path, read)
    }

    fn file(&self, path: &str, read: Read) -> PathBuf {
        let file = self.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, path).unwrap();
        self.tags.borrow_mut().insert(file.clone(), read);
        file
    }

    fn scan(&self, index: &Index) -> Done {
        self.scan_of(index, std::slice::from_ref(&self.root))
    }

    fn scan_of(&self, index: &Index, folders: &[PathBuf]) -> Done {
        let job = Job {
            folders,
            list: &on_disk,
            read: &|file| {
                self.read.borrow_mut().push(file.to_path_buf());
                self.tags.borrow().get(file).cloned()
            },
            stop: &AtomicBool::new(false),
            catalogs: &[],
            page: &no_page,
            artists: &no_artists,
        };
        scan(index, &job, &mut |_| {}).unwrap()
    }

    /// The names of the files read since the last look.
    fn read(&self) -> Vec<String> {
        let read = std::mem::take(&mut *self.read.borrow_mut());
        let mut names: Vec<String> = read
            .iter()
            .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

/// The titles of `view`, all of them.
fn titles(index: &Index, view: &View) -> Vec<String> {
    let count = index.count(view).unwrap();
    let tracks = index.tracks(view, 0, 1000).unwrap();
    assert_eq!(tracks.len(), count, "count and rows agree");
    tracks.into_iter().map(|track| track.title).collect()
}

fn all() -> View {
    View::of(Scope::All)
}

/// Two artists, three albums, one of two discs.
fn small(name: &str) -> (Music, Index) {
    let music = Music::new(name);
    music.song("b/Zebra/Stripes/02 Hoof.mp3", "Zebra", "Stripes", 2, "Hoof");
    music.song("b/Zebra/Stripes/01 Mane.mp3", "Zebra", "Stripes", 1, "Mane");
    music.song("a/apple/Core/01 Seed.mp3", "apple", "Core", 1, "Seed");
    for (disc, title) in [(2, "Late"), (1, "Early")] {
        let read = Read {
            title: title.into(),
            artist: "apple".into(),
            album: "Both Sides".into(),
            track: 1,
            disc,
            year: 1999,
            genre: "Folk".into(),
            ..Read::default()
        };
        music.file(&format!("a/apple/Both Sides/{disc}-01 {title}.mp3"), read);
    }
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    (music, index)
}

#[test]
fn tracks_come_by_artist_album_disc_and_number_a_page_at_a_time() {
    let (_music, index) = small("order");
    // capital letters do not part the artists; an album with no year is before one with
    assert_eq!(
        titles(&index, &all()),
        ["Seed", "Early", "Late", "Mane", "Hoof"]
    );
    assert_eq!(index.count(&all()).unwrap(), 5);
    let page = index.tracks(&all(), 1, 2).unwrap();
    let got: Vec<&str> = page.iter().map(|track| track.title.as_str()).collect();
    assert_eq!(got, ["Early", "Late"]);
    assert!(index.tracks(&all(), 5, 10).unwrap().is_empty());
    // a track knows its file, to play it
    let seed = &index.tracks(&all(), 0, 1).unwrap()[0];
    assert!(Path::new(&seed.location).ends_with("a/apple/Core/01 Seed.mp3"));
    assert_eq!(
        (seed.artist.as_str(), seed.album.as_str(), seed.track),
        ("apple", "Core", 1)
    );
    assert_eq!(seed.length_ms, 200_000);
}

#[test]
fn artists_albums_and_genres_are_lists_of_their_own() {
    let (_music, index) = small("groups");
    let artists = index.artists(None, "", 0, 10).unwrap();
    let named: Vec<(&str, i64, i64)> = artists
        .iter()
        .map(|a| (a.name.as_str(), a.albums, a.tracks))
        .collect();
    assert_eq!(named, [("apple", 2, 3), ("Zebra", 1, 2)]);
    assert_eq!(index.artist_count(None, "").unwrap(), 2);
    assert_eq!(index.artist_count(None, "EBR").unwrap(), 1);
    assert_eq!(index.artists(None, "ebr", 0, 10).unwrap()[0].name, "Zebra");
    assert!(index.artists(None, "100%", 0, 10).unwrap().is_empty());

    let albums = index.albums(None, None, "", 0, 10).unwrap();
    let titles_of: Vec<(&str, &str, i32)> = albums
        .iter()
        .map(|b| (b.name.as_str(), b.by.as_str(), b.year))
        .collect();
    let expected = [
        ("Core", "apple", 0),
        ("Both Sides", "apple", 1999),
        ("Stripes", "Zebra", 0),
    ];
    assert_eq!(titles_of, expected);
    let apple = artists[0].id;
    assert_eq!(index.album_count(None, Some(apple), "").unwrap(), 2);
    assert_eq!(
        index
            .albums(None, Some(apple), "side", 0, 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        index.albums(None, None, "", 2, 10).unwrap()[0].name,
        "Stripes"
    );

    // those with no genre are a genre of their own, with no name, after the others
    let genres = index.genres(0, 10).unwrap();
    let named: Vec<(&str, i64)> = genres.iter().map(|g| (g.name.as_str(), g.tracks)).collect();
    assert_eq!(named, [("Folk", 2), ("", 3)]);
    assert_eq!(index.genre_count().unwrap(), 2);

    // each is a view of tracks
    assert_eq!(
        titles(&index, &View::of(Scope::Artist(apple))),
        ["Seed", "Early", "Late"]
    );
    assert_eq!(
        titles(&index, &View::of(Scope::Album(albums[2].id))),
        ["Mane", "Hoof"]
    );
    assert_eq!(
        titles(&index, &View::of(Scope::Genre(genres[0].id))),
        ["Early", "Late"]
    );
}

#[test]
fn a_search_finds_words_by_how_they_start_in_the_order_of_the_library() {
    let music = Music::new("search");
    music.song("x/1.mp3", "The Players", "Night Songs", 1, "Blue River");
    music.song("x/2.mp3", "The Players", "Night Songs", 2, "Café Bleu");
    music.song("y/1.mp3", "Another", "Day Songs", 1, "River of Blue Stone");
    music.song("y/2.mp3", "Another", "Day Songs", 2, "Plain");
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let found = |typed: &str| titles(&index, &all().searched(typed));
    assert_eq!(found("blue"), ["River of Blue Stone", "Blue River"]);
    assert_eq!(found("BLU riv"), ["River of Blue Stone", "Blue River"]);
    assert_eq!(found("riv st"), ["River of Blue Stone"]);
    // an artist's or an album's word finds its tracks, and an accent is no matter
    assert_eq!(found("players"), ["Blue River", "Café Bleu"]);
    assert_eq!(found("night cafe"), ["Café Bleu"]);
    assert_eq!(
        found("lue"),
        [] as [&str; 0],
        "a word is found by its start"
    );
    // what is typed is words and nothing else, whatever marks are in it
    assert_eq!(found("\"blue* (riv"), ["River of Blue Stone", "Blue River"]);
    assert_eq!(found("blue OR plain"), [] as [&str; 0]);
    assert_eq!(found("  "), found(""));
    // what is typed with marks in it is words that follow each other
    music.song("z/1.mp3", "R.E.M.", "Green", 1, "Don't Stand");
    music.song("z/2.mp3", "Remedy", "Eel Machine", 2, "Tea");
    music.scan(&index);
    assert_eq!(found("r.e.m."), ["Don't Stand"]);
    assert_eq!(found("don't st"), ["Don't Stand"]);
    assert_eq!(found("r.e"), ["Don't Stand"]);
    // a page of what is found
    let view = all().searched("songs");
    assert_eq!(index.count(&view).unwrap(), 4);
    let page = index.tracks(&view, 1, 2).unwrap();
    assert_eq!(page[0].title, "Plain");
    assert_eq!(page[1].title, "Blue River");
    // within an artist
    let another = index.artists(None, "another", 0, 1).unwrap()[0].id;
    let view = View::of(Scope::Artist(another)).searched("blue");
    assert_eq!(titles(&index, &view), ["River of Blue Stone"]);
}

#[test]
fn a_search_narrows_the_artists_and_the_albums_to_those_it_finds() {
    let (_music, index) = small("narrowed");
    let names = |index: &Index| -> (Vec<String>, Vec<String>) {
        let artists = index.artists(None, "", 0, 10).unwrap();
        let albums = index.albums(None, None, "", 0, 10).unwrap();
        assert_eq!(artists.len(), index.artist_count(None, "").unwrap());
        assert_eq!(albums.len(), index.album_count(None, None, "").unwrap());
        let name =
            |groups: Vec<alpaca_library::Group>| groups.into_iter().map(|g| g.name).collect();
        (name(artists), name(albums))
    };
    let whole = names(&index);
    assert_eq!(whole.0, ["apple", "Zebra"]);
    // a word of a title, of an album, of an artist
    assert!(index.narrow(None, "hoof", 100).unwrap());
    assert_eq!(
        names(&index),
        (vec!["Zebra".to_string()], vec!["Stripes".to_string()])
    );
    assert!(index.narrow(None, "sides", 100).unwrap());
    assert_eq!(
        names(&index),
        (vec!["apple".to_string()], vec!["Both Sides".to_string()])
    );
    assert!(index.narrow(None, "apple", 100).unwrap());
    assert_eq!(names(&index).1, ["Core", "Both Sides"]);
    // an artist's albums, narrowed too
    let apple = index.artists(None, "", 0, 1).unwrap()[0].id;
    index.narrow(None, "seed", 100).unwrap();
    assert_eq!(index.album_count(None, Some(apple), "").unwrap(), 1);
    // what finds nothing leaves nothing; nothing typed leaves all
    assert!(index.narrow(None, "nothing-like-it", 100).unwrap());
    assert_eq!(index.artist_count(None, "").unwrap(), 0);
    assert!(!index.narrow(None, "  ", 100).unwrap());
    assert_eq!(names(&index), whole);
    // more found than is worth narrowing by: the lists stay whole
    assert!(!index.narrow(None, "apple", 2).unwrap());
    assert_eq!(names(&index), whole);
}

#[test]
fn a_view_is_sorted_as_asked_and_plays_are_counted() {
    let (music, index) = small("sorted");
    let by = |sort, turned| titles(&index, &all().sorted(sort, turned));
    assert_eq!(
        by(Sort::Title, false),
        ["Early", "Hoof", "Late", "Mane", "Seed"]
    );
    assert_eq!(
        by(Sort::Title, true),
        ["Seed", "Mane", "Late", "Hoof", "Early"]
    );
    assert_eq!(
        by(Sort::Library, true),
        ["Hoof", "Mane", "Late", "Early", "Seed"]
    );
    // the same year: the library's order within it
    assert_eq!(
        by(Sort::Year, true),
        ["Early", "Late", "Seed", "Mane", "Hoof"]
    );

    let hoof = music.root.join("b/Zebra/Stripes/02 Hoof.mp3");
    assert!(index.played(&hoof, 1000).unwrap());
    assert!(index.played(&hoof, 2000).unwrap());
    assert!(index
        .played(&music.root.join("a/apple/Core/01 Seed.mp3"), 3000)
        .unwrap());
    assert!(!index
        .played(&music.root.join("not/there.mp3"), 4000)
        .unwrap());
    assert_eq!(by(Sort::Plays, true)[..2], ["Hoof", "Seed"]);
    assert_eq!(by(Sort::LastPlayed, true)[..2], ["Seed", "Hoof"]);
    let most = &index
        .tracks(&all().sorted(Sort::Plays, true), 0, 1)
        .unwrap()[0];
    assert_eq!(most.plays, 2);
}

#[test]
fn folders_and_what_was_played_are_views_too() {
    let (music, index) = small("views");
    let folders = index.folders("", 0, 10).unwrap();
    let named: Vec<(String, i64)> = folders
        .iter()
        .map(|f| (f.name.replace('\\', "/"), f.tracks))
        .collect();
    let under = |folder: &str| music.root.join(folder).to_string_lossy().replace('\\', "/");
    // only folders that hold music themselves, by their paths
    assert_eq!(
        named,
        [
            (under("a/apple/Both Sides"), 2),
            (under("a/apple/Core"), 1),
            (under("b/Zebra/Stripes"), 2)
        ]
    );
    assert_eq!(index.folder_count("").unwrap(), 3);
    assert_eq!(index.folder_count("zebra").unwrap(), 1);
    assert_eq!(
        titles(&index, &View::of(Scope::Folder(folders[2].id))),
        ["Mane", "Hoof"]
    );
    assert_eq!(index.folders("", 1, 1).unwrap()[0].tracks, 1);

    assert!(titles(&index, &View::of(Scope::Played)).is_empty());
    assert_eq!(index.count(&View::of(Scope::Unplayed)).unwrap(), 5);
    index
        .played(&music.root.join("b/Zebra/Stripes/01 Mane.mp3"), 10)
        .unwrap();
    index
        .played(&music.root.join("a/apple/Core/01 Seed.mp3"), 20)
        .unwrap();
    index
        .played(&music.root.join("a/apple/Core/01 Seed.mp3"), 30)
        .unwrap();
    assert_eq!(titles(&index, &View::of(Scope::Played)), ["Seed", "Mane"]);
    let most = View::of(Scope::Played).sorted(Sort::Plays, true);
    assert_eq!(titles(&index, &most), ["Seed", "Mane"]);
    let last = View::of(Scope::Played).sorted(Sort::LastPlayed, false);
    assert_eq!(titles(&index, &last), ["Mane", "Seed"]);
    assert_eq!(
        titles(&index, &View::of(Scope::Unplayed)),
        ["Early", "Late", "Hoof"]
    );
    // and searched
    assert_eq!(
        titles(&index, &View::of(Scope::Unplayed).searched("hoo")),
        ["Hoof"]
    );
}

#[test]
fn a_scan_reads_what_is_new_or_changed_and_forgets_what_is_gone() {
    let (music, index) = small("rescan");
    assert_eq!(music.read().len(), 5);
    let first = index.generation().unwrap();

    // nothing changed: nothing is read, and the order is not worked out again
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (5, 0, 0));
    assert!(music.read().is_empty());
    assert_eq!(index.generation().unwrap(), first);

    // a file with other tags and another size, a new file, a file gone, a folder gone
    let hoof = music.root.join("b/Zebra/Stripes/02 Hoof.mp3");
    index.played(&hoof, 1000).unwrap();
    music.song(
        "b/Zebra/Stripes/02 Hoof.mp3",
        "Zebra",
        "Stripes",
        2,
        "Hooves, Remastered",
    );
    std::fs::write(&hoof, "a longer file than before").unwrap();
    music.song("b/Zebra/Stripes/03 Tail.mp3", "Zebra", "Stripes", 3, "Tail");
    std::fs::remove_file(music.root.join("b/Zebra/Stripes/01 Mane.mp3")).unwrap();
    std::fs::remove_dir_all(music.root.join("a/apple/Both Sides")).unwrap();
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (3, 2, 3));
    assert_eq!(music.read(), ["02 Hoof.mp3", "03 Tail.mp3"]);
    assert_eq!(
        titles(&index, &all()),
        ["Seed", "Hooves, Remastered", "Tail"]
    );
    assert!(index.generation().unwrap() > first);
    // the file that changed is the same track: its plays are kept
    let hooves = &index.tracks(&all().searched("hooves"), 0, 1).unwrap()[0];
    assert_eq!(hooves.plays, 1);
    // and what went is found no more
    assert_eq!(index.count(&all().searched("mane")).unwrap(), 0);
    assert_eq!(index.artists(None, "", 0, 10).unwrap().len(), 2);
    assert_eq!(index.album_count(None, None, "").unwrap(), 2);
}

#[test]
fn a_folder_that_is_away_keeps_its_tracks_and_one_no_longer_picked_loses_them() {
    let music = Music::new("folders");
    music.song("here/1.mp3", "Here", "A", 1, "Stays");
    music.song("there/1.mp3", "There", "B", 1, "On A Disk");
    let (here, there) = (music.root.join("here"), music.root.join("there"));
    let index = Index::in_memory().unwrap();
    music.scan_of(&index, &[here.clone(), there.clone()]);
    assert_eq!(index.count(&all()).unwrap(), 2);

    // the disk is not plugged in: what the index has of it stays
    let away = music.root.join("there-away");
    std::fs::rename(&there, &away).unwrap();
    let done = music.scan_of(&index, &[here.clone(), there.clone()]);
    assert_eq!(done.gone, 0);
    assert_eq!(index.count(&all()).unwrap(), 2);

    // the listener takes the folder off the list: its tracks go
    let done = music.scan_of(&index, std::slice::from_ref(&here));
    assert_eq!(done.gone, 1);
    assert_eq!(titles(&index, &all()), ["Stays"]);
}

#[test]
fn an_album_by_several_artists_is_various_artists_unless_a_tag_says_whose_it_is() {
    let music = Music::new("various");
    music.song("Hits/01.mp3", "One", "Hits", 1, "First");
    music.song("Hits/02.mp3", "Two", "Hits", 2, "Second");
    // the same album's name in another folder, by one artist: another album
    music.song("Solo/01.mp3", "One", "Hits", 1, "Alone");
    for (number, artist) in [(1, "Guest A"), (2, "Guest B")] {
        let read = Read {
            title: format!("Duet {number}"),
            artist: artist.into(),
            album: "Duets".into(),
            album_artist: "The Host".into(),
            track: number,
            ..Read::default()
        };
        music.file(&format!("Duets/{number:02}.mp3"), read);
    }
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let artists = index.artists(None, "", 0, 10).unwrap();
    let named: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(named, ["One", "The Host", VARIOUS]);
    let various = artists[2].id;
    assert_eq!(
        titles(&index, &View::of(Scope::Artist(various))),
        ["First", "Second"]
    );
    // a track keeps its own artist
    assert_eq!(
        index
            .tracks(&View::of(Scope::Artist(various)), 1, 1)
            .unwrap()[0]
            .artist,
        "Two"
    );
    assert_eq!(
        titles(&index, &View::of(Scope::Artist(artists[1].id))),
        ["Duet 1", "Duet 2"]
    );
}

#[test]
fn a_file_without_tags_is_named_from_where_it_lies() {
    let root = Path::new("/music");
    let at = |file: &str| guess(root, &root.join(file));
    let read = at("Artist/Album/03 Title.mp3");
    assert_eq!(
        (read.artist.as_str(), read.album.as_str()),
        ("Artist", "Album")
    );
    assert_eq!((read.track, read.title.as_str()), (3, "Title"));
    assert_eq!(at("A/B/07. A Song.mp3").title, "A Song");
    assert_eq!(at("A/B/7 - A Song.mp3").track, 7);
    let read = at("Artist/Album/CD 2/2-05 Deep.mp3");
    assert_eq!(
        (read.artist.as_str(), read.album.as_str()),
        ("Artist", "Album")
    );
    assert_eq!((read.disc, read.track, read.title.as_str()), (2, 5, "Deep"));
    let read = at("Artist - Album/01 One.mp3");
    assert_eq!(
        (read.artist.as_str(), read.album.as_str()),
        ("Artist", "Album")
    );
    let read = at("Loose/Someone - Something.mp3");
    assert_eq!(
        (read.artist.as_str(), read.album.as_str()),
        ("Someone", "Loose")
    );
    assert_eq!(read.title, "Something");
    // in the picked folder itself, and names that are numbers
    let read = at("Just A Song.mp3");
    assert_eq!(
        (read.artist.as_str(), read.album.as_str(), read.track),
        ("", "", 0)
    );
    assert_eq!(read.title, "Just A Song");
    assert_eq!(at("A/B/1999.mp3").title, "1999");
    assert_eq!(at("A/B/99 Luftballons.mp3").title, "Luftballons");

    // a scan uses it for what the tags leave out
    let music = Music::new("untagged");
    music.file("Band/Record/02 Second.mp3", Read::default());
    let titled = Read {
        title: "Tagged Title".into(),
        ..Read::default()
    };
    music.file("Band/Record/01 First.mp3", titled);
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let tracks = index.tracks(&all(), 0, 10).unwrap();
    let second = tracks
        .iter()
        .find(|t| t.title == "Second")
        .expect("named from its file");
    assert_eq!(
        (second.artist.as_str(), second.album.as_str(), second.track),
        ("Band", "Record", 2)
    );
    // a file with a title and nothing else keeps to its tags
    let first = tracks.iter().find(|t| t.title == "Tagged Title").unwrap();
    assert_eq!((first.artist.as_str(), first.album.as_str()), ("", ""));
}

#[test]
fn what_is_not_music_is_left_out_and_a_scan_can_be_stopped() {
    let music = Music::new("left-out");
    music.song("a/1.mp3", "A", "A", 1, "One");
    music.song("a/.hidden.mp3", "A", "A", 2, "Hidden");
    music.song("a/._1.mp3", "A", "A", 3, "A Mac's Shadow");
    music.song("a/notes.txt", "A", "A", 4, "Notes");
    // a file by a music file's name that cannot be read as one
    std::fs::write(music.root.join("a/broken.mp3"), "not sound").unwrap();
    let index = Index::in_memory().unwrap();
    let done = music.scan(&index);
    assert_eq!((done.files, done.read), (2, 1));
    assert_eq!(titles(&index, &all()), ["One"]);

    // stopped before it starts: nothing is read, and nothing that was there goes
    music.song("b/2.mp3", "B", "B", 1, "Two");
    let job = Job {
        folders: std::slice::from_ref(&music.root),
        list: &on_disk,
        read: &|file| music.tags.borrow().get(file).cloned(),
        stop: &AtomicBool::new(true),
        catalogs: &[],
        page: &no_page,
        artists: &no_artists,
    };
    let done = scan(&index, &job, &mut |_| {}).unwrap();
    assert!(done.stopped);
    assert_eq!((done.read, done.gone), (0, 0));
    assert_eq!(titles(&index, &all()), ["One"]);
}

#[test]
fn two_indexes_of_one_file_see_the_same_library() {
    let music = Music::new("shared");
    music.song("a/1.mp3", "A", "A", 1, "One");
    let file = music.root.join("Library.db");
    let asked = Index::open(&file).unwrap();
    assert_eq!(asked.count(&all()).unwrap(), 0);
    assert_eq!(asked.generation().unwrap(), 0);
    // another index of the file scans, as on another thread
    let scanning = Index::open(&file).unwrap();
    music.scan(&scanning);
    assert_eq!(titles(&asked, &all()), ["One"]);
    assert_eq!(asked.generation().unwrap(), 1);
    // and the file is the library the next time
    drop((asked, scanning));
    let again = Index::open(&file).unwrap();
    assert_eq!(titles(&again, &all()), ["One"]);
}

#[test]
fn a_file_moved_or_named_anew_keeps_its_plays() {
    let (music, index) = small("moved");
    let seed = music.root.join("a/apple/Core/01 Seed.mp3");
    index.played(&seed, 1000).unwrap();
    index.played(&seed, 2000).unwrap();
    // the album's folder gets another name, and the file in it too
    let (core, pips) = (
        music.root.join("a/apple/Core"),
        music.root.join("a/apple/Pips"),
    );
    std::fs::rename(&core, &pips).unwrap();
    let named = pips.join("1 - Seed.mp3");
    std::fs::rename(pips.join("01 Seed.mp3"), &named).unwrap();
    let tags = music.tags.borrow().get(&seed).cloned().unwrap();
    music.tags.borrow_mut().insert(named.clone(), tags);
    let done = music.scan(&index);
    assert_eq!((done.read, done.gone), (1, 1));
    let found = index.tracks(&all().searched("seed"), 0, 5).unwrap();
    assert_eq!(found.len(), 1, "the file is in the library once");
    assert_eq!(found[0].location, named.to_string_lossy());
    assert_eq!(found[0].plays, 2);
    // the folder it was in is no folder of the library any more
    let folders = index.folders("", 0, 10).unwrap();
    assert!(folders.iter().all(|folder| !folder.name.ends_with("Core")));
    assert!(folders.iter().any(|folder| folder.name.ends_with("Pips")));
}

#[test]
fn a_folder_picked_in_place_of_one_inside_it_keeps_what_was_played() {
    let music = Music::new("overlap");
    music.song("Rock/1.mp3", "Granite", "A", 1, "Stone");
    music.song("Jazz/1.mp3", "Azure", "B", 1, "Blue");
    let rock = music.root.join("Rock");
    let index = Index::in_memory().unwrap();
    music.scan_of(&index, std::slice::from_ref(&rock));
    index.played(&rock.join("1.mp3"), 1000).unwrap();
    music.read();
    let stone = |index: &Index| index.tracks(&all().searched("stone"), 0, 1).unwrap()[0].plays;

    // the folder around it is picked in its place: only what is new there is read
    let done = music.scan(&index);
    assert_eq!((done.read, done.gone), (1, 0));
    assert_eq!(music.read(), ["1.mp3"]);
    assert_eq!(titles(&index, &all()), ["Blue", "Stone"]);
    assert_eq!(stone(&index), 1);

    // and the folder inside in place of the one around it: the rest goes
    let done = music.scan_of(&index, std::slice::from_ref(&rock));
    assert_eq!((done.read, done.gone), (0, 1));
    assert_eq!(titles(&index, &all()), ["Stone"]);
    assert_eq!(stone(&index), 1);
    assert_eq!(index.folder_count("").unwrap(), 1);
}

#[test]
fn what_cannot_be_read_just_now_stays_as_the_index_has_it() {
    let (music, index) = small("unread");
    let hoof = music.root.join("b/Zebra/Stripes/02 Hoof.mp3");
    index.played(&hoof, 1000).unwrap();
    // a file that changed and cannot be read: it is being written, say
    std::fs::write(&hoof, "half of a longer file").unwrap();
    let tags = music.tags.borrow_mut().remove(&hoof).unwrap();
    let done = music.scan(&index);
    assert_eq!((done.read, done.gone), (0, 0));
    let kept = &index.tracks(&all().searched("hoof"), 0, 1).unwrap()[0];
    assert_eq!((kept.title.as_str(), kept.plays), ("Hoof", 1));
    // the next scan reads it
    music.tags.borrow_mut().insert(hoof, tags);
    assert_eq!(music.scan(&index).read, 1);

    // a folder inside that cannot be listed: the tracks in it and under it stay
    let apple = music.root.join("a/apple");
    let job = Job {
        folders: std::slice::from_ref(&music.root),
        list: &|folder| (folder != apple).then(|| on_disk(folder)).flatten(),
        read: &|file| music.tags.borrow().get(file).cloned(),
        stop: &AtomicBool::new(false),
        catalogs: &[],
        page: &no_page,
        artists: &no_artists,
    };
    let done = scan(&index, &job, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.gone), (2, 0));
    assert_eq!(index.count(&all()).unwrap(), 5);

    // a picked folder that holds nothing where it held music is a disk that is away
    std::fs::remove_dir_all(music.root.join("a")).unwrap();
    std::fs::remove_dir_all(music.root.join("b")).unwrap();
    let done = music.scan(&index);
    assert_eq!(done.gone, 0);
    assert_eq!(index.count(&all()).unwrap(), 5);
}

#[test]
fn a_scan_that_finds_all_as_it_was_keeps_nobody_from_writing() {
    let music = Music::new("free");
    let song = music.song("a/1.mp3", "A", "A", 1, "One");
    let file = music.root.join("Library.db");
    let scanning = Index::open(&file).unwrap();
    music.scan(&scanning);
    // while the next scan goes through the folders, a play is counted by another index
    // of the file, as the app's own
    let asked = Index::open(&file).unwrap();
    let job = Job {
        folders: std::slice::from_ref(&music.root),
        list: &|folder| {
            assert!(asked.played(&song, 1000).unwrap());
            on_disk(folder)
        },
        read: &|file| music.tags.borrow().get(file).cloned(),
        stop: &AtomicBool::new(false),
        catalogs: &[],
        page: &no_page,
        artists: &no_artists,
    };
    let done = scan(&scanning, &job, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.read), (1, 0));
    assert_eq!(asked.tracks(&all(), 0, 1).unwrap()[0].plays, 2);

    // a scan that wrote something does not keep the index to itself while it goes on
    // through files that are as they were, however long that takes
    music.song("b/1.mp3", "B", "B", 1, "Two");
    music.song("c/1.mp3", "C", "C", 1, "Three");
    music.scan(&scanning);
    std::fs::write(&song, "the file is another one now").unwrap();
    let (slow, last) = (music.root.join("b"), music.root.join("c"));
    let job = Job {
        folders: std::slice::from_ref(&music.root),
        list: &|folder| {
            if folder == slow {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            if folder == last {
                assert!(asked.played(&song, 2000).unwrap());
            }
            on_disk(folder)
        },
        read: &|file| music.tags.borrow().get(file).cloned(),
        stop: &AtomicBool::new(false),
        catalogs: &[],
        page: &no_page,
        artists: &no_artists,
    };
    let done = scan(&scanning, &job, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.read), (3, 1));
}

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
