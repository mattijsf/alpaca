// SPDX-License-Identifier: GPL-3.0-or-later

//! The numbers the speed budgets are kept by: `cargo run --release --example budget`, read
//! by `tools/budget.sh`. A line for each, a name and a number. No window is opened and no
//! sound is made: the app is started as a shell starts it and stepped by hand.
//!
//! - `start_ms`: from nothing to the built-in skin's first drawn frame.
//! - `idle_step_us`: a step with nothing to do.
//! - `panels_first_draw_ms`: the Preferences and the Effects drawn for a sharp screen.
//! - `panels_idle_step_us`: a step with both open and nothing changed.
//! - `effect_<file>_percent`: the share of a core each effect that comes with the app takes
//!   while a song plays at 44.1 kHz in stereo.
//! - `library_scan_ms`: a Media Library of 300,000 tracks filled from nothing, without the
//!   reading of the files' tags, and put in order.
//! - `library_page_us`: a page of all its tracks, the first and one near the end, the slower
//!   of the two.
//! - `library_search_ms`: what a key typed into the search costs: how many tracks are found
//!   and the first page of them, for the slowest of a few words typed letter by letter.
//! - `library_narrow_ms`: the lists of artists and albums narrowed to what a search finds,
//!   for the slowest of the same words.
//! - `library_groups_us`: a page of the artists, of an artist's albums and of an album's
//!   tracks, together.
//! - `library_sorted_ms`: all its tracks put in another order than the library's, or the
//!   ones never played found: how many there are and the first page, for the slowest of
//!   the orders a window offers.
//! - `library_sorted_page_us`: a page of such a list once it is made, the first and one
//!   near the end.
//! - `library_arranged_ms`: a page of the albums and of the artists in another order than
//!   their own, and an album found again by its name with the row it has then: what a
//!   press on a title of those lists costs, and a step of scrolling them after it.
//! - `resample_percent`: the share of a core a song at 44.1 kHz takes to convert for a device
//!   at 48 kHz, as on Windows and Linux.

#![expect(clippy::print_stdout, reason = "it prints what it measured")]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use alpaca_app::{command, App, Options};
use alpaca_audio::resample::Resampler;
use alpaca_dsp::graph::Engine;
use alpaca_dsp::lua::Plugin;
use alpaca_library::scan::{no_artists, no_page, scan, Entry, Job, Page};
use alpaca_library::{By, Catalog, Index, Kind, Read, Scope, Sort, View, FILES};
use alpaca_player::Player;

const STEPS: u32 = 500;

fn main() {
    let resources = std::env::args().nth(1).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources"),
        PathBuf::from,
    );
    let config = alpaca_scratch::folder("settings");

    let began = Instant::now();
    let mut app = App::with(
        Options::default(),
        &resources,
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.set_panel_scale(2.0, 2.0);
    app.start();
    for _ in 0..100 {
        app.step();
        if app.windows().iter().any(|window| window.generation > 0) {
            break;
        }
    }
    println!("start_ms {:.2}", began.elapsed().as_secs_f64() * 1000.0);

    let step = |app: &mut App| {
        let began = Instant::now();
        for _ in 0..STEPS {
            app.step();
        }
        began.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(STEPS)
    };
    println!("idle_step_us {:.2}", step(&mut app));

    app.command(command::PREFERENCES);
    app.command(command::EFFECTS);
    let began = Instant::now();
    app.step();
    println!(
        "panels_first_draw_ms {:.2}",
        began.elapsed().as_secs_f64() * 1000.0
    );
    println!("panels_idle_step_us {:.2}", step(&mut app));
    drop(app);
    let _ = std::fs::remove_dir_all(&config);

    effects(&resources.join("plugins"));
    resample();
    library();
}

/// The words the made-up library's names are put together from.
const WORDS: [&str; 48] = [
    "blue", "night", "river", "stone", "fire", "glass", "summer", "winter", "heart", "road",
    "light", "shadow", "golden", "silver", "electric", "velvet", "paper", "moon", "sun", "rain",
    "wild", "quiet", "broken", "little", "big", "last", "first", "love", "dream", "city", "ocean",
    "mountain", "garden", "train", "radio", "mirror", "ghost", "angel", "devil", "dance", "song",
    "story", "memory", "morning", "evening", "dust", "honey", "thunder",
];

/// A name of `count` words that is always the same for the same `seed`.
fn name(seed: u64, count: u64) -> String {
    let mut seed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut words = Vec::new();
    for _ in 0..count {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        words.push(WORDS[(seed >> 33) as usize % WORDS.len()]);
    }
    words.join(" ")
}

/// The number at the end of a made-up folder's or file's name.
fn numbered(path: &Path) -> u64 {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned());
    let digits = name
        .as_deref()
        .and_then(|n| n.rsplit(' ').next().map(str::to_string));
    digits.and_then(|d| d.parse().ok()).unwrap_or(0)
}

/// A library of 2,000 artists with 10 albums of 15 tracks each, which exists nowhere: the
/// scan is told what each folder holds and what each file's tags say.
fn library() {
    let entry = |name: String, folder: bool| Entry {
        name,
        folder,
        stamp: (1, 1),
    };
    let list = |folder: &Path| {
        let deep = folder.components().count();
        Some(match deep {
            // "/music", an artist's folder, an album's
            2 => (0..2000)
                .map(|a| entry(format!("artist {a}"), true))
                .collect(),
            3 => (0..10).map(|b| entry(format!("album {b}"), true)).collect(),
            _ => (1..=15)
                .map(|t| entry(format!("track {t}.flac"), false))
                .collect(),
        })
    };
    let read = |file: &Path| {
        let album = file.parent()?;
        let (artist, record, number) = (numbered(album.parent()?), numbered(album), numbered(file));
        let disc = artist * 10 + record;
        Some(Read {
            title: name(disc * 100 + number, 3),
            artist: format!("{} {artist}", name(artist + 1_000_000, 2)),
            album: name(disc + 2_000_000, 3),
            genre: ["Rock", "Jazz", "Pop", "Folk", "Classical"][(disc % 5) as usize].to_string(),
            year: 1960 + (disc % 60) as i32,
            track: number as i32,
            length_ms: 200_000,
            ..Read::default()
        })
    };
    // in a file, as the app has it: what it keeps in memory is then the app's to count
    let folder = alpaca_scratch::folder("library");
    let index = Index::open(&folder.join("Library.db")).expect("an index");
    let job = Job {
        folders: &[PathBuf::from("/music")],
        list: &list,
        read: &read,
        stop: &AtomicBool::new(false),
        catalogs: &[],
        page: &no_page,
        artists: &no_artists,
    };
    let began = Instant::now();
    let done = scan(&index, &job, &mut |_| {}).expect("the scan");
    assert_eq!(done.read, 300_000);
    println!(
        "library_scan_ms {:.0}",
        began.elapsed().as_secs_f64() * 1000.0
    );
    let all = View::of(Scope::All);
    println!("library_page_us {:.1}", page(&index, &all, 299_000) * 1e6);
    println!("library_search_ms {:.2}", keys(&index, &all) * 1000.0);
    println!("library_narrow_ms {:.2}", narrowing(&index, None) * 1000.0);
    let groups = quickest(&|| {
        let artists = index.artists(None, "", 1000, 60).expect("the artists");
        let albums = index
            .albums(None, Some(artists[0].id), "", 0, 60)
            .expect("the albums");
        let view = View::of(Scope::Album(albums[0].id));
        assert_eq!(index.tracks(&view, 0, 60).expect("the tracks").len(), 15);
    });
    println!("library_groups_us {:.1}", groups * 1e6);
    let (made, paged) = sorted(&index);
    println!("library_sorted_ms {:.1}", made * 1000.0);
    println!("library_sorted_page_us {:.1}", paged * 1e6);
    println!("library_arranged_ms {:.2}", arranged(&index) * 1000.0);

    // a music source beside the files, with 100,000 tracks: half of them on albums the
    // files have too, which then show once
    let shop = Catalog {
        key: "shop".into(),
        name: "Shop".into(),
        place: "source:shop/".into(),
        stamp: String::new(),
    };
    let job = Job {
        catalogs: std::slice::from_ref(&shop),
        page: &|_, page| Some(listed(page)),
        artists: &no_artists,
        ..job
    };
    let began = Instant::now();
    let done = scan(&index, &job, &mut |_| {}).expect("the scan");
    assert_eq!((done.files, done.read), (400_000, 100_000));
    println!(
        "library_catalog_ms {:.0}",
        began.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(index.count(&all).expect("a count"), 350_050);
    let row = index.catalogs().expect("the catalogs")[0].id;
    // the slowest of all the music as one, the files alone and the source alone
    let views = [None, Some(FILES), Some(row)];
    let slowest = |cost: &dyn Fn(Option<i64>) -> f64| {
        let costs = views.iter().map(|source| cost(*source));
        costs.fold(0f64, f64::max)
    };
    let pages = slowest(&|source| {
        let view = all.clone().within(source);
        let last = index.count(&view).expect("a count") - 1000;
        page(&index, &view, last)
    });
    println!("library_source_page_us {:.1}", pages * 1e6);
    let typed = slowest(&|source| keys(&index, &all.clone().within(source)));
    println!("library_source_search_ms {:.2}", typed * 1000.0);
    let narrowed = slowest(&|source| narrowing(&index, source));
    println!("library_source_narrow_ms {:.2}", narrowed * 1000.0);
    let groups = quickest(&|| {
        let artists = index.artists(Some(row), "", 300, 60).expect("the artists");
        let albums = index
            .albums(Some(row), Some(artists[0].id), "", 0, 60)
            .expect("the albums");
        let view = View::of(Scope::Album(albums[0].id)).within(Some(row));
        assert_eq!(index.tracks(&view, 0, 60).expect("the tracks").len(), 15);
    });
    println!("library_source_groups_us {:.1}", groups * 1e6);
    drop(index);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A page of the made-up source's tracks, 1,000 a page: 667 artists with 10 albums of 15
/// tracks each, the first 333 of them the artists and the albums the files have.
fn listed(page: u32) -> Page {
    let tracks = (u64::from(page) * 1000..100_000).take(1000).map(|n| {
        let (artist, record, number) = (n / 150, n / 15 % 10, n % 15 + 1);
        let disc = artist * 10 + record;
        // the albums the files have not are of other names
        let other = if artist < 333 { 0 } else { 5_000_000 };
        let read = Read {
            title: name(disc * 100 + number + other, 3),
            artist: format!("{} {artist}", name(artist + 1_000_000 + other, 2)),
            album: name(disc + 2_000_000 + other, 3),
            genre: "Pop".to_string(),
            year: 1960 + (disc % 60) as i32,
            track: number as i32,
            length_ms: 200_000,
            ..Read::default()
        };
        (format!("t{n}"), read)
    });
    let tracks: Vec<_> = tracks.collect();
    let more = tracks.len() == 1000;
    (tracks, more)
}

/// A question asked a few times: how long the quickest took, in seconds.
fn quickest(ask: &dyn Fn()) -> f64 {
    let times = (0..5).map(|_| {
        let began = Instant::now();
        ask();
        began.elapsed().as_secs_f64()
    });
    times.fold(f64::MAX, f64::min)
}

/// A page of `view`: the slower of its first and the one from row `last`.
fn page(index: &Index, view: &View, last: usize) -> f64 {
    let page = |from: usize| {
        quickest(&|| {
            assert_eq!(index.tracks(view, from, 60).expect("a page").len(), 60);
        })
    };
    page(0).max(page(last))
}

/// The views of all the tracks that are not in the library's order: what the slowest of
/// them costs to make, with its count and first page, and a page of one that is made.
fn sorted(index: &Index) -> (f64, f64) {
    let all = View::of(Scope::All);
    let views = [
        all.clone().sorted(Sort::Title, false),
        all.clone().sorted(Sort::Year, true),
        all.clone().sorted(Sort::Length, false),
        all.clone().sorted(Sort::Added, true),
        all.clone().sorted(Sort::Title, false).searched("s"),
        View::of(Scope::Unplayed),
    ];
    let (mut made, mut paged) = (0f64, 0f64);
    for view in &views {
        // another view in between, so that each time the list is made anew
        let other = View::of(Scope::Played);
        let began = Instant::now();
        let found = index.count(view).expect("a count");
        let shown = index.tracks(view, 0, 60).expect("a page").len();
        assert_eq!(shown, found.min(60));
        let took = began.elapsed().as_secs_f64();
        if std::env::var("ALPACA_BUDGET_EACH").is_ok() {
            eprintln!("sorted {:>8.2} ms  {view:?}", took * 1000.0);
        }
        made = made.max(took);
        paged = paged.max(page(index, view, found - 1000));
        index.count(&other).expect("a count");
    }
    (made, paged)
}

/// A page of the 20,000 albums and of the 2,000 artists in another order than their
/// own, and an album found again by its name with its row: the slowest of them.
fn arranged(index: &Index) -> f64 {
    let mut slowest = 0f64;
    for (kind, by) in [
        (Kind::Albums, By::Name),
        (Kind::Albums, By::Year),
        (Kind::Albums, By::Tracks),
        (Kind::Artists, By::Tracks),
    ] {
        index.arrange(kind, by, false);
        let page = quickest(&|| {
            let albums = index
                .albums(None, None, "", 15_000, 60)
                .expect("the albums");
            let artists = index.artists(None, "", 1_000, 60).expect("the artists");
            assert_eq!((albums.len(), artists.len()), (60, 60));
        });
        let album = &index.albums(None, None, "", 15_000, 1).expect("an album")[0];
        let found = quickest(&|| {
            let named = index.album_named(None, None, (&album.name, &album.by));
            assert!(named.expect("the album").is_some());
        });
        if std::env::var("ALPACA_BUDGET_EACH").is_ok() {
            eprintln!(
                "arranged {kind:?} {by:?}: page {:.3} ms, found {:.3} ms",
                page * 1000.0,
                found * 1000.0
            );
        }
        slowest = slowest.max(page).max(found);
        index.arrange(kind, By::Own, false);
    }
    slowest
}

/// What is typed into the search, a key at a time.
const TYPED: [&str; 4] = ["blue river stone", "thunder", "the night", "s"];

/// A key typed into the search of `view`, the count and the first page: the slowest key.
fn keys(index: &Index, view: &View) -> f64 {
    let mut slowest = 0f64;
    for typed in TYPED {
        for end in 1..=typed.len() {
            let view = view.clone().searched(&typed[..end]);
            let key = quickest(&|| {
                let found = index.count(&view).expect("a count");
                let shown = index.tracks(&view, 0, 60).expect("a page").len();
                assert_eq!(shown, found.min(60));
            });
            if std::env::var("ALPACA_BUDGET_EACH").is_ok() {
                eprintln!("{:>8.2} ms  {}", key * 1000.0, &typed[..end]);
            }
            slowest = slowest.max(key);
        }
    }
    slowest
}

/// The lists of artists and albums of `source` narrowed to what a search finds, where
/// it finds few enough: the slowest key of the same words.
fn narrowing(index: &Index, source: Option<i64>) -> f64 {
    let mut slowest = 0f64;
    for typed in TYPED {
        for end in 1..=typed.len() {
            let key = quickest(&|| {
                let narrowed = index
                    .narrow(source, &typed[..end], 2_000)
                    .expect("the lists");
                let artists = index.artists(source, "", 0, 60).expect("the artists");
                assert!(narrowed || artists.len() == 60);
            });
            if std::env::var("ALPACA_BUDGET_EACH").is_ok() {
                eprintln!("narrow {:>8.2} ms  {}", key * 1000.0, &typed[..end]);
            }
            slowest = slowest.max(key);
        }
    }
    index.narrow(source, "", 0).expect("the lists whole again");
    slowest
}

/// Ten seconds of a song at 44.1 kHz converted for a device at 48 kHz, in the device's
/// blocks.
fn resample() {
    let mut resampler = Resampler::new(44_100, 48_000);
    let mut fill = |samples: &mut [f32]| {
        for (n, sample) in samples.iter_mut().enumerate() {
            *sample = (n % 97) as f32 / 97.0 - 0.5;
        }
    };
    let mut block = vec![0f32; 2 * 480];
    let began = Instant::now();
    for _ in 0..1000 {
        resampler.run(&mut block, &mut fill);
    }
    let took = began.elapsed().as_secs_f64();
    println!("resample_percent {:.3}", took / 10.0 * 100.0);
}

/// Ten seconds of noise through each plug-in of `folder`.
fn effects(folder: &Path) {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("the plug-ins that come with the app")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "lua"))
        .collect();
    files.sort();
    let frames = 441_000;
    let mut seed = 0x1234_5678u32;
    let input: Vec<f32> = (0..frames * 2)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 0.5 - 0.25
        })
        .collect();
    for file in files {
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().replace('-', "_"))
            .unwrap_or_default();
        let source = std::fs::read_to_string(&file).expect("the file");
        let plugin = Plugin::load(&source).expect("a plug-in that comes with the app loads");
        let mut engine = Engine::new(plugin.build(44_100, 2).expect("it built when it loaded"));
        let mut samples = input.clone();
        let began = Instant::now();
        engine.run(&mut samples);
        let took = began.elapsed().as_secs_f64();
        println!("effect_{name}_percent {:.3}", took / 10.0 * 100.0);
    }
}
