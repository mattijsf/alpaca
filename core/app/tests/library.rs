// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Library in the app: folders picked in the Preferences are scanned on a thread
//! of the app's, and the window plays what is picked in it. The index and the window's
//! parts have tests of their own (`core/library`, `core/ui`).

mod common;

use alpaca_app::{command, App, Area, Ask, Menu, Options, Request, LIBRARY_WINDOW};
use alpaca_player::Player;
use alpaca_prefs::{ItemKind, PageContent, Route};
use alpaca_ui::browser::{Narrow, Pane};

use common::*;

fn local_item_stat(app: &App, id_or_title: &str) -> Option<String> {
    let PageContent::Items { sections, .. } = app.settings_model_for(&Route::LocalMusic).page
    else {
        return None;
    };
    sections
        .iter()
        .flat_map(|s| &s.items)
        .find(|i| i.id == id_or_title || i.title == id_or_title)
        .and_then(|i| match &i.kind {
            ItemKind::Stat { value }
            | ItemKind::FolderRow {
                path_hint: value, ..
            } => Some(value.clone()),
            _ => None,
        })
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
    assert!(local_item_stat(&app, "library.folder.0")
        .as_deref()
        .is_some_and(|h| !h.is_empty()));
    assert_eq!(
        local_item_stat(&app, "Library").as_deref(),
        Some("3 tracks")
    );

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
    // the artist picked while it was searched stays picked. Back to the row for all the
    // artists, two lists before the tracks; then Return on one track plays the whole
    // list from that track on
    let keys = ["shift+tab", "shift+tab", "home", "tab", "tab"];
    for key in keys.into_iter().chain(["home", "down", "return"]) {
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
    // down the side: by folder. Tab goes to the side list, the arrow past artists and albums to
    // Folders, Tab on to the folders, and the second row there is the first folder
    for key in ["tab", "down", "down", "down", "tab", "down", "down"] {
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
    assert_eq!(
        local_item_stat(&app, "Library").as_deref(),
        Some("0 tracks")
    );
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
    // but under Folders, the fourth place down the side
    for key in ["tab", "down", "down", "down"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(press(&mut app), [Request::Ask(Ask::LibraryFolders)]);
}

#[test]
fn a_row_pressed_twice_plays_what_it_names_and_the_track_that_plays_stands_out() {
    let config = scratch("library-twice");
    let music = config.join("Music");
    for (file, tags) in [
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, file, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = start("", &config);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    assert!(app.library_playing().is_empty());

    // the artists: the row for all of them, Apple, Zebra. Once is a pick and plays nothing
    let zebra = library_row(Pane::Artists, Narrow::Two, 2);
    library_click(&mut app, zebra, false);
    assert!(titles(&app).is_empty());
    assert_eq!(app.library_says(), "2 tracks");
    // twice plays the artist's tracks from the first on
    library_click(&mut app, zebra, true);
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    assert_eq!(app.player.borrow().index(), 0);
    // held where it is: with no sound to wait for, a second of silence is over at once
    app.player.borrow_mut().pause();
    // the track that plays stands out where it shows: the first of Zebra's two
    app.step();
    assert_eq!(app.library_playing(), [0]);
    // among all the artists it is the second row, after Apple's
    library_click(&mut app, library_row(Pane::Artists, Narrow::Two, 0), false);
    app.step();
    assert_eq!(app.library_playing(), [1]);
    // the next of the playlist plays: the mark goes along
    app.player.borrow_mut().play_index(1);
    app.player.borrow_mut().pause();
    app.step();
    assert_eq!(app.library_playing(), [2]);

    // an album pressed twice: the row for all the albums, Core, Stripes
    library_click(&mut app, library_row(Pane::Albums, Narrow::Two, 1), true);
    assert_eq!(titles(&app), ["Apple - Seed"]);
    app.player.borrow_mut().pause();
    app.step();
    assert_eq!(app.library_playing(), [0]);
    // a place down the side pressed twice plays all it has: the fifth row is the folders
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 4), true);
    assert_eq!(titles(&app).len(), 3);
    app.player.borrow_mut().pause();
    // a search that leaves the track that plays out of sight marks nothing
    app.type_text(LIBRARY_WINDOW, "hoof");
    app.step();
    assert_eq!(app.library_says(), "1 track");
    assert!(app.library_playing().is_empty());
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert_eq!(app.library_playing(), [0]);
    // and nothing plays once the player is stopped
    app.player.borrow_mut().stop();
    app.step();
    assert!(app.library_playing().is_empty());
}

#[test]
fn what_is_picked_stays_when_the_library_is_put_in_order_again() {
    let config = scratch("library-kept-picks");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Zebra/Dust/01.wav", ("Zebra", "Dust", 1, "Plain")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    // Zebra among the artists, after the row for all and Apple; then its album Stripes,
    // after the row for all and Dust
    for key in [
        "tab", "tab", "down", "down", "down", "tab", "down", "down", "down",
    ] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(app.library_says(), "2 tracks");
    // the album picked is said in the card over its tracks
    let (title, detail) = app.library_head().expect("a card over the tracks");
    assert_eq!(title, "Stripes");
    assert!(detail.starts_with("Zebra  ·  2 tracks"), "{detail}");
    // an artist earlier in the alphabet joins the library: every row after it is another
    tagged(
        &music,
        "Aardvark/Ants/01.wav",
        ("Aardvark", "Ants", 1, "Hill"),
    );
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    app.scan_library();
    scanned(&mut app);
    app.step();
    assert_eq!(app.library_says(), "2 tracks");
    app.key_in(LIBRARY_WINDOW, "tab");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    assert_eq!(
        app.library_head().map(|head| head.0).as_deref(),
        Some("Stripes")
    );
    // with no album picked there is no card: the row for all the albums
    for key in ["shift+tab", "home"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(app.library_head(), None);
    assert_eq!(app.library_says(), "3 tracks");
    for key in ["end", "tab"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();

    // a row picked with the key that picks one more, twice in a row, is not a double
    // click: nothing plays
    app.player.borrow_mut().clear();
    app.set_modifiers(true, false);
    let first = library_row(Pane::Tracks, Narrow::Two, 0);
    library_click(&mut app, first, true);
    app.set_modifiers(false, false);
    assert!(titles(&app).is_empty());

    // a key meant for the window when it is closed costs the library nothing
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert!(!app.library_shown());
    app.key_in(LIBRARY_WINDOW, "down");
    app.command(command::LIBRARY);
    app.step();
    assert_eq!(app.library_says(), "5 tracks");
}

#[test]
fn a_list_over_the_tracks_sorts_by_a_title_and_the_place_is_kept() {
    let config = scratch("library-arranged");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    assert_eq!(app.library_place(), "Music");
    // a press on the artists' title for their tracks: the one with the most first,
    // which is Zebra. Its row, pressed twice, plays its two tracks
    let tracks_title = {
        use alpaca_ui::browser::Browser;
        let browser = Browser::new("", Vec::new(), alpaca_ui::panel::Palette::default());
        let at = browser.rect(Pane::Artists);
        (at.right() - 12 - 20, at.top + 8)
    };
    library_click(&mut app, tracks_title, false);
    library_click(&mut app, library_row(Pane::Artists, Narrow::Two, 1), true);
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    // the artist stays picked when the order is turned round, at its new row: the last
    library_click(&mut app, tracks_title, false);
    app.step();
    assert_eq!(app.library_says(), "2 tracks");
    for key in ["end", "return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    // a search that finds the artist leaves it picked, and so does emptying the search
    app.type_text(LIBRARY_WINDOW, "hoo");
    app.step();
    assert_eq!(app.library_says(), "1 track");
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert_eq!(app.library_says(), "2 tracks");
    // the key that selects everything picks every track that shows
    app.key_in(LIBRARY_WINDOW, "ctrl+a");
    app.key_in(LIBRARY_WINDOW, "shift+return");
    assert_eq!(titles(&app).len(), 4);

    // the place picked is the one the window opens at the next time
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 5), false);
    assert_eq!(app.library_place(), "Genres");
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert!(!app.library_shown());
    app.command(command::LIBRARY);
    app.step();
    assert_eq!(app.library_place(), "Genres");
}

#[test]
fn the_albums_show_as_tiles_and_the_one_picked_shows_its_tracks() {
    let config = scratch("library-tiles");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    // the place after artists: every album, a tile each after the one for all
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 3), false);
    app.step();
    assert_eq!(
        (app.library_place().as_str(), app.library_says().as_str()),
        ("Albums", "3 tracks")
    );
    // Tab hands the keys to the tiles; the arrows go from the tile for all to the first
    // album, Apple's, and on to Zebra's
    for key in ["tab", "down", "right"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(app.library_says(), "1 track");
    // a tile says what the card over the tracks would: there is none
    assert_eq!(app.library_head(), None);
    app.key_in(LIBRARY_WINDOW, "right");
    app.key_in(LIBRARY_WINDOW, "return");
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    // a search narrows the tiles to the albums it finds, and the one picked stays
    app.type_text(LIBRARY_WINDOW, "hoo");
    app.step();
    assert_eq!(app.library_says(), "1 track");
    app.key_in(LIBRARY_WINDOW, "escape");
    app.step();
    assert_eq!(app.library_says(), "2 tracks");
}

#[test]
fn a_right_click_on_a_row_shows_a_menu_that_plays_or_enqueues_it() {
    let config = scratch("library-menu");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    app.take_requests();
    let menu = Request::Popup {
        menu: Menu::LibraryRow,
        at: None,
    };
    // on a track: it is picked, and the menu is about it
    library_right_click(&mut app, library_row(Pane::Tracks, Narrow::Two, 1));
    assert_eq!(app.take_requests(), std::slice::from_ref(&menu));
    app.command(command::LIBRARY_ENQUEUE);
    assert_eq!(titles(&app), ["Zebra - Mane"]);
    // a file's folder can be shown
    assert!(app.menu(Menu::LibraryRow).contains("Show in Folder"));
    app.command(command::LIBRARY_REVEAL);
    let shown = music.join("Zebra/Stripes/01.wav");
    assert_eq!(app.take_requests(), [Request::Reveal(shown)]);
    // on one of several tracks picked: they stay picked, and all of them play
    app.key_in(LIBRARY_WINDOW, "ctrl+a");
    library_right_click(&mut app, library_row(Pane::Tracks, Narrow::Two, 2));
    assert_eq!(app.take_requests(), std::slice::from_ref(&menu));
    app.command(command::LIBRARY_PLAY);
    assert_eq!(titles(&app).len(), 3);
    // on an artist, the second after the row for all of them: every track of it plays
    library_right_click(&mut app, library_row(Pane::Artists, Narrow::Two, 2));
    assert_eq!(app.take_requests(), [menu]);
    app.command(command::LIBRARY_PLAY);
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    // and joins the playlist, whatever tracks were picked before; a row that is no
    // track has no folder to show
    app.command(command::LIBRARY_ENQUEUE);
    assert_eq!(titles(&app).len(), 4);
    app.command(command::LIBRARY_REVEAL);
    assert_eq!(app.take_requests(), []);
    // beside the rows there is no menu, and the click goes to nothing under the window
    let (w, _) = (940, 620);
    library_right_click(&mut app, (w - 100, 20));
    assert_eq!(app.take_requests(), []);
}

#[test]
fn a_tracks_artist_and_album_lead_to_them_when_pressed() {
    let config = scratch("library-leads");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Zebra/Herd/01.wav", ("Zebra", "Herd", 1, "Dust")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    // a look at the folders that still goes on is over first
    scanned(&mut app);
    app.step();
    assert_eq!(app.library_says(), "4 tracks");
    // all the music: Apple's track, then Zebra's. A track says its artist and its album
    // as names that lead there; its title is the track itself
    let (_, second) = library_row(Pane::Tracks, Narrow::Two, 1);
    let links = library_links(&mut app, second);
    assert_eq!(links.len(), 2, "{links:?}");
    // a right click on a name shows the row's menu, and leads nowhere
    app.take_requests();
    library_right_click(&mut app, links[0]);
    let menu = Request::Popup {
        menu: Menu::LibraryRow,
        at: None,
    };
    assert_eq!(app.take_requests(), [menu]);
    app.step();
    assert_eq!(app.library_says(), "4 tracks");
    // the artist: picked among the artists, with all of it
    library_click(&mut app, links[0], false);
    app.step();
    assert_eq!(app.library_says(), "3 tracks");
    assert_eq!(
        (app.library_place().as_str(), app.library_head()),
        ("Music", None)
    );
    assert!(titles(&app).is_empty(), "nothing plays for it");
    // the album of one of its tracks, the last: the album picked under its artist
    let (_, third) = library_row(Pane::Tracks, Narrow::Two, 2);
    let links = library_links(&mut app, third);
    library_click(&mut app, links[1], false);
    app.step();
    let head = app.library_head().expect("the album's card");
    assert_eq!(
        (head.0.as_str(), app.library_says().as_str()),
        ("Stripes", "2 tracks")
    );
    // an album's tracks say no album; the artist still leads to all of the artist
    let (_, first) = library_row(Pane::Tracks, Narrow::Two, 0);
    let first = first + 82;
    let links = library_links(&mut app, first);
    assert_eq!(links.len(), 1, "{links:?}");
    // pressed twice it leads there, and plays nothing
    library_click(&mut app, links[0], true);
    app.step();
    assert_eq!(
        (app.library_says().as_str(), app.library_head()),
        ("3 tracks", None)
    );
    assert!(titles(&app).is_empty());
    // with the key held that picks one more row, a press on a name picks the row
    app.set_modifiers(true, false);
    let links = library_links(&mut app, second);
    library_click(&mut app, links[1], false);
    app.set_modifiers(false, false);
    app.step();
    assert_eq!(app.library_head(), None);

    // from a place with no artists to pick, and with something searched: the window goes
    // to all the music, the search is emptied, and the album shows whole
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 7), false);
    app.type_text(LIBRARY_WINDOW, "seed");
    app.step();
    assert_eq!(
        (app.library_place().as_str(), app.library_says().as_str()),
        ("Recently Added", "1 track")
    );
    let (_, only) = library_row(Pane::Tracks, Narrow::None, 0);
    let links = library_links(&mut app, only);
    assert_eq!(links.len(), 2, "{links:?}");
    // pressed twice, as by a double click: the second press finds the list of artists
    // under the mouse, drawn by then, and does nothing to it
    library_click(&mut app, links[1], false);
    app.step();
    library_click(&mut app, links[1], false);
    app.step();
    let head = app.library_head().expect("the album's card");
    assert_eq!(
        (app.library_place().as_str(), head.0.as_str()),
        ("Music", "Core")
    );
    assert_eq!(app.library_says(), "1 track");
    // nothing is searched for: Escape closes the window
    app.key_in(LIBRARY_WINDOW, "escape");
    assert!(!app.library_shown());
}

#[test]
fn with_shuffle_on_what_is_pressed_twice_starts_with_any_of_its_tracks() {
    let config = scratch("library-shuffle");
    let music = config.join("Music");
    for number in 1..=6 {
        let (file, title) = (
            format!("Zebra/Herd/0{number}.wav"),
            format!("Song {number}"),
        );
        tagged(&music, &file, ("Zebra", "Herd", number, &title));
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();
    // the artist, after the row for all of them, pressed twice: all six play, from
    // the first on
    let artist = library_row(Pane::Artists, Narrow::Two, 1);
    // read before the app steps: with no sound to wait for, a second of silence is over
    // at once, and the song after it would be the one that plays
    let started = |app: &mut App| {
        library_click(app, artist, true);
        let (songs, index) = (titles(app).len(), app.player.borrow().index());
        app.step();
        assert_eq!(songs, 6);
        index
    };
    assert_eq!(started(&mut app), 0);
    // with shuffle on, from any of them: not the same one every time
    app.player.borrow_mut().set_shuffle(true);
    let starts: std::collections::BTreeSet<usize> = (0..24).map(|_| started(&mut app)).collect();
    assert!(starts.len() > 1, "always the song at {starts:?}");
    // so does Play with no one track picked
    let starts: std::collections::BTreeSet<usize> = (0..24)
        .map(|_| {
            app.command(command::LIBRARY_PLAY);
            app.player.borrow().index()
        })
        .collect();
    assert!(starts.len() > 1, "always the song at {starts:?}");
    // a track pressed twice is the one that plays, the list around it
    library_click(&mut app, library_row(Pane::Tracks, Narrow::Two, 3), true);
    assert_eq!(app.player.borrow().index(), 3);
    assert_eq!(titles(&app).len(), 6);
}

#[test]
fn the_window_opens_inside_a_small_screen_and_its_left_edge_sizes_it() {
    let config = common::scratch("library-small-screen");
    // a laptop's screen, less the taskbar along its bottom
    let small = Area::new(0, 0, 800, 560);
    let mut app = App::with(
        Options::parse(&common::args("--volume 0")),
        &common::resources(),
        (800, 600),
        Some(config.clone()),
        Player::silent(),
    );
    app.set_screens(&[small]);
    app.start();
    app.step();
    app.command(command::LIBRARY);
    app.step();
    let frame = |app: &App| {
        let view = app.windows().into_iter().find(|v| v.id == LIBRARY_WINDOW);
        view.expect("the library's window").frame
    };
    let at = frame(&app);
    let inside =
        |a: Area| a.x >= small.x && a.y >= small.y && a.x + a.w <= small.w && a.y + a.h <= small.h;
    assert!(inside(at), "{at:?} on {small:?}");
    // its left edge, taken 30 points to the left: as much wider, its right edge stays
    let zoom = app.zoom();
    let (x, y) = (at.x + 1, at.y + at.h / 2);
    let at_point = |app: &mut App, x: i32| {
        app.set_pointer_point(x, y);
        (x / zoom, y / zoom)
    };
    let down = at_point(&mut app, x);
    app.pointer_down(down.0, down.1, 1);
    let moved = at_point(&mut app, x - 30);
    app.pointer_move(moved.0, moved.1);
    app.pointer_up(moved.0, moved.1);
    app.step();
    let now = frame(&app);
    assert_eq!(
        (now.x, now.x + now.w),
        (at.x - 30, at.x + at.w),
        "{now:?} from {at:?}"
    );
}

#[test]
fn inline_buttons_and_header_card_play_or_enqueue_albums_and_artists_and_mark_active_rows() {
    use alpaca_ui::browser::Browser;
    use alpaca_ui::list::{ACTION_INSET, ACTION_W, HEAD_H, PICTURED_H, ROW_H, TILE_ACTION};
    let config = scratch("library-inline-play");
    let music = config.join("Music");
    for (path, tags) in [
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
        ("Zebra/Dust/01.wav", ("Zebra", "Dust", 1, "Plain")),
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = start("", &config);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();

    let ref_browser = Browser::new("", Vec::new(), alpaca_ui::panel::Palette::default());
    let artists_rect = ref_browser.rect(Pane::Artists);
    let albums_rect = ref_browser.rect(Pane::Albums);

    // Single-click inline Play on Zebra (row 2 of Artists) plays all 3 Zebra tracks
    // without changing the current filter (all 4 tracks remain visible).
    let zebra_y = artists_rect.top + HEAD_H + 2 * ROW_H + ROW_H / 2;
    let zebra_play = (
        artists_rect.right() - 12 - ACTION_INSET - ACTION_W - ACTION_W / 2,
        zebra_y,
    );
    library_click(&mut app, zebra_play, false);
    app.player.borrow_mut().pause();
    app.step();
    assert_eq!(
        titles(&app),
        ["Zebra - Plain", "Zebra - Mane", "Zebra - Hoof"]
    );
    assert_eq!(app.library_says(), "4 tracks");
    // Both Zebra in Artists (row 2) and Dust in Albums (row 2: All, Core, Dust, Stripes) are marked
    assert_eq!(app.library_playing_in(Pane::Artists), [2]);
    assert_eq!(app.library_playing_in(Pane::Albums), [2]);

    // Single-click inline Enqueue on Apple's Core (row 1 of Albums) appends Core
    let core_y = albums_rect.top + HEAD_H + PICTURED_H + PICTURED_H / 2;
    let core_queue = (
        albums_rect.right() - 12 - ACTION_INSET - ACTION_W / 2,
        core_y,
    );
    library_click(&mut app, core_queue, false);
    assert_eq!(
        titles(&app),
        [
            "Zebra - Plain",
            "Zebra - Mane",
            "Zebra - Hoof",
            "Apple - Seed",
        ]
    );

    // Pick Zebra -> Stripes so the album header card shows, then pick only track #2 in Tracks.
    // Clicking Play and + Queue on the album header card acts on all of Stripes, not just track #2.
    library_click(&mut app, library_row(Pane::Artists, Narrow::Two, 2), false);
    library_click(&mut app, library_row(Pane::Albums, Narrow::Two, 2), false);
    app.step();
    assert_eq!(app.library_head().map(|h| h.0).as_deref(), Some("Stripes"));
    library_click(
        &mut app,
        (
            ref_browser.rect(Pane::Tracks).left + 12,
            library_row(Pane::Tracks, Narrow::Two, 1).1 + 82,
        ),
        false,
    );
    let tracks_top = ref_browser.rect(Pane::Tracks).top;
    let head_y = tracks_top + 36;
    let head_right = albums_rect.right();
    let head_queue = (head_right - 12 - 44, head_y);
    let head_play = (head_right - 12 - 88 - 8 - 40, head_y);
    library_click(&mut app, head_play, false);
    app.player.borrow_mut().pause();
    app.step();
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
    assert_eq!(app.library_playing_in(Pane::Artists), [2]);
    assert_eq!(app.library_playing_in(Pane::Albums), [2]);
    library_click(&mut app, head_queue, false);
    assert_eq!(
        titles(&app),
        [
            "Zebra - Mane",
            "Zebra - Hoof",
            "Zebra - Mane",
            "Zebra - Hoof",
        ]
    );

    // Albums tile grid: inline Play on Core (tile 1) starts Core in one click and marks tile 1
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 3), false);
    app.step();
    let mut tile_browser = Browser::new("", Vec::new(), alpaca_ui::panel::Palette::default());
    tile_browser.set_panes(Narrow::Tiles);
    let tiles_rect = tile_browser.rect(Pane::Albums);
    let across = tile_browser.list(Pane::Albums).across() as i32;
    let tile_w = (tiles_rect.width - 12) / across;
    let pic = tile_browser.list(Pane::Albums).tile_picture();
    let core_tile_play = (
        tiles_rect.left + tile_w + 8 + pic - 6 - TILE_ACTION - 4 - TILE_ACTION / 2,
        tiles_rect.top + HEAD_H + 8 + pic - 6 - TILE_ACTION / 2,
    );
    library_click(&mut app, core_tile_play, false);
    app.player.borrow_mut().pause();
    app.step();
    assert_eq!(titles(&app), ["Apple - Seed"]);
    assert_eq!(app.library_playing_in(Pane::Albums), [1]);

    // Stopping playback clears active artist and album marks
    app.player.borrow_mut().stop();
    app.step();
    assert!(app.library_playing_in(Pane::Albums).is_empty());
}

#[test]
fn artists_place_shows_full_height_artists_with_album_tiles_and_tracks() {
    let config = scratch("library-artists");
    let music = config.join("Music");
    for (path, tags) in [
        ("Zebra/Stripes/01.wav", ("Zebra", "Stripes", 1, "Mane")),
        ("Zebra/Stripes/02.wav", ("Zebra", "Stripes", 2, "Hoof")),
        ("Zebra/Dust/01.wav", ("Zebra", "Dust", 1, "Plain")),
        ("Apple/Core/01.wav", ("Apple", "Core", 1, "Seed")),
    ] {
        tagged(&music, path, tags);
    }
    std::fs::remove_file(music.join("silence.wav")).unwrap();
    let mut app = start("", &config);
    app.add_library_folders(&[music.to_string_lossy().into_owned()]);
    scanned(&mut app);
    app.command(command::LIBRARY);
    app.step();

    // Row 2 down the side is Artists
    library_click(&mut app, library_row(Pane::Side, Narrow::Two, 2), false);
    app.step();
    assert_eq!(
        (app.library_place().as_str(), app.library_says().as_str()),
        ("Artists", "4 tracks")
    );
    // Picking Zebra (row 2: All, Apple, Zebra) narrows both album tiles and tracks
    library_click(
        &mut app,
        library_row(Pane::Artists, Narrow::Split, 2),
        false,
    );
    app.step();
    assert_eq!(app.library_says(), "3 tracks");
    // No redundant header card when albums show as tiles
    assert_eq!(app.library_head(), None);
    // Tab moves to album tiles; pick Stripes (tile 2: All, Dust, Stripes) and play it
    for key in ["tab", "down", "right", "right", "return"] {
        app.key_in(LIBRARY_WINDOW, key);
    }
    app.step();
    assert_eq!(titles(&app), ["Zebra - Mane", "Zebra - Hoof"]);
}
