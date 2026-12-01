// SPDX-License-Identifier: GPL-3.0-or-later

//! A music source for the tests of the library's window, and an app that has it beside
//! a file: what the tests of the sources in the library share.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_app::{command, App, Options, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_sources::{Answer, Group, Kind, MusicSource, Question, Track};

use super::{resources, scanned, scratch, tagged};

/// A music source as a service is: the listener has an album the files have too and one
/// only the shop has; a playlist and a search reach a track beyond those, and a search
/// an album and an artist beyond them as well.
#[derive(Default)]
pub(crate) struct Shop {
    /// The stamp it gives; none when empty.
    pub(crate) stamp: &'static str,
    /// How often it was asked to list all the listener has there.
    pub(crate) listed: Arc<AtomicUsize>,
    /// How often it was asked for a picture it has.
    pub(crate) pictured: Arc<AtomicUsize>,
    /// How often it was asked what is on its playlist, and for its playlists.
    pub(crate) mixed: Arc<AtomicUsize>,
    pub(crate) lists: Arc<AtomicUsize>,
    /// Whether the listener keeps artists there: one the library has a track of, and
    /// one it has nothing of.
    pub(crate) keeps: bool,
}

/// A picture file of one color, magenta: four pixels a side.
pub(crate) const MAGENTA_PNG: [u8; 74] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0,
    0, 0, 38, 147, 9, 41, 0, 0, 0, 17, 73, 68, 65, 84, 120, 218, 99, 248, 207, 240, 31, 142, 24,
    136, 227, 0, 0, 61, 33, 31, 225, 165, 206, 57, 252, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];
pub(crate) const MAGENTA: u32 = 0xffff_00ff;

pub(crate) fn track(id: &str, artist: &str, album: &str, number: i32, title: &str) -> Track {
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
            (Question::Tracks(of), 0) if of == "mix" => {
                self.mixed.fetch_add(1, Ordering::Relaxed);
                vec![hail(), rain()]
            }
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
                self.lists.fetch_add(1, Ordering::Relaxed);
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
pub(crate) fn with_shop(name: &str) -> App {
    with(name, Shop::default())
}

/// As [`with_shop`], with `shop` as the shop.
pub(crate) fn with(name: &str, shop: Shop) -> App {
    at(&scratch(name), shop)
}

/// As [`with`], with the settings in the folder `config`.
pub(crate) fn at(config: &Path, shop: Shop) -> App {
    let music = config.join("Music");
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = run(config, shop);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app
}

/// A run of the app with its settings in `config` and `shop` as its music source.
pub(crate) fn run(config: &Path, shop: Shop) -> App {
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
pub(crate) fn covered(app: &mut App) -> usize {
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
pub(crate) fn answered(app: &mut App) {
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
pub(crate) fn played(app: &App) -> Vec<(String, String)> {
    let player = app.player.borrow();
    let entries = player.entries().iter();
    let said = entries.map(|e| (e.title.clone(), e.path.to_string_lossy().into_owned()));
    said.collect()
}
