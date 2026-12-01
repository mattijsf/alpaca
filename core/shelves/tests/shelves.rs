// SPDX-License-Identifier: GPL-3.0-or-later

//! The places of a library and what is asked of its sources, with a source made up here
//! that answers at once and counts what it is asked.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use alpaca_library::{Scope, Sort, FILES};
use alpaca_shelves::lent::{has, same, track};
use alpaca_shelves::{note, shelves, side_rows, Asked, Asks, Place, Shelf, SideRow};
use alpaca_sources::{Answer, Group, MusicSource, Question, Track};

fn shelf(row: i64, key: &str, name: &str) -> Shelf {
    Shelf {
        row,
        key: key.into(),
        name: name.into(),
    }
}

fn list(of: &str, name: &str) -> (String, Group) {
    let group = Group {
        id: name.to_lowercase(),
        name: name.into(),
        ..Group::default()
    };
    (of.to_string(), group)
}

/// The places among `rows` and what they are called, the headings left out.
fn places(rows: &[SideRow]) -> Vec<(Place, &str)> {
    let mut places = Vec::new();
    for row in rows {
        if let SideRow::At(place, name) = row {
            places.push((*place, name.as_str()));
        }
    }
    places
}

#[test]
fn a_library_of_files_alone_has_its_places_and_no_sources() {
    let rows = side_rows(&[], &[], &[]);
    let heads = rows.iter().filter(|row| matches!(row, SideRow::Head(_)));
    assert_eq!(heads.count(), 2);
    assert_eq!(rows[0], SideRow::Head("Library"));
    assert_eq!(
        places(&rows),
        [
            (Place::Audio, "Music"),
            (Place::Albums, "Albums"),
            (Place::Folders, "Folders"),
            (Place::Genres, "Genres"),
            (Place::Added, "Recently Added"),
            (Place::MostPlayed, "Most Played"),
            (Place::LastPlayed, "Recently Played"),
            (Place::Unplayed, "Never Played"),
        ]
    );
    assert!(shelves(Vec::new()).is_empty());
}

#[test]
fn a_source_is_a_place_and_has_its_playlists_under_it_when_they_are_shown() {
    let catalog = |id, key: &str, name: &str| alpaca_library::Group {
        id,
        name: name.into(),
        by: key.into(),
        ..alpaca_library::Group::default()
    };
    let sources = shelves(vec![
        catalog(3, "shop", "The Shop"),
        catalog(5, "club", "Club"),
    ]);
    assert_eq!(
        sources,
        [
            shelf(FILES, "", "Files"),
            shelf(3, "shop", "The Shop"),
            shelf(5, "club", "Club")
        ]
    );
    let lists = [
        list("shop", "Driving"),
        list("club", "Late"),
        list("shop", "Quiet"),
    ];
    // out of sight until a source's are asked for
    let rows = side_rows(&sources, &lists, &[]);
    assert_eq!(
        places(&rows)[8..],
        [
            (Place::Playlists, "Playlists"),
            (Place::Source(FILES), "Files"),
            (Place::Source(3), "The Shop"),
            (Place::Source(5), "Club"),
        ]
    );
    assert_eq!(rows[11], SideRow::Head("Sources"));
    // each under its source, by its place among all of them
    let rows = side_rows(&sources, &lists, &["shop".to_string()]);
    assert_eq!(
        places(&rows)[9..],
        [
            (Place::Source(FILES), "Files"),
            (Place::Source(3), "The Shop"),
            (Place::List(0), "Driving"),
            (Place::List(2), "Quiet"),
            (Place::Source(5), "Club"),
        ]
    );
    // the files have no key: a playlist with none is nobody's, also when that is "shown"
    let rows = side_rows(&sources, &[list("", "Stray")], &[String::new()]);
    assert!(!places(&rows).iter().any(|(_, name)| *name == "Stray"));
}

#[test]
fn a_place_says_which_tracks_it_has_and_how_they_come() {
    let own = (Sort::Library, false);
    // where artists, albums, folders or genres narrow the tracks, what is picked does
    for (place, picked) in [
        (Place::Audio, Scope::Artist(4)),
        (Place::Source(2), Scope::Artist(4)),
        (Place::Albums, Scope::Album(7)),
        (Place::Folders, Scope::Folder(4)),
        (Place::Genres, Scope::Genre(4)),
        (Place::Source(FILES), Scope::All),
    ] {
        assert_eq!(place.tracks(picked), (picked, own), "{place:?}");
    }
    // the lists the library makes have their tracks and their order, whatever was picked
    let picked = Scope::Album(9);
    assert_eq!(
        Place::Added.tracks(picked),
        (Scope::All, (Sort::Added, true))
    );
    assert_eq!(
        Place::MostPlayed.tracks(picked),
        (Scope::Played, (Sort::Plays, true))
    );
    assert_eq!(
        Place::LastPlayed.tracks(picked),
        (Scope::Played, (Sort::LastPlayed, true))
    );
    assert_eq!(Place::Unplayed.tracks(picked), (Scope::Unplayed, own));
    // a playlist's tracks are not the index's
    assert_eq!(Place::List(1).tracks(picked), (Scope::All, own));
    assert_eq!(Place::Playlists.tracks(Scope::Artist(9)), (Scope::All, own));
}

#[test]
fn what_is_picked_narrows_by_what_the_place_lists_first() {
    assert_eq!(Place::Audio.narrowed(None, Some(4)), Scope::Artist(4));
    assert_eq!(Place::Source(2).narrowed(None, Some(4)), Scope::Artist(4));
    assert_eq!(Place::Albums.narrowed(None, Some(4)), Scope::Artist(4));
    assert_eq!(Place::Playlists.narrowed(None, Some(4)), Scope::Artist(4));
    assert_eq!(Place::Folders.narrowed(None, Some(4)), Scope::Folder(4));
    assert_eq!(Place::Genres.narrowed(None, Some(4)), Scope::Genre(4));
    // an album picked is what the tracks are of, wherever
    for place in [Place::Audio, Place::Folders, Place::Genres, Place::Albums] {
        assert_eq!(place.narrowed(Some(7), Some(4)), Scope::Album(7));
    }
    assert_eq!(Place::Albums.narrowed(None, None), Scope::All);
    assert_eq!(
        (Place::Source(2).source(), Place::Audio.source()),
        (Some(2), None)
    );
    let narrowed_by_artist = [Place::Audio, Place::Source(FILES)];
    assert!(narrowed_by_artist.iter().all(|place| place.by_artist()));
    assert!(!Place::Albums.by_artist() && Place::Albums.has_albums());
    assert!(!Place::Genres.has_albums() && !Place::Genres.in_list());
    assert!(Place::Playlists.in_list() && Place::List(0).in_list());
}

#[test]
fn an_empty_place_says_why() {
    let (asking, unanswered, quiet) = (Asked::Asking, Asked::Unanswered, Asked::Answered);
    assert_eq!(note(asking, Some("Shop"), None, false), "Asking Shop…");
    assert_eq!(note(asking, None, None, true), "Asking the sources…");
    assert_eq!(
        note(unanswered, Some("Shop"), None, true),
        "Shop did not answer"
    );
    assert_eq!(
        note(unanswered, None, Some("Club"), false),
        "Club did not answer"
    );
    assert_eq!(note(quiet, Some("Shop"), None, true), "Nothing found");
    assert_eq!(note(quiet, None, None, true), "Nothing found");
    assert_eq!(
        note(quiet, Some("Shop"), None, false),
        "Shop gave no tracks for this playlist"
    );
    assert_eq!(
        note(quiet, None, Some("Club"), false),
        "Club gave no tracks for it"
    );
    // the playlist's source before the one a search found something at
    assert_eq!(
        note(asking, Some("Shop"), Some("Club"), false),
        "Asking Shop…"
    );
    assert_eq!(
        note(quiet, Some("Shop"), Some("Club"), false),
        "Shop gave no tracks for this playlist"
    );
    assert_eq!(note(quiet, None, None, false), "");
    // a source that could not say is of no matter where nothing is asked of one
    assert_eq!(note(unanswered, None, None, false), "");
    assert_eq!(note(unanswered, None, None, true), "Nothing found");
}

fn song(id: &str, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: "Sky".into(),
        album: "Clouds".into(),
        length_ms: 200_000,
        number: 3,
        year: 1999,
        genre: "Ambient".into(),
        ..Track::default()
    }
}

#[test]
fn a_sources_track_is_listed_at_its_place_there() {
    let listed = track(&shelf(3, "shop", "The Shop"), &song("s1", "Mist"));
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
    // found by every word typed, in its title, artist or album
    assert!(has(&song("s1", "Mist"), "clou MIST") && has(&song("s1", "Mist"), ""));
    assert!(!has(&song("s1", "Mist"), "mist rain"));
    assert!(same("The Band", "the band") && !same("The Band", "The Bands"));
}

/// A source that answers from what it is made up with, and counts the questions.
#[derive(Default)]
struct Shop {
    asked: AtomicUsize,
    /// Whether it cannot answer just now.
    away: AtomicBool,
}

impl MusicSource for Shop {
    fn id(&self) -> &'static str {
        "shop"
    }

    fn name(&self) -> &'static str {
        "The Shop"
    }

    /// Three pages of two tracks to any question about tracks, a playlist to the others.
    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        if self.away.load(Ordering::Relaxed) {
            return Err("away".into());
        }
        let mut answer = Answer::default();
        match question {
            Question::Tracks(of) => {
                let at = page * 2;
                answer.tracks = vec![
                    song(&format!("{of}{at}"), "One"),
                    song(&format!("{of}{}", at + 1), "Two"),
                ];
                answer.more = page < 2;
            }
            _ => answer.groups = vec![list("shop", "Driving").1],
        }
        Ok(answer)
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn Read + Send>, String> {
        Err("no sound".into())
    }
}

/// The questions asked at once, on the thread that asks.
fn asks() -> Asks {
    Asks::new(|work| {
        work();
        true
    })
}

fn made() -> (Arc<Shop>, Arc<dyn MusicSource>) {
    let shop = Arc::new(Shop::default());
    (shop.clone(), shop)
}

#[test]
fn a_question_is_asked_once_a_page_at_a_time_and_its_answer_kept() {
    let (shop, source) = made();
    let mut asks = asks();
    let tracks = Question::Tracks("a".into());
    // asked with the first look, and there once the answers are taken
    assert!(asks.get(&source, &tracks, 100).is_none());
    assert!(asks.known(&source, &tracks).is_none() && asks.waiting());
    assert!(asks.take() && !asks.waiting());
    assert_eq!(asks.came(), 1);
    let answer = asks.get(&source, &tracks, 100).unwrap();
    let ids: Vec<&str> = answer.tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a0", "a1", "a2", "a3", "a4", "a5"]);
    assert_eq!(shop.asked.load(Ordering::Relaxed), 3);
    // looked at again: nothing is asked
    assert!(asks.get(&source, &tracks, 100).is_some());
    assert!(asks.known(&source, &tracks).is_some() && !asks.take());
    assert_eq!(shop.asked.load(Ordering::Relaxed), 3);
    // no more than is wanted, and no page after it has that
    let few = Question::Tracks("b".into());
    asks.get(&source, &few, 3);
    asks.take();
    assert_eq!(asks.get(&source, &few, 3).unwrap().tracks.len(), 3);
    assert_eq!(shop.asked.load(Ordering::Relaxed), 5);
    // another kind of question is another question
    asks.get(&source, &Question::Playlists, 10);
    asks.take();
    let lists = asks.get(&source, &Question::Playlists, 10).unwrap();
    assert_eq!(lists.groups[0].name, "Driving");
}

#[test]
fn an_answer_let_go_is_asked_for_again() {
    let (shop, source) = made();
    let mut asks = asks();
    let (tracks, lists) = (Question::Tracks("a".into()), Question::Playlists);
    for question in [&tracks, &lists] {
        asks.get(&source, question, 100);
    }
    asks.take();
    let (asked, came) = (shop.asked.load(Ordering::Relaxed), asks.came());
    // one question let go: what was drawn with it is out of date, the other stays
    asks.forget_one(&source, &lists);
    assert!(asks.came() > came);
    assert!(asks.known(&source, &lists).is_none() && asks.known(&source, &tracks).is_some());
    assert!(asks.get(&source, &lists, 100).is_none());
    assert_eq!(shop.asked.load(Ordering::Relaxed), asked + 1);
    asks.take();
    // all of them let go
    asks.forget();
    assert!(asks.known(&source, &tracks).is_none() && asks.known(&source, &lists).is_none());
}

#[test]
fn a_source_that_cannot_say_has_nothing_for_a_while_and_is_not_asked_meanwhile() {
    let (shop, source) = made();
    shop.away.store(true, Ordering::Relaxed);
    let mut asks = asks();
    let lists = Question::Playlists;
    assert!(asks.get(&source, &lists, 10).is_none());
    assert!(asks.take() && asks.failed());
    // nothing, which is not an answer that is known
    let nothing = asks.get(&source, &lists, 10).unwrap();
    assert!(nothing.groups.is_empty() && nothing.tracks.is_empty());
    assert!(asks.known(&source, &lists).is_none());
    assert_eq!(shop.asked.load(Ordering::Relaxed), 1);
    // let go by hand, it is asked at once, and answers now that it is back
    shop.away.store(false, Ordering::Relaxed);
    asks.forget_one(&source, &lists);
    asks.get(&source, &lists, 10);
    assert!(asks.take() && !asks.failed());
    assert_eq!(asks.get(&source, &lists, 10).unwrap().groups.len(), 1);
}

#[test]
fn the_answers_looked_at_longest_ago_go_first() {
    let (shop, source) = made();
    let mut asks = asks();
    let of = |n: usize| Question::Tracks(format!("album{n}"));
    for n in 0..48 {
        asks.get(&source, &of(n), 2);
    }
    asks.take();
    // the first is looked at again, and one more than are kept is asked
    assert!(asks.get(&source, &of(0), 2).is_some());
    asks.get(&source, &of(48), 2);
    asks.take();
    let asked = shop.asked.load(Ordering::Relaxed);
    // the second went, the first and the newest are there
    assert!(asks.known(&source, &of(1)).is_none());
    assert!(asks.known(&source, &of(0)).is_some() && asks.known(&source, &of(48)).is_some());
    assert_eq!(shop.asked.load(Ordering::Relaxed), asked);
}

/// Whether the next question can be started: [`now_and_then`] says no once.
static STARTS: AtomicBool = AtomicBool::new(false);

/// What does not start the first question it is handed, and runs the ones after at once.
fn now_and_then(work: Box<dyn FnOnce() + Send>) -> bool {
    if STARTS.swap(true, Ordering::Relaxed) {
        work();
        return true;
    }
    false
}

#[test]
fn a_question_that_could_not_be_started_is_started_by_the_next_look() {
    let (shop, source) = made();
    let mut asks = Asks::new(now_and_then);
    assert!(asks.get(&source, &Question::Playlists, 10).is_none());
    assert!(!asks.waiting() && !asks.take() && !asks.failed());
    assert_eq!(shop.asked.load(Ordering::Relaxed), 0);
    // nothing was kept of it: the next look asks, with no wait
    assert!(asks.get(&source, &Question::Playlists, 10).is_none());
    assert!(asks.take());
    assert_eq!(shop.asked.load(Ordering::Relaxed), 1);
    assert!(asks.known(&source, &Question::Playlists).is_some());
}

/// What keeps the work it is handed for [`LATER`] to run: a source that takes its time.
fn later(work: Box<dyn FnOnce() + Send>) -> bool {
    LATER.lock().unwrap().push(work);
    true
}

static LATER: std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>> = std::sync::Mutex::new(Vec::new());

#[test]
fn a_question_being_asked_stays_and_an_answer_nobody_waits_for_is_dropped() {
    let (shop, source) = made();
    let mut asks = Asks::new(later);
    let lists = Question::Playlists;
    assert!(asks.get(&source, &lists, 10).is_none() && asks.waiting());
    // asked again while it is asked: nothing more is started, and it is not let go
    let came = asks.came();
    assert!(asks.get(&source, &lists, 10).is_none());
    asks.forget_one(&source, &lists);
    assert!(asks.waiting());
    assert_eq!((asks.came(), LATER.lock().unwrap().len()), (came, 1));
    // every answer let go while the source still thinks: its answer is nobody's
    asks.forget();
    for work in LATER.lock().unwrap().drain(..) {
        work();
    }
    assert_eq!(shop.asked.load(Ordering::Relaxed), 1);
    assert!(!asks.take() && asks.known(&source, &lists).is_none());
}

#[cfg(feature = "threads")]
#[test]
fn by_default_a_question_is_asked_on_another_thread() {
    let (shop, source) = made();
    let mut asks = Asks::default();
    assert!(asks.get(&source, &Question::Playlists, 10).is_none());
    // the answer comes when the thread is through
    let waited = std::time::Instant::now();
    while !asks.take() {
        assert!(waited.elapsed().as_secs() < 10, "no answer came");
        std::thread::yield_now();
    }
    assert_eq!(shop.asked.load(Ordering::Relaxed), 1);
    assert!(asks.known(&source, &Question::Playlists).is_some());
}
