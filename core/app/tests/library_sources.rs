// SPDX-License-Identifier: GPL-3.0-or-later

//! Music sources in the Media Library's window: what a source has beside the files, its
//! playlists, and what a search finds at the source that the library does not hold.

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_sources::{Answer, Group, Kind, MusicSource, Question, Track};
use alpaca_ui::browser::{Narrow, Pane};
use alpaca_ui::panel::Row;

use common::*;

/// A music source as a service is: the listener has an album the files have too and one
/// only the shop has; a playlist and a search reach a track beyond those, and a search
/// an album and an artist beyond them as well.
#[derive(Default)]
struct Shop {
    /// The stamp it gives; none when empty.
    stamp: &'static str,
    /// How often it was asked to list all the listener has there.
    listed: Arc<AtomicUsize>,
    /// How often it was asked for a picture it has.
    pictured: Arc<AtomicUsize>,
    /// Whether the listener keeps artists there: one the library has a track of, and
    /// one it has nothing of.
    keeps: bool,
}

/// A picture file of one color, magenta: four pixels a side.
const MAGENTA_PNG: [u8; 74] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0,
    0, 0, 38, 147, 9, 41, 0, 0, 0, 17, 73, 68, 65, 84, 120, 218, 99, 248, 207, 240, 31, 142, 24,
    136, 227, 0, 0, 61, 33, 31, 225, 165, 206, 57, 252, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];
const MAGENTA: u32 = 0xffff_00ff;

fn track(id: &str, artist: &str, album: &str, number: i32, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        length_ms: 60_000,
        number,
        ..Track::default()
    }
}

impl MusicSource for Shop {
    fn id(&self) -> &'static str {
        "shop"
    }

    fn name(&self) -> &'static str {
        "The Shop"
    }

    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        let rain = || track("r1", "Sky", "Clouds", 1, "Rain");
        let hail = || track("x1", "Sky", "Storms", 4, "Hail");
        let tracks = match (question, page) {
            (Question::Stamp, 0) if !self.stamp.is_empty() => {
                return Ok(Answer {
                    stamp: self.stamp.to_string(),
                    ..Answer::default()
                });
            }
            // all the listener has there, a page each for the two albums
            (Question::Tracks(of), 0) if of.is_empty() => {
                self.listed.fetch_add(1, Ordering::Relaxed);
                vec![
                    track("c2", "Apple", "Core", 2, "Pip"),
                    track("c1", "Apple", "Core", 1, "Seed (Shop)"),
                ]
            }
            (Question::Tracks(of), _) if of.is_empty() => vec![rain()],
            (Question::Tracks(of), 0) if of == "mix" => vec![hail(), rain()],
            // an album and an artist a search finds, and one the library holds already
            (Question::Tracks(of), 0) if of == "storms" => {
                vec![hail(), track("x2", "Sky", "Storms", 5, "Sleet")]
            }
            (Question::Tracks(of), 0) if of == "gale" => {
                vec![track("g1", "Gale", "Winds", 1, "Gust")]
            }
            (Question::Tracks(of), 0) if of == "clouds" => vec![rain(), hail()],
            (Question::Tracks(of), 0) if of == "coral" => {
                vec![track("k1", "Coral", "Reef", 1, "Polyp")]
            }
            // what an artist plays, and an album of one the library has nothing of
            (Question::Tracks(of), 0) if of == "sky" => vec![rain(), hail()],
            (Question::Tracks(of), 0) if of == "winds" => {
                vec![track("g1", "Gale", "Winds", 1, "Gust")]
            }
            (Question::Artists | Question::Albums(_), 0) => {
                let group = |id: &str, name: &str, detail: &str| Group {
                    id: id.into(),
                    name: name.into(),
                    detail: detail.into(),
                    kind: Kind::Unsaid,
                };
                let groups = match question {
                    Question::Artists if self.keeps => {
                        vec![group("sky", "Sky", ""), group("gale", "Gale", "")]
                    }
                    Question::Albums(of) if of == "sky" => vec![
                        group("clouds", "Clouds", "Sky"),
                        group("storms", "Storms", "Sky"),
                    ],
                    Question::Albums(of) if of == "gale" => vec![group("winds", "Winds", "Gale")],
                    _ => Vec::new(),
                };
                return Ok(Answer {
                    groups,
                    ..Answer::default()
                });
            }
            (Question::Playlists, 0) => {
                let mix = Group {
                    id: "mix".into(),
                    name: "A Mix".into(),
                    detail: "2 tracks".into(),
                    kind: Kind::Playlist,
                };
                return Ok(Answer {
                    groups: vec![mix],
                    ..Answer::default()
                });
            }
            (Question::Search(words), 0) => {
                let words = words.to_lowercase();
                let has = |name: &str| name.to_lowercase().contains(&words);
                let tracks = [rain(), hail()].into_iter();
                let group = |id: &str, name: &str, detail: &str, kind| Group {
                    id: id.into(),
                    name: name.into(),
                    detail: detail.into(),
                    kind,
                };
                let groups = [
                    group("clouds", "Clouds", "Sky", Kind::Album),
                    group("storms", "Storms", "Sky", Kind::Album),
                    group("sky", "Sky", "", Kind::Artist),
                    group("gale", "Gale", "", Kind::Artist),
                    group("coral", "Coral", "", Kind::Artist),
                    // of no kind this player knows: passed over
                    group("gales", "Gales and Storms", "", Kind::Unsaid),
                ];
                return Ok(Answer {
                    tracks: tracks
                        .filter(|track| has(&track.title) || has(&track.artist))
                        .collect(),
                    groups: groups.into_iter().filter(|g| has(&g.name)).collect(),
                    ..Answer::default()
                });
            }
            _ => return Err("not asked in this test".into()),
        };
        Ok(Answer {
            tracks,
            more: *question == Question::Tracks(String::new()) && page == 0,
            ..Answer::default()
        })
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn std::io::Read + Send>, String> {
        Err("no sound in this test".into())
    }

    /// The album only the shop has comes with a cover.
    fn picture(&self, track: &str) -> Result<Vec<u8>, String> {
        match track {
            "r1" => {
                self.pictured.fetch_add(1, Ordering::Relaxed);
                Ok(MAGENTA_PNG.to_vec())
            }
            // an album the shop named as a group, by the group's id
            "storms" => Ok(MAGENTA_PNG.to_vec()),
            _ => Err("no picture".into()),
        }
    }
}

/// An app with one file of an album, the shop as its music source, and both scanned.
fn with_shop(name: &str) -> App {
    with(name, Shop::default())
}

/// As [`with_shop`], with `shop` as the shop.
fn with(name: &str, shop: Shop) -> App {
    at(&scratch(name), shop)
}

/// As [`with`], with the settings in the folder `config`.
fn at(config: &Path, shop: Shop) -> App {
    let music = config.join("Music");
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = run(config, shop);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app
}

/// A run of the app with its settings in `config` and `shop` as its music source.
fn run(config: &Path, shop: Shop) -> App {
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.to_path_buf()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.player.borrow_mut().set_sources(vec![Arc::new(shop)]);
    app
}

/// Opens the library's window and steps the app until a cover shows in it. Gives how
/// many of the window's pixels are the cover's.
fn covered(app: &mut App) -> usize {
    app.command(command::LIBRARY);
    app.step();
    let shown = |app: &App| {
        let windows = app.windows();
        let window = windows.iter().find(|v| v.id == LIBRARY_WINDOW).unwrap();
        window.pixels.iter().filter(|p| **p == MAGENTA).count()
    };
    let until = Instant::now() + Duration::from_secs(10);
    while shown(app) == 0 {
        assert!(Instant::now() < until, "no cover came");
        std::thread::sleep(Duration::from_millis(10));
        app.step();
    }
    shown(app)
}

/// Steps the app until the sources have answered what the window asked.
fn answered(app: &mut App) {
    let until = Instant::now() + Duration::from_secs(10);
    app.step();
    while app.library_asking() {
        assert!(Instant::now() < until, "the source does not answer");
        std::thread::sleep(Duration::from_millis(10));
        app.step();
    }
    app.step();
}

/// The playlist: each entry's title and where it plays from.
fn played(app: &App) -> Vec<(String, String)> {
    let player = app.player.borrow();
    let entries = player.entries().iter();
    let said = entries.map(|e| (e.title.clone(), e.path.to_string_lossy().into_owned()));
    said.collect()
}

#[test]
fn what_a_music_source_has_is_in_the_library_beside_the_files() {
    let mut app = with_shop("library-sources");
    let says = |page: &str, label: &str| {
        let pages = app.preference_pages();
        let page = pages.into_iter().find(|p| p.title == page).unwrap();
        page.rows.iter().find(|r| r.label == label).map(Row::value)
    };
    assert_eq!(
        says("Sources", "In the library").as_deref(),
        Some("3 tracks")
    );
    // the album the files have shows once among all the music, from the files
    assert_eq!(says("Library", "Holds").as_deref(), Some("2 tracks"));

    app.command(command::LIBRARY);
    app.step();
    // Return with no track chosen plays all that shows: the file, then what only the shop has
    app.key_in(LIBRARY_WINDOW, "return");
    let all = played(&app);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].0, "Apple - Seed");
    assert!(all[0].1.ends_with("01.wav"));
    assert_eq!(
        all[1],
        ("Sky - Rain".to_string(), "source:shop/r1".to_string())
    );
    // down the side the sources come last: the files, then the shop with all it has
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    app.key_in(LIBRARY_WINDOW, "return");
    let titles: Vec<String> = played(&app).into_iter().map(|(title, _)| title).collect();
    assert_eq!(titles, ["Apple - Seed (Shop)", "Apple - Pip", "Sky - Rain"]);
    // the row above it is the files alone
    app.key_in(LIBRARY_WINDOW, "up");
    app.step();
    app.key_in(LIBRARY_WINDOW, "return");
    let titles: Vec<String> = played(&app).into_iter().map(|(title, _)| title).collect();
    assert_eq!(titles, ["Apple - Seed"]);
    // a search of the shop alone, added to the playlist
    app.key_in(LIBRARY_WINDOW, "down");
    app.type_text(LIBRARY_WINDOW, "pip");
    app.step();
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(played(&app)[1].1, "source:shop/c2");
}

#[test]
fn a_sources_playlists_show_and_play_in_its_order() {
    let mut app = with_shop("library-playlists");
    app.command(command::LIBRARY);
    app.step();
    // Playlists is down the side after the seven places every library has
    app.key_in(LIBRARY_WINDOW, "tab");
    for _ in 0..8 {
        app.key_in(LIBRARY_WINDOW, "down");
    }
    answered(&mut app);
    // the shop's one playlist, picked: its tracks are asked for and come as it has them,
    // the one the library holds and the one it does not
    for key in ["tab", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    let hail = ("Sky - Hail".to_string(), "source:shop/x1".to_string());
    let rain = ("Sky - Rain".to_string(), "source:shop/r1".to_string());
    assert_eq!(played(&app), [hail.clone(), rain.clone()]);
    // Return on its second track plays the playlist from there
    for key in ["tab", "down", "down", "return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    assert_eq!(played(&app).len(), 2);
    assert_eq!(app.player.borrow().index(), 1);
    // what is typed searches the playlist
    app.type_text(LIBRARY_WINDOW, "rai");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "home");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app), [rain]);
}

#[test]
fn a_playlist_pressed_twice_plays_when_its_source_has_said_what_is_in_it() {
    let mut app = with_shop("library-playlist-twice");
    app.command(command::LIBRARY);
    app.step();
    app.key_in(LIBRARY_WINDOW, "tab");
    for _ in 0..8 {
        app.key_in(LIBRARY_WINDOW, "down");
    }
    answered(&mut app);
    // the shop's one playlist, pressed twice before its tracks are known
    let list = library_row(Pane::Artists, Narrow::One, 0);
    library_click(&mut app, list, true);
    answered(&mut app);
    let hail = ("Sky - Hail".to_string(), "source:shop/x1".to_string());
    let rain = ("Sky - Rain".to_string(), "source:shop/r1".to_string());
    assert_eq!(played(&app), [hail.clone(), rain]);
    // the shop gives no sound, so which of the two the player is at is its to say
    let at = app.player.borrow().index();
    assert_eq!(app.library_playing(), [at]);
    // it plays once: the playlist emptied stays empty
    app.player.borrow_mut().clear();
    answered(&mut app);
    assert!(played(&app).is_empty());
    // an album a search found at the shop, pressed twice: the last row of the albums
    for key in ["shift+tab", "home"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.type_text(LIBRARY_WINDOW, "storm");
    answered(&mut app);
    // the line may start by saying that the shop's track could not be played
    let says = app.library_says();
    assert!(says.ends_with("0 tracks"), "{says}");
    assert!(!says.contains("found at the sources"), "{says}");
    library_click(&mut app, library_row(Pane::Albums, Narrow::Two, 1), true);
    answered(&mut app);
    let sleet = ("Sky - Sleet".to_string(), "source:shop/x2".to_string());
    assert_eq!(played(&app), [hail, sleet]);
}

#[test]
fn a_search_also_finds_what_the_source_has_and_the_library_does_not() {
    let mut app = with_shop("library-found");
    app.command(command::LIBRARY);
    app.step();
    // among all the music: the library holds no hail, the shop finds one
    app.type_text(LIBRARY_WINDOW, "hail");
    app.step();
    assert!(
        app.library_asking(),
        "the shop is asked once the typing rests"
    );
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app), [], "nothing is found before it answers");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    let hail = ("Sky - Hail".to_string(), "source:shop/x1".to_string());
    assert_eq!(played(&app), std::slice::from_ref(&hail));
    // what the library holds shows once, though the shop finds it too
    for _ in 0..4 {
        app.key_in(LIBRARY_WINDOW, "delete");
    }
    app.type_text(LIBRARY_WINDOW, "rain");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 1);
    assert_eq!(played(&app)[0].1, "source:shop/r1");
    // in the shop alone, the last place down the side, the same; in the files, nothing
    app.key_in(LIBRARY_WINDOW, "escape");
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.type_text(LIBRARY_WINDOW, "hail");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(played(&app)[1], hail);
    app.key_in(LIBRARY_WINDOW, "up");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(played(&app).len(), 2, "the files have no hail");
    // among all the music again, an artist's name: the library's track of it and the one
    // the shop has besides. With the artist picked, the tracks are the library's of it
    app.key_in(LIBRARY_WINDOW, "escape");
    app.key_in(LIBRARY_WINDOW, "home");
    app.type_text(LIBRARY_WINDOW, "sky");
    answered(&mut app);
    // the line may start by saying that the shop's track could not be played
    let says = app.library_says();
    assert!(
        says.ends_with("2 tracks, 1 of them found at the sources"),
        "{says}"
    );
    for key in ["tab", "down", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    let says = app.library_says();
    assert!(
        says == "1 track" || says.ends_with("  ·  1 track"),
        "{says}"
    );
}

#[test]
fn a_search_shows_the_albums_and_artists_a_source_finds_beyond_the_library() {
    let mut app = with_shop("library-found-groups");
    app.command(command::LIBRARY);
    app.step();
    let clear = |app: &mut App| {
        app.key_in(LIBRARY_WINDOW, "escape");
        app.step();
    };
    // no track is called a storm; the shop has an album of that name, which comes last
    // in the list of albums. Picked, it shows what the shop says is on it
    app.type_text(LIBRARY_WINDOW, "storm");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app), []);
    for key in ["tab", "tab", "tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    let hail = ("Sky - Hail".to_string(), "source:shop/x1".to_string());
    let sleet = ("Sky - Sleet".to_string(), "source:shop/x2".to_string());
    assert_eq!(played(&app), [hail, sleet]);
    // the row for all the albums has what the search finds again: no tracks here
    app.key_in(LIBRARY_WINDOW, "home");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(played(&app).len(), 2);
    // an album the library holds shows once: the last album is the library's, with its
    // one track, not the shop's with two
    clear(&mut app);
    app.type_text(LIBRARY_WINDOW, "clouds");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "end");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 1);
    assert_eq!(played(&app)[0].1, "source:shop/r1");
    // an artist the library has nothing of: last among the artists, with the shop's tracks
    clear(&mut app);
    app.type_text(LIBRARY_WINDOW, "gale");
    answered(&mut app);
    // the keys are with the albums still: one list back are the artists
    for key in ["shift+tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    let gust = ("Gale - Gust".to_string(), "source:shop/g1".to_string());
    assert_eq!(played(&app), std::slice::from_ref(&gust));
    // the albums are the found artist's now, as the shop says them: its one
    app.player.borrow_mut().clear();
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app), [gust]);
    // typing on lets go of it
    app.type_text(LIBRARY_WINDOW, "s");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 1, "nothing is called gales");
    // an artist found at the shop has the albums to itself. The search finds an album
    // of the library's too, by its name; with the found artist picked the albums are
    // the row for all of them alone, which shows what the shop says the artist plays
    clear(&mut app);
    app.type_text(LIBRARY_WINDOW, "co");
    answered(&mut app);
    for key in ["shift+tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    let polyp = ("Coral - Polyp".to_string(), "source:shop/k1".to_string());
    assert_eq!(played(&app), [polyp]);
}

#[test]
fn an_artist_a_source_lists_shows_with_what_the_source_has_of_it() {
    let shop = Shop {
        keeps: true,
        ..Shop::default()
    };
    let mut app = with("library-kept-artists", shop);
    app.command(command::LIBRARY);
    app.step();
    let titles = |app: &App| -> Vec<String> {
        let titles = played(app).into_iter().map(|(title, _)| title);
        titles.collect()
    };
    // the artists in the alphabet: Apple, then Gale, whom the shop lists and the
    // library has no track of, then Sky. Gale picked shows what the shop says it plays
    // the first row is the one for all the artists
    for key in ["tab", "tab", "down", "down", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    assert_eq!(app.library_says(), "1 track at The Shop");
    app.key_in(LIBRARY_WINDOW, "return");
    let gust = ("Gale - Gust".to_string(), "source:shop/g1".to_string());
    assert_eq!(played(&app), std::slice::from_ref(&gust));
    // and its albums are the shop's: the one, after the row for all of them
    app.player.borrow_mut().clear();
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app), [gust]);
    // Sky, of whom the library has a track: that one, then what the shop has besides
    for key in ["shift+tab", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    let says = app.library_says();
    assert!(says.ends_with("2 tracks, 1 of them at The Shop"), "{says}");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Sky - Rain", "Sky - Hail"]);
    // its albums: the library's, then the shop's other one, not the library's again
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Sky - Hail", "Sky - Sleet"]);
    app.key_in(LIBRARY_WINDOW, "up");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Sky - Rain"]);
    app.key_in(LIBRARY_WINDOW, "up");
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Sky - Rain", "Sky - Hail"]);
    // among the files alone there is no Gale and no Sky: the last artist is Apple
    for key in ["shift+tab", "shift+tab", "end", "up"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    for key in ["tab", "end"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Apple - Seed"]);
    // the shop alone has both
    for key in ["shift+tab", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    for key in ["tab", "end", "up"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Gale - Gust"]);
}

#[test]
fn a_place_down_the_side_is_picked_with_the_mouse() {
    let mut app = with_shop("library-mouse");
    app.command(command::LIBRARY);
    app.step();
    // the playlists down the side: the eleventh row, with the two headings before it
    let frame = {
        let windows = app.windows();
        windows
            .iter()
            .find(|v| v.id == LIBRARY_WINDOW)
            .unwrap()
            .frame
    };
    let zoom = app.zoom();
    let row = library_row(Pane::Side, Narrow::Two, 10);
    let point = (frame.x + row.0, frame.y + row.1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_down(point.0 / zoom, point.1 / zoom, 1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_up(point.0 / zoom, point.1 / zoom);
    answered(&mut app);
    // its first list has the shop's playlist: picked, its tracks play
    for key in ["tab", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(played(&app).len(), 2);
    assert_eq!(played(&app)[0].1, "source:shop/x1");
}

#[test]
fn an_album_of_a_source_shows_the_cover_the_source_gives() {
    let mut app = with_shop("library-source-cover");
    // the cover is asked for once its row shows, and is drawn when it came: the square
    // a row's picture is among the albums, and the small one at the start of the
    // album's track, each less its rounded corners
    let covered = covered(&mut app);
    let most = 36 * 36 + 16 * 16;
    assert!((1300..=most).contains(&covered), "{covered} pixels");
}

#[test]
fn a_cover_a_source_gave_is_there_in_the_next_run_unasked() {
    let pictured = Arc::new(AtomicUsize::new(0));
    let shop = || Shop {
        pictured: pictured.clone(),
        ..Shop::default()
    };
    let config = scratch("library-cover-kept");
    let mut app = at(&config, shop());
    covered(&mut app);
    assert_eq!(pictured.load(Ordering::Relaxed), 1);
    app.save();
    drop(app);
    // the next run has the picture in its folder. Its first scan started before the test
    // gave it the shop, so it lists the shop anew
    let mut next = run(&config, shop());
    scanned(&mut next);
    next.set_preference("library.scan", "");
    scanned(&mut next);
    assert!(covered(&mut next) >= 1100);
    assert_eq!(pictured.load(Ordering::Relaxed), 1);
}

#[test]
fn a_source_that_says_it_is_as_it_was_is_not_listed_again() {
    let listed = Arc::new(AtomicUsize::new(0));
    let shop = Shop {
        stamp: "monday",
        listed: listed.clone(),
        ..Shop::default()
    };
    let mut app = with("library-stamp", shop);
    assert_eq!(listed.load(Ordering::Relaxed), 1);
    // a scan on request asks for the stamp, and leaves it at that
    app.set_preference("library.scan", "");
    scanned(&mut app);
    assert_eq!(listed.load(Ordering::Relaxed), 1);
    let page = app
        .preference_pages()
        .into_iter()
        .find(|p| p.title == "Sources");
    let rows = page.unwrap().rows;
    let says = |label: &str| rows.iter().find(|r| r.label == label).map(Row::value);
    assert_eq!(says("In the library").as_deref(), Some("3 tracks"));
}

#[test]
fn an_album_only_the_source_has_shows_its_cover_and_a_listed_artist_is_found_by_name() {
    let shop = Shop {
        keeps: true,
        ..Shop::default()
    };
    let mut app = with("library-found-cover", shop);
    app.command(command::LIBRARY);
    app.step();
    // a search the library holds nothing of: the shop finds an album, whose cover it
    // gives by the album's id
    app.type_text(LIBRARY_WINDOW, "storm");
    answered(&mut app);
    let shown = |app: &App| {
        let windows = app.windows();
        let window = windows.iter().find(|v| v.id == LIBRARY_WINDOW).unwrap();
        window.pixels.iter().filter(|p| **p == MAGENTA).count()
    };
    let until = Instant::now() + Duration::from_secs(10);
    while shown(&app) < 1100 {
        assert!(Instant::now() < until, "no cover of the found album came");
        std::thread::sleep(Duration::from_millis(10));
        app.step();
    }
    // picked, it has the card over its tracks
    library_click(&mut app, library_row(Pane::Albums, Narrow::Two, 1), false);
    answered(&mut app);
    assert_eq!(
        app.library_head().map(|head| head.0).as_deref(),
        Some("Storms")
    );

    // an artist the shop lists and the library has no track of is found by its name,
    // and picked shows what the shop has of it though something is searched for
    app.key_in(LIBRARY_WINDOW, "escape");
    app.type_text(LIBRARY_WINDOW, "gal");
    answered(&mut app);
    // the keys are with the albums, where the press was: one list back, then the row
    // after the one for all the artists
    for key in ["shift+tab", "down", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    answered(&mut app);
    let says = app.library_says();
    assert!(says.ends_with("1 track at The Shop"), "{says}");
}

#[test]
fn a_tracks_source_leads_to_the_source_and_a_playlists_track_to_its_album() {
    let mut app = with_shop("library-source-leads");
    app.command(command::LIBRARY);
    answered(&mut app);
    // all the music says which source a track is of: the name leads to that source
    let (_, first) = library_row(Pane::Tracks, Narrow::Two, 0);
    let links = library_links(&mut app, first);
    assert_eq!(links.len(), 3, "artist, album and source: {links:?}");
    library_click(&mut app, links[2], false);
    answered(&mut app);
    let source = app.library_place();
    assert!(["Files", "The Shop"].contains(&source.as_str()), "{source}");
    // a playlist's tracks are the shop's to say: `row` of them, its album pressed
    let album_of = |app: &mut App, row: i32| {
        library_click(app, library_row(Pane::Side, Narrow::Two, 10), false);
        answered(app);
        assert_eq!(app.library_place(), "Playlists");
        library_click(app, library_row(Pane::Artists, Narrow::One, 0), false);
        answered(app);
        assert_eq!(app.library_says(), "2 tracks");
        let (_, at) = library_row(Pane::Tracks, Narrow::One, row);
        let links = library_links(app, at);
        assert_eq!(links.len(), 2, "{links:?}");
        library_click(app, links[1], false);
        answered(app);
    };
    // the album of the one the library holds too is picked among all the music
    album_of(&mut app, 1);
    let head = app.library_head().expect("the album's card");
    assert_eq!(
        (app.library_place().as_str(), head.0.as_str()),
        ("Music", "Clouds")
    );
    // the album of the other the library does not list: it is searched for, which asks
    // the shop as well. Escape empties the search, and the window stays
    album_of(&mut app, 0);
    assert_eq!(
        (app.library_place().as_str(), app.library_head()),
        ("Music", None)
    );
    app.key_in(LIBRARY_WINDOW, "escape");
    assert!(app.library_shown());
}
