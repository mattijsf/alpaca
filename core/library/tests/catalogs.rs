// SPDX-License-Identifier: GPL-3.0-or-later

//! What music sources have, filed beside the listener's files: the folders and the
//! catalogs are made up here, and the index is asked as a window asks it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use alpaca_library::scan::{scan, Artists, Done, Entry, Job, Page};
use alpaca_library::{Catalog, Index, Read, Scope, Sort, View, FILES};

/// A catalog's pages of tracks; `None` while it cannot say what it has.
type Pages = Option<Vec<Vec<(String, Read)>>>;

/// The listener's music: files under `/music`, and catalogs in their order.
#[derive(Default)]
struct Music {
    files: RefCell<Vec<(PathBuf, Read)>>,
    catalogs: RefCell<Vec<(Catalog, Pages)>>,
    /// How many pages the catalogs were asked for.
    asked: RefCell<usize>,
    /// The artists each catalog lists, by the catalog's key: an id there and a name
    /// each. `None` while it cannot say.
    kept: RefCell<Vec<(String, Option<Artists>)>>,
}

fn read(artist: &str, album: &str, number: i32, title: &str) -> Read {
    Read {
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        track: number,
        length_ms: 200_000,
        ..Read::default()
    }
}

/// A catalog's tracks as one page: each id with what is known of the track.
fn page(tracks: &[(&str, Read)]) -> Vec<(String, Read)> {
    tracks
        .iter()
        .map(|(id, read)| ((*id).to_string(), read.clone()))
        .collect()
}

impl Music {
    fn file(&self, path: &str, read: Read) {
        let file = Path::new("/music").join(path);
        self.files.borrow_mut().push((file, read));
    }

    /// The catalog `key` has `pages` now; a new one comes after those there are.
    fn catalog(&self, key: &str, pages: Pages) {
        let mut catalogs = self.catalogs.borrow_mut();
        if let Some(had) = catalogs.iter_mut().find(|(catalog, _)| catalog.key == key) {
            had.1 = pages;
            return;
        }
        let catalog = Catalog {
            key: key.into(),
            name: format!("The {key}"),
            place: format!("source:{key}/"),
            stamp: String::new(),
        };
        catalogs.push((catalog, pages));
    }

    /// The catalog `key` lists `artists` now, each as its id there and its name; `None`
    /// for one that cannot say.
    fn keeps(&self, key: &str, artists: Option<&[(&str, &str)]>) {
        let artists = artists.map(|artists| {
            let pair = |(id, name): &(&str, &str)| ((*id).to_string(), (*name).to_string());
            artists.iter().map(pair).collect()
        });
        let mut kept = self.kept.borrow_mut();
        kept.retain(|(had, _)| had != key);
        kept.push((key.to_string(), artists));
    }

    fn artists(&self, catalog: &Catalog) -> Option<Artists> {
        let kept = self.kept.borrow();
        match kept.iter().find(|(key, _)| *key == catalog.key) {
            Some((_, artists)) => artists.clone(),
            None => Some(Vec::new()),
        }
    }

    /// What `folder` holds of the files.
    fn list(&self, folder: &Path) -> Option<Vec<Entry>> {
        let mut entries: Vec<Entry> = Vec::new();
        for (file, _) in self.files.borrow().iter() {
            let Ok(rest) = file.strip_prefix(folder) else {
                continue;
            };
            let mut parts = rest.components();
            let name = parts.next()?.as_os_str().to_string_lossy().into_owned();
            let entry = Entry {
                name,
                folder: parts.next().is_some(),
                stamp: (1, 1),
            };
            if !entries.contains(&entry) {
                entries.push(entry);
            }
        }
        Some(entries)
    }

    fn page(&self, catalog: &Catalog, page: u32) -> Option<Page> {
        *self.asked.borrow_mut() += 1;
        let catalogs = self.catalogs.borrow();
        let (_, pages) = catalogs.iter().find(|(c, _)| c.key == catalog.key)?;
        let pages = pages.as_ref()?;
        let tracks = pages.get(page as usize).cloned().unwrap_or_default();
        Some((tracks, (page as usize + 1) < pages.len()))
    }

    fn scan(&self, index: &Index) -> Done {
        let catalogs: Vec<Catalog> = self.catalogs.borrow().iter().map(|c| c.0.clone()).collect();
        let job = Job {
            folders: &[PathBuf::from("/music")],
            list: &|folder| self.list(folder),
            read: &|file| {
                let files = self.files.borrow();
                files
                    .iter()
                    .find(|(f, _)| f == file)
                    .map(|(_, r)| r.clone())
            },
            stop: &AtomicBool::new(false),
            catalogs: &catalogs,
            page: &|catalog, page| self.page(catalog, page),
            artists: &|catalog| self.artists(catalog),
        };
        scan(index, &job, &mut |_| {}).unwrap()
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

fn names(groups: &[alpaca_library::Group]) -> Vec<(&str, i64)> {
    groups.iter().map(|g| (g.name.as_str(), g.tracks)).collect()
}

/// Two files of an album, and a shop that has that album whole, another album and a
/// song on no album.
fn shop() -> (Music, Index) {
    let music = Music::default();
    music.file("Apple/Core/01 Seed.mp3", read("Apple", "Core", 1, "Seed"));
    music.file("Apple/Core/02 Pip.mp3", read("Apple", "Core", 2, "Pip"));
    music.catalog(
        "shop",
        Some(vec![
            page(&[
                ("c1", read("apple", "core", 1, "Seed (Shop)")),
                ("c2", read("apple", "core", 2, "Pip (Shop)")),
                ("c3", read("apple", "core", 3, "Stalk")),
            ]),
            page(&[
                ("s2", read("Sky", "Clouds", 2, "Rain")),
                ("s1", read("Sky", "Clouds", 1, "Mist")),
                ("one", read("Sky", "", 0, "Thunder")),
            ]),
        ]),
    );
    let index = Index::in_memory().unwrap();
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (8, 8, 0));
    (music, index)
}

#[test]
fn an_album_the_files_have_shows_once_among_all_the_music() {
    let (_music, index) = shop();
    // the files' copy of Core, though the shop has more of it; the shop's own after it
    assert_eq!(
        titles(&index, &all()),
        ["Seed", "Pip", "Thunder", "Mist", "Rain"]
    );
    let artists = index.artists(None, "", 0, 10).unwrap();
    assert_eq!(names(&artists), [("Apple", 2), ("Sky", 3)]);
    let albums = index.albums(None, None, "", 0, 10).unwrap();
    assert_eq!(names(&albums), [("Core", 2), ("", 1), ("Clouds", 2)]);
    // a search finds what shows
    assert_eq!(titles(&index, &all().searched("pip")), ["Pip"]);
    assert_eq!(titles(&index, &all().searched("core")), ["Seed", "Pip"]);
    // an album's and an artist's tracks are those that show
    let core = View::of(Scope::Album(albums[0].id));
    assert_eq!(titles(&index, &core), ["Seed", "Pip"]);
    let sky = View::of(Scope::Artist(artists[1].id));
    assert_eq!(titles(&index, &sky), ["Thunder", "Mist", "Rain"]);
    // a catalog's track is played from its place there
    let rain = &index.tracks(&all().searched("rain"), 0, 1).unwrap()[0];
    assert_eq!(rain.location, "source:shop/s2");
    let seed = &index.tracks(&all(), 0, 1).unwrap()[0];
    assert_eq!(seed.location, "/music/Apple/Core/01 Seed.mp3");
    assert_eq!((seed.source, rain.source != FILES), (FILES, true));
}

#[test]
fn one_source_alone_has_all_of_it() {
    let (_music, index) = shop();
    let catalogs = index.catalogs().unwrap();
    assert_eq!(names(&catalogs), [("The shop", 6)]);
    // a catalog is found by what it is known by
    assert_eq!(index.catalog_row("shop").unwrap(), Some(catalogs[0].id));
    assert_eq!(index.catalog_row("elsewhere").unwrap(), None);
    assert_eq!(catalogs[0].by, "shop");
    let shop = Some(catalogs[0].id);
    let of_shop = all().within(shop);
    assert_eq!(
        titles(&index, &of_shop),
        [
            "Seed (Shop)",
            "Pip (Shop)",
            "Stalk",
            "Thunder",
            "Mist",
            "Rain"
        ]
    );
    assert_eq!(titles(&index, &all().within(Some(FILES))), ["Seed", "Pip"]);
    // a page of it
    let page = index.tracks(&of_shop, 2, 2).unwrap();
    let got: Vec<&str> = page.iter().map(|track| track.title.as_str()).collect();
    assert_eq!(got, ["Stalk", "Thunder"]);
    // its artists and albums, counted as it has them
    let artists = index.artists(shop, "", 0, 10).unwrap();
    assert_eq!(names(&artists), [("Apple", 3), ("Sky", 3)]);
    assert_eq!(index.artist_count(shop, "").unwrap(), 2);
    assert_eq!(index.artist_count(shop, "sk").unwrap(), 1);
    let albums = index.albums(shop, None, "", 0, 10).unwrap();
    assert_eq!(names(&albums), [("Core", 3), ("", 1), ("Clouds", 2)]);
    assert_eq!(index.album_count(shop, Some(artists[1].id), "").unwrap(), 2);
    let files = index.albums(Some(FILES), None, "", 0, 10).unwrap();
    assert_eq!(names(&files), [("Core", 2)]);
    assert_eq!(index.artist_count(Some(FILES), "").unwrap(), 1);
    // an album there, searched and in another order
    let core = View::of(Scope::Album(albums[0].id)).within(shop);
    assert_eq!(
        titles(&index, &core),
        ["Seed (Shop)", "Pip (Shop)", "Stalk"]
    );
    assert_eq!(titles(&index, &core.clone().searched("st")), ["Stalk"]);
    let turned = core.sorted(alpaca_library::Sort::Title, true);
    assert_eq!(
        titles(&index, &turned),
        ["Stalk", "Seed (Shop)", "Pip (Shop)"]
    );
    // a search of one source finds what it has, and no more
    assert_eq!(
        titles(&index, &of_shop.clone().searched("shop")),
        ["Seed (Shop)", "Pip (Shop)"]
    );
    assert_eq!(index.count(&of_shop.clone().searched("core")).unwrap(), 3);
    assert_eq!(
        index
            .count(&all().within(Some(FILES)).searched("rain"))
            .unwrap(),
        0
    );
    // and narrows its lists
    assert!(index.narrow(shop, "stalk", 100).unwrap());
    assert_eq!(
        names(&index.artists(shop, "", 0, 10).unwrap()),
        [("Apple", 3)]
    );
    assert_eq!(index.album_count(shop, None, "").unwrap(), 1);
    assert!(index.narrow(Some(FILES), "stalk", 100).unwrap());
    assert_eq!(index.artist_count(Some(FILES), "").unwrap(), 0);
    assert!(!index.narrow(shop, "", 100).unwrap());
}

#[test]
fn a_catalog_is_listed_again_and_only_what_changed_is_written() {
    let (music, index) = shop();
    let first = index.generation().unwrap();
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (8, 0, 0));
    assert_eq!(index.generation().unwrap(), first);

    // the index says whether it holds a catalog's track
    assert!(index.holds("source:shop/s1").unwrap());
    assert!(!index.holds("source:shop/none").unwrap());
    assert!(!index.holds("/music/Apple/Core/01 Seed.mp3").unwrap());
    // a play of a catalog's track counts, and stays when the track is listed otherwise
    assert!(index.played(Path::new("source:shop/s1"), 500).unwrap());
    assert!(!index.played(Path::new("source:shop/none"), 500).unwrap());
    assert!(!index.played(Path::new("source:other/s1"), 500).unwrap());
    music.catalog(
        "shop",
        Some(vec![page(&[
            ("s1", read("Sky", "Clouds", 1, "Morning Mist")),
            ("s2", read("Sky", "Clouds", 2, "Rain")),
            ("s3", read("Sky", "Clouds", 3, "Hail")),
        ])]),
    );
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (5, 2, 4));
    assert_eq!(
        titles(&index, &all()),
        ["Seed", "Pip", "Morning Mist", "Rain", "Hail"]
    );
    let mist = &index.tracks(&all().searched("mist"), 0, 1).unwrap()[0];
    assert_eq!(mist.plays, 1);
    assert_eq!(titles(&index, &View::of(Scope::Played)), ["Morning Mist"]);

    // a catalog that cannot say what it has keeps what the index has of it
    music.catalog("shop", None);
    let done = music.scan(&index);
    assert_eq!((done.files, done.gone), (2, 0));
    assert_eq!(index.count(&all()).unwrap(), 5);

    // one the listener no longer has goes, and the files are all the music again
    music.catalogs.borrow_mut().clear();
    let done = music.scan(&index);
    assert_eq!(done.gone, 3);
    assert_eq!(titles(&index, &all()), ["Seed", "Pip"]);
    assert_eq!(titles(&index, &all().within(Some(FILES))), ["Seed", "Pip"]);
    assert!(index.catalogs().unwrap().is_empty());
    assert_eq!(index.artist_count(Some(FILES), "").unwrap(), 1);
}

#[test]
fn the_first_catalog_that_has_an_album_shows_it() {
    let music = Music::default();
    let record = |tag: &str| {
        Some(vec![page(&[
            ("1", read("Sky", "Clouds", 1, &format!("Mist {tag}"))),
            ("2", read("Sky", "Clouds", 2, &format!("Rain {tag}"))),
            (
                "x",
                read("Sky", "", 0, if tag == "A" { "thunder" } else { "Thunder" }),
            ),
            ("y", read("Sky", "", 0, &format!("Only {tag}"))),
        ])])
    };
    music.catalog("shop", record("A"));
    music.catalog("shed", record("B"));
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    // a song on no album shows once by its artist and title, whatever its capitals
    assert_eq!(
        titles(&index, &all()),
        ["Only A", "Only B", "thunder", "Mist A", "Rain A"]
    );
    let shed = index.catalogs().unwrap()[1].id;
    assert_eq!(index.count(&all().within(Some(shed))).unwrap(), 4);

    // the other one first: its copies show, though no track changed
    music.catalogs.borrow_mut().reverse();
    let before = index.generation().unwrap();
    let done = music.scan(&index);
    assert_eq!(done.read, 0);
    assert!(index.generation().unwrap() > before);
    assert_eq!(
        titles(&index, &all()),
        ["Only A", "Only B", "Thunder", "Mist B", "Rain B"]
    );
    let first = &index.catalogs().unwrap()[0];
    assert_eq!((first.name.as_str(), first.id), ("The shed", shed));
}

#[test]
fn a_catalogs_albums_are_by_who_it_says() {
    let music = Music::default();
    let by = |artist: &str, album: &str, by: &str, title: &str| Read {
        album_artist: by.into(),
        ..read(artist, album, 1, title)
    };
    music.catalog(
        "shop",
        Some(vec![page(&[
            // two albums of one name are two, with nobody said to be behind both
            ("1", by("Apple", "Greatest Hits", "", "Seed")),
            ("2", by("Sky", "Greatest Hits", "", "Rain")),
            // a compilation is one where the catalog says who it is by
            ("3", by("Apple", "Summer", "Various Artists", "Sun")),
            ("4", by("Sky", "Summer", "Various Artists", "Heat")),
        ])]),
    );
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let albums = index.albums(None, None, "", 0, 10).unwrap();
    let got: Vec<(&str, &str, i64)> = albums
        .iter()
        .map(|a| (a.by.as_str(), a.name.as_str(), a.tracks))
        .collect();
    assert_eq!(
        got,
        [
            ("Apple", "Greatest Hits", 1),
            ("Sky", "Greatest Hits", 1),
            ("Various Artists", "Summer", 2),
        ]
    );
}

#[test]
fn a_catalog_that_lists_the_same_page_for_ever_ends() {
    let music = Music::default();
    let same = page(&[("1", read("Sky", "Clouds", 1, "Mist"))]);
    // every page says another follows, and the last is the first again
    music.catalog("shop", Some(vec![same.clone(), same.clone(), same]));
    let index = Index::in_memory().unwrap();
    let done = music.scan(&index);
    assert_eq!((done.files, done.read), (1, 1));
    assert_eq!(*music.asked.borrow(), 2);
    assert_eq!(titles(&index, &all()), ["Mist"]);
}

#[test]
fn a_catalog_with_the_stamp_it_had_is_not_listed_again() {
    let music = Music::default();
    let stamp = |text: &str| music.catalogs.borrow_mut()[0].0.stamp = text.to_string();
    music.catalog(
        "shop",
        Some(vec![page(&[("1", read("Sky", "Clouds", 1, "Mist"))])]),
    );
    stamp("monday");
    let index = Index::in_memory().unwrap();
    assert_eq!(music.scan(&index).read, 1);
    let asked = *music.asked.borrow();
    // the same stamp: it is not asked, whatever it would say, and keeps its tracks
    music.catalog(
        "shop",
        Some(vec![page(&[("2", read("Sky", "Clouds", 2, "Rain"))])]),
    );
    let done = music.scan(&index);
    assert_eq!((done.files, done.read, done.gone), (0, 0, 0));
    assert_eq!(*music.asked.borrow(), asked);
    assert_eq!(titles(&index, &all()), ["Mist"]);
    // another stamp: listed again
    stamp("tuesday");
    let done = music.scan(&index);
    assert_eq!((done.read, done.gone), (1, 1));
    assert_eq!(titles(&index, &all()), ["Rain"]);
    // a listing that breaks off is done again though the stamp stays
    stamp("wednesday");
    music.catalog("shop", None);
    music.scan(&index);
    music.catalog(
        "shop",
        Some(vec![page(&[("3", read("Sky", "Clouds", 3, "Hail"))])]),
    );
    assert_eq!(music.scan(&index).read, 1);
    assert_eq!(titles(&index, &all()), ["Hail"]);
    // and one that gives no stamp is listed every time
    stamp("");
    let asked = *music.asked.borrow();
    music.scan(&index);
    assert!(*music.asked.borrow() > asked);
}

#[test]
fn an_artist_a_catalog_lists_is_among_the_artists_with_no_track_of_theirs() {
    let (music, index) = shop();
    let before = names(&index.artists(None, "", 0, 10).unwrap())
        .iter()
        .map(|(name, tracks)| ((*name).to_string(), *tracks))
        .collect::<Vec<_>>();
    assert!(before.iter().all(|(name, _)| name != "Hill"));
    let held = before[0].clone();
    // the shop lists one the library has tracks of, spelled its own way, and one it has
    // none of; one with no id or no name is left out
    let loud = held.0.to_uppercase();
    music.keeps(
        "shop",
        Some(&[("a1", "Hill"), ("a2", &loud), ("", "Nobody"), ("a3", "")]),
    );
    music.scan(&index);
    let artists = index.artists(None, "", 0, 10).unwrap();
    assert_eq!(artists.len(), before.len() + 1);
    assert_eq!(index.artist_count(None, "").unwrap(), before.len() + 1);
    // in the alphabet among the others, with no albums and no tracks
    let sorted = {
        let mut sorted: Vec<String> = artists.iter().map(|a| a.name.to_lowercase()).collect();
        sorted.sort();
        sorted
    };
    let listed: Vec<String> = artists.iter().map(|a| a.name.to_lowercase()).collect();
    assert_eq!(listed, sorted);
    let hill = artists.iter().find(|a| a.name == "Hill").unwrap();
    assert_eq!((hill.albums, hill.tracks), (0, 0));
    assert_eq!(index.count(&View::of(Scope::Artist(hill.id))).unwrap(), 0);
    // the one the tracks name keeps their spelling and what it counts
    assert!(names(&artists).contains(&(held.0.as_str(), held.1)));
    // a search finds the one with no track by its name, among all the music and in the
    // catalog alone, and not by a word its name has not
    let found = |index: &Index, source, typed: &str| -> Vec<String> {
        assert!(index.narrow(source, typed, 2000).unwrap());
        let found = index.artists(source, "", 0, 10).unwrap();
        index.narrow(source, "", 2000).unwrap();
        found.into_iter().map(|artist| artist.name).collect()
    };
    let shop = index.catalogs().unwrap()[0].id;
    assert_eq!(found(&index, None, "hil"), ["Hill"]);
    assert_eq!(found(&index, Some(shop), "HILL"), ["Hill"]);
    assert_eq!(
        found(&index, Some(alpaca_library::FILES), "hill"),
        [] as [&str; 0]
    );
    assert_eq!(found(&index, None, "hill dale"), [] as [&str; 0]);
    assert_eq!(
        found(&index, None, "ill"),
        [] as [&str; 0],
        "by a word's start"
    );
    // where each is listed: the catalog's row and the id there, whatever the capitals
    assert_eq!(
        index.lent(None, "hill").unwrap(),
        [(shop, "a1".to_string())]
    );
    assert_eq!(
        index.lent(Some(shop), &held.0).unwrap(),
        [(shop, "a2".to_string())]
    );
    assert!(index.lent(Some(FILES), "Hill").unwrap().is_empty());
    assert!(index.lent(None, "Nobody").unwrap().is_empty());
    // the shop alone has it among its artists; the files do not
    let of = |source| {
        let artists = index.artists(Some(source), "", 0, 10).unwrap();
        artists.iter().any(|a| a.name == "Hill")
    };
    assert!(of(shop) && !of(FILES));
    // a shop that cannot say keeps what it listed; one that lists no more loses it
    music.keeps("shop", None);
    music.scan(&index);
    assert_eq!(index.lent(None, "Hill").unwrap().len(), 1);
    music.keeps("shop", Some(&[]));
    music.scan(&index);
    assert!(index.lent(None, "Hill").unwrap().is_empty());
    assert_eq!(index.artist_count(None, "").unwrap(), before.len());
}

#[test]
fn a_catalog_that_goes_takes_the_artists_it_listed() {
    let music = Music::default();
    music.catalog("shop", Some(vec![]));
    music.keeps("shop", Some(&[("a1", "Hill")]));
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    assert_eq!(
        names(&index.artists(None, "", 0, 10).unwrap()),
        [("Hill", 0)]
    );
    music.catalogs.borrow_mut().clear();
    music.scan(&index);
    assert!(index.artists(None, "", 0, 10).unwrap().is_empty());
}

#[test]
fn a_catalog_that_could_not_say_its_artists_is_asked_for_them_alone_the_next_time() {
    let music = Music::default();
    music.catalog(
        "shop",
        Some(vec![page(&[("1", read("Sky", "Clouds", 1, "Mist"))])]),
    );
    music.catalogs.borrow_mut()[0].0.stamp = "monday".to_string();
    music.keeps("shop", None);
    let index = Index::in_memory().unwrap();
    assert_eq!(music.scan(&index).read, 1);
    // the same stamp: its tracks are not listed again, its artists are asked for
    let asked = *music.asked.borrow();
    music.keeps("shop", Some(&[("a1", "Hill")]));
    let done = music.scan(&index);
    assert_eq!((done.files, *music.asked.borrow()), (0, asked));
    assert_eq!(index.lent(None, "Hill").unwrap().len(), 1);
    assert_eq!(index.artist_count(None, "").unwrap(), 2);
    // listed once, they are not asked for again while the stamp stays
    music.keeps("shop", Some(&[]));
    music.scan(&index);
    assert_eq!(index.lent(None, "Hill").unwrap().len(), 1);
    music.catalogs.borrow_mut()[0].0.stamp = "tuesday".to_string();
    music.scan(&index);
    assert!(index.lent(None, "Hill").unwrap().is_empty());
}

#[test]
fn the_tracks_at_some_locations_are_found_whatever_their_source() {
    let (_music, index) = shop();
    let at = |locations: &[&str]| {
        let locations: Vec<String> = locations.iter().map(|l| (*l).to_string()).collect();
        let tracks = index.at(&locations).unwrap();
        tracks.into_iter().map(|t| t.title).collect::<Vec<_>>()
    };
    // a file and a catalog's tracks, each once, a source's in its order; what is at no
    // track's place is left out
    assert_eq!(
        at(&[
            "source:shop/s2",
            "/music/Apple/Core/02 Pip.mp3",
            "source:shop/s1",
            "source:shop/s2",
            "source:shop/none",
            "source:elsewhere/s1",
            "/music/Apple/Core/03 Gone.mp3",
        ]),
        ["Pip", "Mist", "Rain"]
    );
    assert!(at(&[]).is_empty());
    // the album and the number come with it, for a row that shows more than a title
    let rain = &index.at(&["source:shop/s2".to_string()]).unwrap()[0];
    assert_eq!((rain.album.as_str(), rain.track), ("Clouds", 2));
}

#[test]
fn a_catalogs_track_joined_the_library_when_the_catalog_says() {
    let music = Music::default();
    let got = |title: &str, added: i64| Read {
        added,
        ..read("Sky", "Clouds", 0, title)
    };
    music.catalog(
        "shop",
        Some(vec![page(&[
            ("old", got("Old", 1_000)),
            ("new", got("New", 3_000)),
            ("mid", got("Mid", 2_000)),
        ])]),
    );
    let index = Index::in_memory().unwrap();
    music.scan(&index);
    let newest = all().sorted(Sort::Added, true);
    assert_eq!(titles(&index, &newest), ["New", "Mid", "Old"]);
    // listed again with another time and another title: it is the track it was, added
    // when it was
    music.catalog(
        "shop",
        Some(vec![page(&[
            ("old", got("Old again", 9_000)),
            ("new", got("New", 3_000)),
            ("mid", got("Mid", 2_000)),
        ])]),
    );
    music.scan(&index);
    assert_eq!(titles(&index, &newest), ["New", "Mid", "Old again"]);
}

#[test]
fn a_catalogs_tracks_file_their_folders() {
    let music = Music::default();
    let in_folder = |title: &str, folder: &str| Read {
        folder: folder.into(),
        ..read("Sky", "Clouds", 1, title)
    };
    music.catalog(
        "phone",
        Some(vec![page(&[
            ("1", in_folder("Mist", "Music/Ambient")),
            ("2", in_folder("Rain", "Music/Ambient")),
            ("3", in_folder("Wind", "Music/Acoustic")),
        ])]),
    );
    let index = Index::in_memory().unwrap();
    music.scan(&index);

    assert_eq!(index.folder_count("").unwrap(), 2);
    let folders = index.folders("", 0, 10).unwrap();
    let names: Vec<(&str, i64)> = folders
        .iter()
        .map(|f| (f.name.as_str(), f.tracks))
        .collect();
    assert_eq!(names, [("Music/Acoustic", 1), ("Music/Ambient", 2)]);

    let ambient = folders.iter().find(|f| f.name == "Music/Ambient").unwrap();
    let in_ambient = index
        .tracks(&View::of(Scope::Folder(ambient.id)), 0, 10)
        .unwrap();
    let locs: Vec<&str> = in_ambient.iter().map(|t| t.location.as_str()).collect();
    assert_eq!(locs, ["source:phone/1", "source:phone/2"]);

    // Index::at still finds catalog tracks that carry a folder.
    let looked = index.at(&["source:phone/1".to_string()]).unwrap();
    assert_eq!(looked.len(), 1);
    assert_eq!(looked[0].title, "Mist");

    // Moving the only track out of Music/Acoustic preserves plays and prunes the empty folder.
    index
        .played(std::path::Path::new("source:phone/3"), 5_000)
        .unwrap();
    music.catalog(
        "phone",
        Some(vec![page(&[
            ("1", in_folder("Mist", "Music/Ambient")),
            ("2", in_folder("Rain", "Music/Ambient")),
            ("3", in_folder("Wind", "Music/Ambient")),
        ])]),
    );
    music.scan(&index);
    let after = index.folders("", 0, 10).unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(
        (after[0].name.as_str(), after[0].tracks),
        ("Music/Ambient", 3)
    );
    let wind = &index.at(&["source:phone/3".to_string()]).unwrap()[0];
    assert_eq!(wind.plays, 1);
}
