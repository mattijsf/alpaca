// SPDX-License-Identifier: GPL-3.0-or-later

//! What a library asks its sources for what is picked, and what comes of their answers:
//! an index with a file and a shop's catalog in it, and the shop and a club made up here,
//! answering at once and keeping what they were asked.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use alpaca_library::scan::{scan, Entry, Job};
use alpaca_library::{Catalog, Index, FILES};
use alpaca_shelves::lists::{forgotten, found_again, gathered, Listed};
use alpaca_shelves::looks::{Lent, Look, Picked};
use alpaca_shelves::{shelves, Asks, Place, Shelf};
use alpaca_sources::{Answer, Group, Kind, MusicSource, Question, Track};

fn song(id: &str, artist: &str, album: &str, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        ..Track::default()
    }
}

fn group(id: &str, name: &str, detail: &str, kind: Kind) -> Group {
    Group {
        id: id.into(),
        name: name.into(),
        detail: detail.into(),
        kind,
    }
}

/// A source that keeps what it was asked. The shop's catalog is two songs of Sky's album
/// Clouds, and it knows more: playlists, another artist and other albums, each with
/// tracks. The club has one playlist.
struct Made {
    id: &'static str,
    /// The questions it was asked, as their kind and what they were about.
    asked: Mutex<Vec<String>>,
    away: AtomicBool,
}

impl Made {
    fn new(id: &'static str) -> Arc<Made> {
        Arc::new(Made {
            id,
            asked: Mutex::new(Vec::new()),
            away: AtomicBool::new(false),
        })
    }

    /// What it was asked since the last look, which empties it.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn shop(kind: &str, about: &str) -> Answer {
        let mist = song("s1", "Sky", "Clouds", "Mist");
        let storm = song("x9", "Sky", "Weather", "Storm");
        let gale = song("w1", "Wind", "Gusts", "Gale");
        let gust = song("w2", "Wind", "Gusts", "Gust");
        let mut answer = Answer::default();
        match (kind, about) {
            ("playlists", _) => {
                answer.groups = vec![
                    group("d", "Driving", "", Kind::Playlist),
                    group("", "Nameless", "", Kind::Playlist),
                    group("q", "Quiet", "", Kind::Playlist),
                ];
            }
            ("tracks", "d" | "a1") => answer.tracks = vec![mist, storm],
            ("tracks", "a2") => answer.tracks = vec![gale, gust],
            ("tracks", "g1") => answer.tracks = vec![gale],
            ("search", _) => {
                answer.tracks = vec![mist, storm];
                answer.groups = vec![
                    group("a1", "sky", "", Kind::Artist),
                    group("a2", "Wind", "", Kind::Artist),
                    group("", "Nobody", "", Kind::Artist),
                    group("b1", "clouds", "SKY", Kind::Album),
                    group("b2", "Weather", "Sky", Kind::Album),
                    group("b3", "Clouds", "Somebody Else", Kind::Album),
                    group("b4", "Clouds", "", Kind::Album),
                ];
            }
            ("albums", "a1") => {
                answer.groups = vec![
                    group("b1", "CLOUDS", "Sky", Kind::Album),
                    group("b2", "Weather", "Sky", Kind::Album),
                ];
            }
            ("albums", "a2") => {
                answer.groups = vec![
                    group("g1", "Gusts", "Wind", Kind::Album),
                    group("", "Unnamed", "Wind", Kind::Album),
                ];
            }
            _ => {}
        }
        answer
    }
}

impl MusicSource for Made {
    fn id(&self) -> &str {
        self.id
    }

    fn name(&self) -> &str {
        self.id
    }

    fn ask(&self, question: &Question, _: u32) -> Result<Answer, String> {
        let (kind, about) = question.words();
        self.asked.lock().unwrap().push(format!("{kind} {about}"));
        if self.away.load(Ordering::Relaxed) {
            return Err("away".into());
        }
        Ok(match (self.id, kind) {
            ("shop", _) => Made::shop(kind, about),
            (_, "playlists") => Answer {
                groups: vec![group("l", "Late", "", Kind::Playlist)],
                ..Answer::default()
            },
            _ => Answer::default(),
        })
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn Read + Send>, String> {
        Err("no sound".into())
    }
}

/// An index, the sources and the library's shelves: the files, with one song by Wind;
/// the shop, with its catalog listed; the club, with nothing listed.
struct Library {
    index: Index,
    shop: Arc<Made>,
    club: Arc<Made>,
    sources: Vec<Arc<dyn MusicSource>>,
    shelves: Vec<Shelf>,
    asks: Asks,
}

fn library() -> Library {
    let index = Index::in_memory().unwrap();
    let catalog = |key: &str| Catalog {
        key: key.into(),
        name: key.into(),
        place: format!("source:{key}/"),
        stamp: String::new(),
    };
    let read = |artist: &str, album: &str, number: i32, title: &str| alpaca_library::Read {
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        track: number,
        ..alpaca_library::Read::default()
    };
    let file = |name: &str, folder: bool| Entry {
        name: name.into(),
        folder,
        stamp: (1, 1),
    };
    let job = Job {
        folders: &[PathBuf::from("/music")],
        list: &|folder| {
            let top = folder == Path::new("/music");
            Some(vec![if top {
                file("Wind", true)
            } else {
                file("Breeze.mp3", false)
            }])
        },
        read: &|_| Some(read("Wind", "Air", 1, "Breeze")),
        stop: &AtomicBool::new(false),
        catalogs: &[catalog("shop"), catalog("club")],
        page: &|catalog, _| {
            let listed = vec![
                ("s1".to_string(), read("Sky", "Clouds", 1, "Mist")),
                ("s2".to_string(), read("Sky", "Clouds", 2, "Rain")),
            ];
            let has = if catalog.key == "shop" {
                listed
            } else {
                Vec::new()
            };
            Some((has, false))
        },
        // the shop lists Sky among the artists the listener keeps there
        artists: &|catalog| {
            let sky = vec![("a1".to_string(), "Sky".to_string())];
            Some(if catalog.key == "shop" {
                sky
            } else {
                Vec::new()
            })
        },
    };
    scan(&index, &job, &mut |_| {}).unwrap();
    let shelves = shelves(index.catalogs().unwrap());
    let keys: Vec<&str> = shelves.iter().map(|shelf| shelf.key.as_str()).collect();
    assert_eq!(keys, ["", "shop", "club"]);
    let (shop, club) = (Made::new("shop"), Made::new("club"));
    Library {
        index,
        sources: vec![shop.clone(), club.clone()],
        shop,
        club,
        shelves,
        asks: Asks::new(|work| {
            work();
            true
        }),
    }
}

/// Nothing picked, at `place` of a library with the sources `shelves`.
fn at(place: Place, shelves: &[Shelf]) -> Picked<'_> {
    Picked {
        place,
        shelves,
        list: None,
        artist: None,
        bare: false,
        album: None,
        found: (None, None),
    }
}

impl Library {
    /// What the sources have for `picked` with `typed`, the typing rested and the picking
    /// settled or not, as they said so far.
    fn look(&mut self, picked: &Picked, typed: &str, rests: (bool, bool)) -> Look {
        let mut asked = (&mut self.asks, self.sources.as_slice());
        picked.look(&self.index, &mut asked, typed, rests, false)
    }

    /// The same once the sources answered what that look asked.
    fn answered(&mut self, picked: &Picked, typed: &str) -> Look {
        self.look(picked, typed, (true, true));
        self.asks.take();
        self.look(picked, typed, (true, true))
    }
}

/// The titles of the tracks a look gave, each with where it plays from and its number.
fn tracks(look: &Look) -> Vec<(&str, &str, i32)> {
    let mut said = Vec::new();
    for track in &look.beyond {
        said.push((track.title.as_str(), track.location.as_str(), track.track));
    }
    said
}

/// The groups a look gave: where the source of each is among the library's, its name and
/// the word more about it.
fn names(lent: &[Lent]) -> Vec<(usize, &str, &str)> {
    let mut said = Vec::new();
    for (at, group) in lent {
        said.push((*at, group.name.as_str(), group.detail.as_str()));
    }
    said
}

fn listed(key: &str, id: &str, name: &str) -> Listed {
    (key.to_string(), group(id, name, "", Kind::Playlist))
}

fn asked(what: &str) -> Vec<String> {
    vec![what.to_string()]
}

#[test]
fn a_playlists_tracks_are_asked_for_once_the_picking_rests_and_come_numbered() {
    let mut library = library();
    let (shelves, shop) = (library.shelves.clone(), library.shop.clone());
    let driving = listed("shop", "d", "Driving");
    let picked = Picked {
        list: Some(&driving),
        ..at(Place::List(0), &shelves)
    };
    // stepped over on the way to another: the source is not asked, though it is to be
    let stepped = library.look(&picked, "", (true, false));
    assert!(tracks(&stepped).is_empty() && stepped.asking && shop.asked().is_empty());
    // picked: asked, and there once the answer is taken
    assert!(library.look(&picked, "", (true, true)).asking);
    library.asks.take();
    let there = library.look(&picked, "", (true, true));
    assert_eq!(
        tracks(&there),
        [
            ("Mist", "source:shop/s1", 1),
            ("Storm", "source:shop/x9", 2)
        ]
    );
    assert!(!there.asking && !there.failed);
    assert_eq!(there.beyond[0].source, shelves[1].row);
    assert_eq!(shop.asked(), asked("tracks d"));
    // searched: those that have every word, numbered as they show; no source is asked
    // what it finds, where a playlist shows
    let found = library.look(&picked, "sto", (true, true));
    assert_eq!(tracks(&found), [("Storm", "source:shop/x9", 1)]);
    assert!(tracks(&library.look(&picked, "mist storm", (true, true))).is_empty());
    // known now, it shows also while the picking has not rested
    assert_eq!(tracks(&library.look(&picked, "", (true, false))).len(), 2);
    assert!(shop.asked().is_empty());
}

#[test]
fn the_place_of_all_the_playlists_waits_for_them_and_a_playlist_does_not() {
    let mut library = library();
    let shelves = library.shelves.clone();
    let mut look = |place: Place, listing: bool| {
        let mut asked = (&mut library.asks, library.sources.as_slice());
        at(place, &shelves).look(&library.index, &mut asked, "", (true, true), listing)
    };
    assert!(look(Place::Playlists, true).asking);
    assert!(!look(Place::Playlists, false).asking);
    // none picked: nothing is asked for
    assert!(!look(Place::List(0), true).asking);
    assert!(library.shop.asked().is_empty());
}

#[test]
fn a_playlist_whose_source_cannot_say_is_told_so() {
    let mut library = library();
    let shelves = library.shelves.clone();
    library.shop.away.store(true, Ordering::Relaxed);
    let driving = listed("shop", "d", "Driving");
    let picked = Picked {
        list: Some(&driving),
        ..at(Place::List(0), &shelves)
    };
    let failed = library.answered(&picked, "");
    assert!(failed.failed && !failed.asking && failed.beyond.is_empty());
    // a playlist of a source the library does not have down its side: nothing
    let stray = listed("nowhere", "d", "Driving");
    let of_nowhere = Picked {
        list: Some(&stray),
        ..at(Place::List(0), &shelves)
    };
    let none = library.look(&of_nowhere, "", (true, true));
    assert!(!none.asking && !none.failed && none.beyond.is_empty());
    // a source that is down the side with nothing to ask it by: nothing
    let mut asked = (&mut library.asks, &library.sources[1..]);
    let gone = picked.look(&library.index, &mut asked, "", (true, true), false);
    assert!(!gone.asking && !gone.failed && gone.beyond.is_empty());
}

#[test]
fn a_search_adds_what_a_source_finds_that_the_index_does_not_hold() {
    let mut library = library();
    let (shelves, shop) = (library.shelves.clone(), library.shop.clone());
    let everywhere = at(Place::Audio, &shelves);
    // one letter is no search to ask a source for
    let short = library.look(&everywhere, "s", (true, true));
    assert!(!short.asking && shop.asked().is_empty());
    // while the typing goes on the sources are not asked, and are said to be still
    let typing = library.look(&everywhere, "sky", (false, true));
    assert!(typing.asking && shop.asked().is_empty());
    let found = library.answered(&everywhere, "sky");
    assert!(!found.asking);
    // Mist is in the index. The artists it holds are not found again, however the
    // source spells them, nor is the album it holds by the same artist or by nobody
    // said; a group with no id cannot be asked about
    assert_eq!(tracks(&found), [("Storm", "source:shop/x9", 0)]);
    assert!(found.artists.is_empty());
    assert_eq!(
        names(&found.albums),
        [(1, "Weather", "Sky"), (1, "Clouds", "Somebody Else")]
    );
    assert_eq!(shop.asked(), asked("search sky"));
    assert_eq!(library.club.asked(), asked("search sky"));
    // in the shop's place only the shop is asked, and what the files hold is not the
    // shop's: Wind is found there
    let in_shop = at(Place::Source(shelves[1].row), &shelves);
    let found = library.answered(&in_shop, "sky");
    assert_eq!(names(&found.artists), [(1, "Wind", "")]);
    assert_eq!(tracks(&found).len(), 1);
    assert!(library.club.asked().is_empty());
    // the files' place asks no source
    let in_files = at(Place::Source(FILES), &shelves);
    let found = library.look(&in_files, "sky", (true, true));
    assert!(found.beyond.is_empty() && found.artists.is_empty() && !found.asking);
    assert!(shop.asked().is_empty());
}

#[test]
fn an_artist_found_at_a_source_shows_its_albums_and_what_it_plays_there() {
    let mut library = library();
    let (shelves, shop) = (library.shelves.clone(), library.shop.clone());
    let wind: Lent = (1, group("a2", "Wind", "", Kind::Artist));
    let gusts: Lent = (1, group("g1", "Gusts", "", Kind::Album));
    let of_wind = Picked {
        found: (Some(&wind), None),
        ..at(Place::Audio, &shelves)
    };
    // while the picking goes on the source is asked what the search finds, and no more
    let stepping = library.look(&of_wind, "wind", (true, false));
    assert!(stepping.asking);
    assert_eq!(shop.asked(), asked("search wind"));
    let found = library.answered(&of_wind, "wind");
    assert!(!found.asking);
    // the artist has the albums to itself, and whose they are shows in the list of
    // artists; its tracks are what shows, not what the search found besides
    assert_eq!(names(&found.albums), [(1, "Gusts", "")]);
    assert_eq!(
        tracks(&found),
        [("Gale", "source:shop/w1", 0), ("Gust", "source:shop/w2", 0)]
    );
    assert_eq!(shop.asked(), ["albums a2", "tracks a2"]);
    // one of its albums picked: that album's tracks and no others
    let of_gusts = Picked {
        found: (Some(&wind), Some(&gusts)),
        ..at(Place::Audio, &shelves)
    };
    let found = library.answered(&of_gusts, "wind");
    assert_eq!(tracks(&found), [("Gale", "source:shop/w1", 0)]);
    // what a source has of an artist picked there shows whole, also what the index holds
    let sky: Lent = (1, group("a1", "sky", "", Kind::Artist));
    let of_sky = Picked {
        found: (Some(&sky), None),
        ..at(Place::Audio, &shelves)
    };
    let found = library.answered(&of_sky, "sky");
    assert_eq!(
        tracks(&found),
        [
            ("Mist", "source:shop/s1", 0),
            ("Storm", "source:shop/x9", 0)
        ]
    );
    assert_eq!(
        names(&found.albums),
        [(1, "CLOUDS", ""), (1, "Weather", "")]
    );
}

#[test]
fn an_artist_of_the_library_that_a_source_lists_shows_what_the_source_has_besides() {
    let mut library = library();
    let (shelves, shop) = (library.shelves.clone(), library.shop.clone());
    let sky = library.index.artist_named(None, "Sky").unwrap().unwrap().1;
    let of_sky = Picked {
        artist: Some((sky.id, "Sky")),
        ..at(Place::Audio, &shelves)
    };
    let found = library.answered(&of_sky, "");
    // the album the library holds of Sky is not listed again; the track it holds
    // shows above already
    assert_eq!(names(&found.albums), [(1, "Weather", "")]);
    assert_eq!(tracks(&found), [("Storm", "source:shop/x9", 0)]);
    assert_eq!(shop.asked(), ["albums a1", "tracks a1"]);
    // an album of the library picked: its tracks are the index's alone
    let an_album = Picked {
        album: Some(7),
        ..of_sky
    };
    let found = library.look(&an_album, "", (true, true));
    assert!(tracks(&found).is_empty());
    assert_eq!(names(&found.albums), [(1, "Weather", "")]);
    // while something is searched for, the artist's tracks are the index's alone and
    // its albums too: not what the search found, nor what the source has besides
    let searched = library.answered(&of_sky, "sk");
    assert!(searched.albums.is_empty() && searched.beyond.is_empty());
    assert_eq!(shop.asked(), asked("search sk"));
    // unless the library holds no track of it: then it is what the source has
    let bare = Picked {
        bare: true,
        ..of_sky
    };
    let found = library.look(&bare, "sk", (true, true));
    assert_eq!(names(&found.albums), [(1, "Weather", "")]);
    assert_eq!(tracks(&found), [("Storm", "source:shop/x9", 0)]);
    assert!(shop.asked().is_empty());
}

#[test]
fn the_playlists_are_those_the_sources_said_and_stay_while_one_cannot_say() {
    let mut library = library();
    let shelves = library.shelves.clone();
    let (shop, club) = (library.shop.clone(), library.club.clone());
    let gather = |library: &mut Library, out: &[String], ask: bool, before: &[Listed]| {
        let mut asked = (&mut library.asks, library.sources.as_slice());
        gathered(&shelves, &mut asked, out, ask, before)
    };
    // not asked for where no playlist shows
    assert_eq!(gather(&mut library, &[], false, &[]), (None, false));
    assert!(shop.asked().is_empty());
    // asked: none yet, then those with an id, the sources one after the other
    assert_eq!(gather(&mut library, &[], true, &[]), (None, true));
    library.asks.take();
    let all = vec![
        listed("shop", "d", "Driving"),
        listed("shop", "q", "Quiet"),
        listed("club", "l", "Late"),
    ];
    assert_eq!(
        gather(&mut library, &[], true, &[]),
        (Some(all.clone()), false)
    );
    // what is known is listed also where nothing is asked, and the same again is
    // nothing new
    assert_eq!(
        gather(&mut library, &[], false, &[]),
        (Some(all.clone()), false)
    );
    assert_eq!(gather(&mut library, &[], true, &all), (None, false));
    assert_eq!(shop.asked(), asked("playlists "));
    assert_eq!(club.asked(), asked("playlists "));
    // let go, and one of them cannot say: it keeps those it had, the other's are new
    club.away.store(true, Ordering::Relaxed);
    let mut sources = (&mut library.asks, library.sources.as_slice());
    forgotten(&shelves, &mut sources, None, true);
    assert_eq!(gather(&mut library, &[], true, &all), (None, true));
    library.asks.take();
    assert_eq!(gather(&mut library, &[], true, &all), (None, false));
    let before = [listed("shop", "old", "Old"), listed("club", "l", "Late")];
    assert_eq!(
        gather(&mut library, &[], true, &before),
        (Some(all.clone()), false)
    );
    // a source nobody is signed in to has none, and is not asked
    shop.asked();
    club.asked();
    let out = ["shop".to_string()];
    let clubs = vec![listed("club", "l", "Late")];
    assert_eq!(gather(&mut library, &out, true, &all), (Some(clubs), false));
    assert!(shop.asked().is_empty());
    // nor has one that is down the side with nothing to ask it by
    let mut sources = (&mut library.asks, &library.sources[..1]);
    let shops = gathered(&shelves, &mut sources, &[], false, &all)
        .0
        .unwrap();
    assert_eq!(shops, all[..2]);
    // a playlist is found again by its source and its id, whatever it is called
    let renamed = [
        listed("club", "d", "Other"),
        listed("shop", "d", "Driving On"),
    ];
    assert_eq!(found_again(&renamed, ("shop", "d")), Some(1));
    assert_eq!(found_again(&renamed, ("shop", "q")), None);
}

#[test]
fn what_is_let_go_is_asked_for_again() {
    let mut library = library();
    let shelves = library.shelves.clone();
    let shop = library.sources[0].clone();
    let driving = listed("shop", "d", "Driving");
    let (lists, tracks) = (Question::Playlists, Question::Tracks("d".into()));
    let other = Question::Tracks("q".into());
    for question in [&lists, &tracks, &other] {
        library.asks.get(&shop, question, 10);
    }
    library.asks.take();
    let known = |library: &Library, question: &Question| {
        let answer = library.asks.known(&shop, question);
        answer.is_some()
    };
    // nothing picked, and not all of them: nothing goes
    let mut sources = (&mut library.asks, library.sources.as_slice());
    forgotten(&shelves, &mut sources, None, false);
    assert!(known(&library, &lists) && known(&library, &tracks));
    // a playlist picked: its tracks and the playlists of its source; another's stay
    let mut sources = (&mut library.asks, library.sources.as_slice());
    forgotten(&shelves, &mut sources, Some(&driving), false);
    assert!(!known(&library, &lists) && !known(&library, &tracks) && known(&library, &other));
    // all of them: every source's playlists, and no playlist's tracks
    library.asks.get(&shop, &lists, 10);
    library.asks.take();
    let mut sources = (&mut library.asks, library.sources.as_slice());
    forgotten(&shelves, &mut sources, None, true);
    assert!(!known(&library, &lists) && known(&library, &other));
}
