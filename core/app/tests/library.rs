// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library in the app: folders picked in the Preferences are scanned on a thread
//! of the app's, and the window plays what is picked in it. The index and the window's
//! parts have tests of their own (`core/library`, `core/ui`).

mod common;

use std::path::{Path, PathBuf};

use alpaca_app::{command, App, Ask, Options, Request, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_ui::panel::Row;

use common::*;

/// A music file `path` under `root`, with its artist, album, track number and title as an
/// ID3 tag before a second of silence.
fn tagged(root: &Path, path: &str, tags: (&str, &str, u32, &str)) -> PathBuf {
    let frame = |id: &str, value: &str| {
        let mut bytes = id.as_bytes().to_vec();
        bytes.extend((value.len() as u32 + 1).to_be_bytes());
        bytes.extend([0, 0, 0]);
        bytes.extend(value.as_bytes());
        bytes
    };
    let (artist, album, number, title) = tags;
    let frames = [
        frame("TPE1", artist),
        frame("TALB", album),
        frame("TRCK", &number.to_string()),
        frame("TIT2", title),
    ]
    .concat();
    let size = frames.len() as u32;
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    bytes.extend([21, 14, 7, 0].map(|shift| ((size >> shift) & 0x7f) as u8));
    bytes.extend(frames);
    std::fs::create_dir_all(root).unwrap();
    let silence = std::fs::read(song(root, "silence.wav")).unwrap();
    bytes.extend(silence);
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, bytes).unwrap();
    file
}

/// Steps the app until the scan of its library is over.
fn scanned(app: &mut App) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.library_scanning() {
        assert!(std::time::Instant::now() < until, "the scan does not end");
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.step();
    }
    app.step();
}

#[test]
fn the_library_scans_its_folders_and_plays_what_is_picked_in_its_window() {
    let config = scratch("library");
    let music = config.join("Music");
    tagged(
        &music,
        "Zebra/Stripes/02.wav",
        ("Zebra", "Stripes", 2, "Hoof"),
    );
    tagged(
        &music,
        "Zebra/Stripes/01.wav",
        ("Zebra", "Stripes", 1, "Mane"),
    );
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();

    // the Preferences ask for a folder; the one picked is scanned
    app.set_preference("library.add", "");
    assert_eq!(app.take_requests(), [Request::Ask(Ask::LibraryFolders)]);
    app.picked(Ask::LibraryFolders, &[music.to_string_lossy().into_owned()]);
    assert_eq!(app.library_folders(), std::slice::from_ref(&music));
    scanned(&mut app);
    let page = app
        .preference_pages()
        .into_iter()
        .find(|p| p.title == "Library")
        .unwrap();
    let says = |label: &str| page.rows.iter().find(|r| r.label == label).map(Row::value);
    assert_eq!(says("Holds").as_deref(), Some("3 tracks"));
    assert_eq!(says("Folder"), Some(music.to_string_lossy().into_owned()));

    // the window: Alt+L as in Winamp, and it takes what is typed
    app.command(command::LIBRARY);
    app.step();
    assert!(app.library_shown());
    let view = app
        .windows()
        .into_iter()
        .find(|v| v.id == LIBRARY_WINDOW)
        .expect("a window");
    assert!(view.w >= 640 && view.pixels.len() == (view.w * view.h) as usize);
    assert!(app.takes_text(LIBRARY_WINDOW));
    // Return with no track chosen plays all that shows, in the library's order
    assert!(app.key_in(LIBRARY_WINDOW, "return"));
    let titles = |app: &App| -> Vec<String> {
        let player = app.player.borrow();
        player
            .entries()
            .iter()
            .map(|entry| entry.title.clone())
            .collect()
    };
    assert_eq!(
        titles(&app),
        ["Apple - Seed", "Zebra - Mane", "Zebra - Hoof"]
    );
    // a search narrows it; Shift+Return adds what is found to the playlist
    assert!(app.type_text(LIBRARY_WINDOW, "hoo"));
    app.step();
    // and the artists to those it finds: under the row for all of them only Zebra is left
    for key in ["tab", "tab", "down", "down", "tab", "tab"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(titles(&app).len(), 4);
    assert_eq!(titles(&app)[3], "Zebra - Hoof");
    // the first track found, chosen by the arrow: the list it is in plays, which is it
    app.key_in(LIBRARY_WINDOW, "down");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Zebra - Hoof"]);
    // Escape empties the search, then closes the window
    app.key_in(LIBRARY_WINDOW, "escape");
    assert!(app.library_shown());
    // Return on one track plays the whole list from that track on
    for key in ["home", "down", "return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    assert_eq!(
        titles(&app),
        ["Apple - Seed", "Zebra - Mane", "Zebra - Hoof"]
    );
    assert_eq!(app.player.borrow().index(), 1);
    // with Shift the arrows pick more than one track, and all of them join the playlist
    for key in ["home", "shift+down", "shift+return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    assert_eq!(titles(&app)[3..], ["Apple - Seed", "Zebra - Mane"]);
    // Return with several picked plays those, not the list
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Apple - Seed", "Zebra - Mane"]);
    // down the side: by folder. Tab goes to the side list, the arrow to Folders, Tab on to
    // the folders, and the second row there is the first folder
    for key in ["tab", "down", "tab", "down", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Apple - Seed"]);
    // two rows further down the side: all the tracks again, by when they were added
    for key in ["shift+tab", "down", "down", "return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    assert_eq!(titles(&app).len(), 3);
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert!(!app.library_shown());
    assert!(app.windows().iter().all(|v| v.id != LIBRARY_WINDOW));

    // a folder taken off the list takes its tracks along
    app.set_preference("library.remove.0", "");
    scanned(&mut app);
    assert!(app.library_folders().is_empty());
    let page = app
        .preference_pages()
        .into_iter()
        .find(|p| p.title == "Library")
        .unwrap();
    let holds = page
        .rows
        .iter()
        .find(|r| r.label == "Holds")
        .map(Row::value);
    assert_eq!(holds.as_deref(), Some("0 tracks"));
}

/// A music source with an album the listener's files have too, and one they have not.
struct Shop;

impl alpaca_sources::MusicSource for Shop {
    fn id(&self) -> &'static str {
        "shop"
    }

    fn name(&self) -> &'static str {
        "The Shop"
    }

    fn ask(
        &self,
        question: &alpaca_sources::Question,
        page: u32,
    ) -> Result<alpaca_sources::Answer, String> {
        let alpaca_sources::Question::Tracks(of) = question else {
            return Err("not asked in this test".into());
        };
        assert!(of.is_empty(), "all it has is asked for");
        let track =
            |id: &str, artist: &str, album: &str, number: i32, title: &str| alpaca_sources::Track {
                id: id.into(),
                title: title.into(),
                artist: artist.into(),
                album: album.into(),
                length_ms: 60_000,
                number,
                ..alpaca_sources::Track::default()
            };
        // a page each for the two albums
        let tracks = match page {
            0 => vec![
                track("c2", "Apple", "Core", 2, "Pip"),
                track("c1", "Apple", "Core", 1, "Seed (Shop)"),
            ],
            _ => vec![track("r1", "Sky", "Clouds", 1, "Rain")],
        };
        Ok(alpaca_sources::Answer {
            tracks,
            more: page == 0,
            ..alpaca_sources::Answer::default()
        })
    }

    fn audio(&self, _: &str, _: i32) -> Result<Box<dyn std::io::Read + Send>, String> {
        Err("no sound in this test".into())
    }
}

#[test]
fn what_a_music_source_has_is_in_the_library_beside_the_files() {
    let config = scratch("library-sources");
    let music = config.join("Music");
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.player
        .borrow_mut()
        .set_sources(vec![std::sync::Arc::new(Shop)]);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    let page = app
        .preference_pages()
        .into_iter()
        .find(|p| p.title == "Library")
        .unwrap();
    let says = |label: &str| page.rows.iter().find(|r| r.label == label).map(Row::value);
    assert_eq!(says("The Shop").as_deref(), Some("3 tracks"));
    // the album the files have shows once among all the music, from the files
    assert_eq!(says("Holds").as_deref(), Some("2 tracks"));

    app.command(command::LIBRARY);
    app.step();
    let played = |app: &App| -> Vec<(String, String)> {
        let player = app.player.borrow();
        let entries = player.entries().iter();
        let said = entries.map(|e| (e.title.clone(), e.path.to_string_lossy().into_owned()));
        said.collect()
    };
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
fn a_folder_is_added_from_the_window_where_the_files_are() {
    let config = scratch("library-add");
    let music = config.join("Music");
    tagged(&music, "Apple/Core/01.wav", ("Apple", "Core", 1, "Seed"));
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.command(command::LIBRARY);
    app.step();
    app.take_requests();
    // presses the place left of Play, where the button is when the window offers it
    let press = |app: &mut App| {
        let windows = app.windows();
        let frame = windows
            .iter()
            .find(|v| v.id == LIBRARY_WINDOW)
            .unwrap()
            .frame;
        let zoom = app.zoom();
        let point = (frame.x + frame.w - 290, frame.y + frame.h - 23);
        app.set_pointer_point(point.0, point.1);
        app.pointer_down(point.0 / zoom, point.1 / zoom, 1);
        app.set_pointer_point(point.0, point.1);
        app.pointer_up(point.0 / zoom, point.1 / zoom);
        app.take_requests()
    };
    // with no music at all the window offers a folder wherever it is looked at
    assert_eq!(press(&mut app), [Request::Ask(Ask::LibraryFolders)]);
    app.picked(Ask::LibraryFolders, &[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    // with music, not among all of it: files may be the lesser part of a library
    assert_eq!(press(&mut app), []);
    // but under Folders, the second place down the side
    for key in ["tab", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(press(&mut app), [Request::Ask(Ask::LibraryFolders)]);
}
