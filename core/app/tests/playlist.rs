// SPDX-License-Identifier: GPL-3.0-or-later

//! Playing through the list, and the playlist window: its selection, keys, wheel, removing and
//! sorting. No test opens a window or makes a sound.

mod common;

use alpaca_app::{command, App, Ask, MediaKey, Menu, Request};
use alpaca_player::Status;

use common::*;

#[test]
fn playback_goes_through_the_song_and_the_list() {
    let dir = scratch("playback");
    let names: Vec<String> = (0..12)
        .map(|n| song(&dir, &format!("{n:02}.wav")))
        .collect();
    let mut app = start(&format!("{} --volume 0", names.join(" ")), &dir);
    assert_eq!(app.player.borrow().index(), 0);
    app.command(command::END_OF_LIST);
    assert_eq!(app.player.borrow().index(), 11);
    app.command(command::TRACKS_BACK);
    assert_eq!(app.player.borrow().index(), 1);
    app.command(command::TRACKS_BACK);
    assert_eq!(app.player.borrow().index(), 0, "not before the first");
    app.command(command::TRACKS_FORWARD);
    assert_eq!(app.player.borrow().index(), 10);
    app.command(command::TRACKS_FORWARD);
    assert_eq!(app.player.borrow().index(), 11, "not past the last");
    app.command(command::START_OF_LIST);
    assert_eq!(app.player.borrow().index(), 0);

    // stop after current: checked in the menu, and the song's end stops on the next one
    app.command(command::STOP_AFTER_CURRENT);
    assert!(app
        .menu(Menu::Popup)
        .lines()
        .any(|l| l == "C\t76\t1\t0\tStop after current\tctrl+v"));
    let over = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.player.borrow().status() == Status::Playing && std::time::Instant::now() < over {
        app.player.borrow_mut().poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let player = app.player.borrow();
    assert_eq!(player.status(), Status::Stopped);
    assert_eq!(player.index(), 1, "the next song waits");
    assert!(!player.stop_after_current(), "it held for the one song");
}

#[test]
fn the_playlists_selection_follows_its_commands() {
    let (mut app, _) = with_songs("select", &["a.wav", "b.wav", "c.wav", "d.wav"]);
    assert!(app.selection().is_empty());
    app.command(command::SELECT_ALL);
    assert_eq!(app.selection(), [0, 1, 2, 3]);
    app.select(&[2, 0]);
    assert_eq!(app.selection(), [0, 2], "lowest first");
    app.command(command::SELECT_INVERT);
    assert_eq!(app.selection(), [1, 3]);
    app.command(command::SELECT_NONE);
    assert!(app.selection().is_empty());

    // what a classic playlist's Sel button picks is those commands
    app.asked(&asks("PLAYLIST", Some("select_all")));
    assert_eq!(app.selection(), [0, 1, 2, 3]);
    app.asked(&asks("PLAYLIST", Some("select_invert")));
    assert!(app.selection().is_empty());
    app.asked(&asks("PLAYLIST", Some("select_invert")));
    app.asked(&asks("PLAYLIST", Some("select_none")));
    assert!(app.selection().is_empty());
}

#[test]
fn the_wheel_scrolls_the_playlist_under_it_and_turns_the_volume_elsewhere() {
    let dir = scratch("wheel");
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 30]);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let (list, main) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.window_of("pledit").expect("a playlist window");
        let main = skin.runtime.main_window().unwrap();
        (
            skin.runtime.window_rect(list),
            skin.runtime.window_rect(main),
        )
    };
    // the row under a press near the list's top says how far it scrolled
    let first_row = |app: &mut App| {
        let skin = app.skin().unwrap();
        skin.runtime.pointer_down(list.left + 60, list.top + 26, 1);
        skin.runtime.pointer_up(list.left + 60, list.top + 26);
        app.step();
        app.selection()
    };
    assert_eq!(first_row(&mut app), [0]);
    let volume = app.player.borrow().volume();

    // two notches down over the list: six rows
    app.wheel((list.left + 60, list.top + 40), -2.0, false);
    app.step();
    assert_eq!(first_row(&mut app), [6]);
    assert_eq!(app.player.borrow().volume(), volume, "the volume stays");
    // a trackpad moves the list as far as the fingers go: 26 points up are two rows back
    for _ in 0..13 {
        app.wheel((list.left + 60, list.top + 40), 2.0, true);
    }
    app.step();
    assert_eq!(first_row(&mut app), [4]);
    // past the top it stops
    app.wheel((list.left + 60, list.top + 40), 50.0, false);
    app.step();
    assert_eq!(first_row(&mut app), [0]);

    // over the volume slider the wheel is the volume: Winamp has it at 107, 58 of the main
    // window
    let slider = (main.left + 130, main.top + 62);
    app.wheel(slider, -3.0, false);
    assert_eq!(app.player.borrow().volume(), volume - 12);
    for _ in 0..16 {
        app.wheel(slider, 2.0, true);
    }
    assert_eq!(
        app.player.borrow().volume(),
        volume - 12 + 8,
        "32 points are two notches"
    );
    // anywhere else on the skin it does nothing
    let volume = app.player.borrow().volume();
    for at in [
        (main.left + 30, main.top + 30),
        (main.left + 200, main.top + 100),
        (5, 5),
    ] {
        app.wheel(at, -3.0, false);
    }
    assert_eq!(app.player.borrow().volume(), volume);
    app.step();
    assert_eq!(first_row(&mut app), [0], "the list stays");

    // a modern skin names its slider
    app.wear(&resources().join("skins/walkit-modern.wal"));
    app.step();
    let (window, slider) = {
        let skin = app.skin().unwrap();
        let slider = skin.runtime.object_info("volume").expect("a volume slider");
        (skin.runtime.window_rect(slider.window), slider.rect)
    };
    app.wheel(
        (window.left + slider.left + 10, window.top + slider.top + 4),
        2.0,
        false,
    );
    assert_eq!(app.player.borrow().volume(), volume + 8);
    app.wheel(
        (window.left + slider.left + 10, window.top + slider.top - 20),
        2.0,
        false,
    );
    assert_eq!(app.player.borrow().volume(), volume + 8);
}

#[test]
fn what_is_dropped_on_the_playlist_joins_it_and_elsewhere_takes_its_place() {
    let dir = scratch("dropped");
    let names: Vec<String> = ["a.wav", "b.wav", "c.wav", "d.wav"]
        .iter()
        .map(|name| song(&dir, name))
        .collect();
    let mut app = start(&format!("{} --volume 0", names[0]), &dir);
    app.step();
    let (list, main) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.window_of("pledit").expect("a playlist window");
        let main = skin.runtime.main_window().unwrap();
        (
            skin.runtime.window_rect(list),
            skin.runtime.window_rect(main),
        )
    };
    let count = |app: &App| app.player.borrow().entries().len();
    assert_eq!(count(&app), 1);

    // two songs on the playlist's title bar, in one go: both join, the song stays
    app.drop_at(Some((list.left + 60, list.top + 5)), &names[1..3]);
    assert_eq!(count(&app), 3);
    assert_eq!(app.player.borrow().index(), 0);
    // over the list itself too
    app.drop_at(Some((list.left + 60, list.top + 40)), &names[3..]);
    assert_eq!(count(&app), 4);

    // two on the main window: they are the playlist now, and the first plays
    app.drop_at(Some((main.left + 60, main.top + 40)), &names[2..]);
    assert_eq!(count(&app), 2);
    assert_eq!(app.player.borrow().index(), 0);
    // where the shell cannot say where it fell, it is as on the main window
    app.drop_at(None, &names[..3]);
    assert_eq!(count(&app), 3);

    // a skin is worn wherever it falls, and what came with it still joins
    let skin = resources().join("skins/walkit-modern.wal");
    let both = [skin.to_string_lossy().into_owned(), names[3].clone()];
    app.drop_at(Some((list.left + 60, list.top + 40)), &both);
    assert!(app.skin_name().contains("walkit-modern"));
    assert_eq!(count(&app), 4);
}

#[test]
fn the_wheel_scrolls_a_modern_skins_playlist() {
    let dir = scratch("modern-wheel");
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 30]);
    app.wear(&resources().join("skins/walkit-modern.wal"));
    app.step();
    let list = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.window_of("pledit").expect("a playlist window");
        skin.runtime.window_rect(id)
    };
    // the row under a press near the list's top says how far it scrolled
    let first_row = |app: &mut App| {
        let skin = app.skin().unwrap();
        skin.runtime.pointer_down(list.left + 60, list.top + 26, 1);
        skin.runtime.pointer_up(list.left + 60, list.top + 26);
        app.step();
        app.selection()
    };
    assert_eq!(first_row(&mut app), [0]);
    // two notches down: six rows
    app.wheel((list.left + 60, list.top + 40), -2.0, false);
    app.step();
    assert_eq!(first_row(&mut app), [6]);
    // a trackpad moves the list as far as the fingers go: 30 points up are two rows back
    for _ in 0..15 {
        app.wheel((list.left + 60, list.top + 40), 2.0, true);
    }
    app.step();
    assert_eq!(first_row(&mut app), [4]);
    // past the top it stops; outside the window, and over the window's title bar above the
    // list, the wheel is not the list's
    app.wheel((list.left + 60, list.top + 40), 50.0, false);
    app.wheel((list.left + 60, list.top - 40), -2.0, false);
    app.wheel((list.left + 60, list.top + 8), -2.0, false);
    app.step();
    assert_eq!(first_row(&mut app), [0]);
}

#[test]
fn the_playlist_follows_the_song_that_plays() {
    let dir = scratch("follow");
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 30]);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let list = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.window_of("pledit").expect("a playlist window");
        skin.runtime.window_rect(id)
    };
    // the row under a press near the list's top says how far it scrolled
    let first_row = |app: &mut App| {
        let skin = app.skin().unwrap();
        skin.runtime.pointer_down(list.left + 60, list.top + 26, 1);
        skin.runtime.pointer_up(list.left + 60, list.top + 26);
        app.step();
        app.selection()[0]
    };
    assert_eq!(first_row(&mut app), 0);
    // the song after the next, and so on: past what the window shows the list comes along
    for _ in 0..14 {
        app.command(command::NEXT);
        app.step();
    }
    app.command(command::STOP);
    assert_eq!(app.player.borrow().index(), 14);
    let top = first_row(&mut app);
    assert!(
        (12..=14).contains(&top),
        "song 14 is in view: the first row is {top}"
    );
    // the listener scrolls away, and the list stays there while the same song is current
    app.wheel((list.left + 60, list.top + 40), 50.0, false);
    app.step();
    app.step();
    assert_eq!(first_row(&mut app), 0);
    // a key in the list brings back no more than it must: from the top, the row selected
    // comes in at the bottom
    let window = app.skin().unwrap().runtime.window_of("pledit").unwrap().0;
    app.select(&[16]);
    app.key_in(window, "down");
    app.step();
    assert_eq!(app.selection(), [17]);
    let top = first_row(&mut app);
    assert!(
        (1..=15).contains(&top),
        "row 17 came in from below: the first row is {top}"
    );
    // another song, and the list is back with it; another skin, and its list is too
    app.player.borrow_mut().select(20);
    app.step();
    let top = first_row(&mut app);
    assert!(
        (18..=20).contains(&top),
        "song 20 is in view: the first row is {top}"
    );
    let other = dir.join("Other.wsz");
    std::fs::copy(resources().join("skins/walkit-classic.wsz"), &other).unwrap();
    assert!(app.wear(&other));
    app.step();
    app.step();
    let top = first_row(&mut app);
    assert!(
        (18..=20).contains(&top),
        "the new skin's list is at song 20 too: the first row is {top}"
    );
}

#[test]
fn a_modern_skins_playlist_follows_the_song_and_the_keys() {
    let dir = scratch("modern-follow");
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 30]);
    app.wear(&resources().join("skins/walkit-modern.wal"));
    app.step();
    let (window, list) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.object_info("pl.list").expect("a playlist");
        (list.window, skin.runtime.window_rect(list.window))
    };
    let at = app
        .skin()
        .unwrap()
        .runtime
        .object_info("pl.list")
        .unwrap()
        .rect;
    // the row under a press at the list's top: the first row shown
    let first_row = |app: &mut App| {
        let skin = app.skin().unwrap();
        let (x, y) = (list.left + at.left + 20, list.top + at.top + 5);
        skin.runtime.pointer_down(x, y, 1);
        skin.runtime.pointer_up(x, y);
        app.step();
        app.selection()[0]
    };
    assert_eq!(first_row(&mut app), 0);
    // another song, far down: it comes into the middle of the nine rows shown
    app.player.borrow_mut().select(20);
    app.step();
    assert_eq!(first_row(&mut app), 16);
    // the arrow keys bring the selection into view as little as they must
    app.select(&[16]);
    assert!(app.key_in(window.0, "up"));
    assert_eq!(app.selection(), [15]);
    app.step();
    assert_eq!(first_row(&mut app), 15);
}

/// A modern skin whose main window holds two buttons over a playlist, as Bento's holds one.
const LIST_INSIDE_XML: &str = r#"<WinampAbstractionLayer version="0.8">
<container id="main" name="Inside" default_visible="1"><layout id="normal" w="200" h="140">
<button id="b.play" action="PLAY" x="3" y="4" w="30" h="12"/>
<button id="b.stop" action="STOP" x="46" y="4" w="30" h="12"/>
<component id="list" param="guid:{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}" x="0" y="20" w="200" h="120"/>
</layout></container>
</WinampAbstractionLayer>"#;

#[test]
fn a_playlist_inside_another_window_takes_its_keys_after_a_press() {
    use std::io::Write;
    let dir = scratch("list-inside");
    let inside = dir.join("Inside.wal");
    {
        let mut to = zip::ZipWriter::new(std::fs::File::create(&inside).unwrap());
        to.start_file("skin.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        to.write_all(LIST_INSIDE_XML.as_bytes()).unwrap();
        to.finish().unwrap();
    }
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 10]);
    assert!(app.wear(&inside));
    app.step();
    let (main, at) = {
        let skin = app.skin().unwrap();
        let id = skin.runtime.main_window().unwrap();
        (id.0, skin.runtime.window_rect(id))
    };
    let volume = app.player.borrow().volume();
    // rows from y 23 of the window, 15 high
    let press = |app: &mut App, row: i32, touch: i32| {
        let (x, y) = (at.left + 60, at.top + 30 + row * 15);
        app.pointer_down(x, y, touch);
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.pointer_up(x, y);
        app.step();
    };
    // before a press on the list the arrows are the window's: the volume
    assert!(app.key_in(main, "up"));
    assert_eq!(app.player.borrow().volume(), volume + 5);
    // pressed, the list has them: the selection moves, the volume stays
    press(&mut app, 2, 1);
    assert_eq!(app.selection(), [2]);
    assert!(app.key_in(main, "down"));
    assert_eq!(app.selection(), [3]);
    assert_eq!(app.player.borrow().volume(), volume + 5);
    // Shift with the arrows selects from where the keys were
    assert!(app.key_in(main, "shift+down"));
    assert!(app.key_in(main, "shift+down"));
    assert_eq!(app.selection(), [3, 4, 5]);
    assert!(app.key_in(main, "shift+up"));
    assert_eq!(app.selection(), [3, 4]);
    // Command picks rows one by one, Shift a run of them
    app.set_modifiers(true, false);
    press(&mut app, 7, 2);
    app.set_modifiers(false, false);
    assert_eq!(app.selection(), [3, 4, 7]);
    press(&mut app, 0, 3);
    app.set_modifiers(false, true);
    press(&mut app, 2, 4);
    app.set_modifiers(false, false);
    assert_eq!(app.selection(), [0, 1, 2]);
    // select all and delete reach the list wherever the keys are
    app.command(command::SELECT_ALL);
    assert_eq!(app.selection().len(), 10);
    app.command(command::SELECT_NONE);
    press(&mut app, 4, 5);
    assert!(app.key_in(main, "delete"));
    assert_eq!(app.player.borrow().entries().len(), 9);
    // a press on a button takes the keys back to the window
    app.pointer_down(at.left + 60, at.top + 9, 6);
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.pointer_up(at.left + 60, at.top + 9);
    app.step();
    let volume = app.player.borrow().volume();
    assert!(app.key_in(main, "down"));
    assert_eq!(app.player.borrow().volume(), volume - 5);
}

#[test]
fn the_arrow_keys_move_the_selection_in_the_playlists_window() {
    let dir = scratch("arrows");
    let mut app = start("", &dir);
    let one = song(&dir, "a.wav");
    app.picked(Ask::AddSongs, &vec![one; 30]);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let (list, main, at) = {
        let skin = app.skin().unwrap();
        let list = skin.runtime.window_of("pledit").expect("a playlist window");
        let rect = skin.runtime.window_rect(list);
        (list.0, skin.runtime.main_window().unwrap().0, rect)
    };
    let volume = app.player.borrow().volume();

    // the first press selects the current song, the next ones move from it
    assert!(app.key_in(list, "down"));
    assert_eq!(app.selection(), [0]);
    assert!(app.key_in(list, "down"));
    assert!(app.key_in(list, "down"));
    assert_eq!(app.selection(), [2]);
    assert!(app.key_in(list, "up"));
    assert_eq!(app.selection(), [1]);
    assert_eq!(
        app.player.borrow().volume(),
        volume,
        "not the volume, in this window"
    );
    assert!(app.key_in(list, "end"));
    assert_eq!(app.selection(), [29]);
    assert!(app.key_in(list, "down"));
    assert_eq!(app.selection(), [29], "the list ends there");
    assert!(app.key_in(list, "home"));
    assert!(app.key_in(list, "up"));
    assert_eq!(app.selection(), [0]);

    // the list follows the selection: after going down past what shows, the row under a
    // press near the list's bottom edge of rows is the selected one or one near it
    for _ in 0..12 {
        app.key_in(list, "down");
    }
    assert_eq!(app.selection(), [12]);
    app.step();
    let skin = app.skin().unwrap();
    skin.runtime.pointer_down(at.left + 60, at.top + 26, 1);
    skin.runtime.pointer_up(at.left + 60, at.top + 26);
    app.step();
    let top = app.selection()[0];
    assert!(
        (10..=12).contains(&top),
        "the list scrolled with the selection: its first row is {top}"
    );

    // return plays what is selected, delete removes it
    app.select(&[5]);
    assert!(app.key_in(list, "return"));
    assert_eq!(app.player.borrow().index(), 5);
    app.command(command::STOP);
    assert!(app.key_in(list, "delete"));
    assert_eq!(app.player.borrow().entries().len(), 29);

    // in the main window the arrows are Winamp's: the volume
    assert!(app.key_in(main, "up"));
    assert_eq!(app.player.borrow().volume(), volume + 5);
    assert!(app.selection().is_empty());
}

#[test]
fn the_delete_key_removes_the_selection_and_return_plays_it() {
    let (mut app, _) = with_songs("keys", &["a.wav", "b.wav", "c.wav"]);
    assert!(app.key("delete"), "the key is the playlist's");
    assert_eq!(titles(&app).len(), 3, "nothing selected: nothing goes");
    app.select(&[0, 2]);
    assert!(app.key("delete"));
    assert_eq!(titles(&app), ["b"]);
    assert!(app.selection().is_empty());
    app.picked(Ask::AddSongs, &[]);
    app.select(&[0]);
    assert!(app.key("return"));
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    // Winamp's keys still go to the player
    assert!(app.key("v"));
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Stopped);
    assert!(!app.key("q"), "not a key of the app's");
}

#[test]
fn removing_takes_the_selection_or_what_is_not_selected() {
    let (mut app, dir) = with_songs("remove", &["a.wav", "b.wav", "c.wav", "d.wav"]);
    app.command(command::REMOVE_SELECTED);
    assert_eq!(titles(&app).len(), 4, "nothing selected: nothing goes");
    app.command(command::CROP);
    assert_eq!(
        titles(&app).len(),
        4,
        "nothing selected: cropping keeps the list"
    );

    app.select(&[1]);
    app.asked(&asks("PLAYLIST", Some("remove_selected")));
    assert_eq!(titles(&app), ["a", "c", "d"]);
    assert!(app.selection().is_empty(), "the rows are other entries now");

    app.select(&[0, 2]);
    app.asked(&asks("PLAYLIST", Some("crop")));
    assert_eq!(titles(&app), ["a", "d"]);

    // a file that is gone, and one that is there twice
    let d = dir.join("d.wav").to_string_lossy().into_owned();
    app.picked(Ask::AddSongs, &[d.clone(), song(&dir, "e.wav"), d]);
    assert_eq!(titles(&app), ["a", "d", "d", "e", "d"]);
    app.command(command::REMOVE_DUPLICATES);
    assert_eq!(titles(&app), ["a", "d", "e"]);
    std::fs::remove_file(dir.join("a.wav")).unwrap();
    app.command(command::REMOVE_DEAD);
    assert_eq!(titles(&app), ["d", "e"]);

    app.asked(&asks("PLAYLIST", Some("remove_misc")));
    let asked = app.take_requests();
    assert!(
        matches!(
            asked.as_slice(),
            [Request::Popup {
                menu: Menu::RemoveMisc,
                at: Some((10, 20))
            }]
        ),
        "the Rem button's Misc asked {asked:?}"
    );
    app.asked(&asks("PLAYLIST", Some("list_new")));
    assert!(titles(&app).is_empty());
}

#[test]
fn sorting_keeps_the_song_that_is_current() {
    let dir = scratch("sort");
    let mut app = start("", &dir);
    std::fs::create_dir_all(dir.join("x")).unwrap();
    std::fs::create_dir_all(dir.join("y")).unwrap();
    let songs = [
        song(&dir.join("y"), "Alpha.wav"),
        song(&dir.join("x"), "beta.wav"),
        song(&dir.join("x"), "Gamma.wav"),
    ];
    app.picked(Ask::AddSongs, &songs);
    app.player.borrow_mut().select(1);
    app.select(&[0]);

    app.command(command::SORT_PATH);
    assert_eq!(
        titles(&app),
        ["beta", "Gamma", "Alpha"],
        "by folder, then name"
    );
    assert_eq!(
        app.player.borrow().index(),
        0,
        "beta is still the current song"
    );
    assert!(
        app.selection().is_empty(),
        "the rows moved under the selection"
    );
    app.command(command::SORT_FILENAME);
    assert_eq!(
        titles(&app),
        ["Alpha", "beta", "Gamma"],
        "without regard to case"
    );
    assert_eq!(app.player.borrow().index(), 1);
    app.command(command::REVERSE);
    assert_eq!(titles(&app), ["Gamma", "beta", "Alpha"]);
    app.command(command::SORT_TITLE);
    assert_eq!(titles(&app), ["Alpha", "beta", "Gamma"]);
    app.command(command::RANDOMIZE);
    let mut shuffled = titles(&app);
    shuffled.sort_by_key(|title| title.to_lowercase());
    assert_eq!(
        shuffled,
        ["Alpha", "beta", "Gamma"],
        "the same songs in some order"
    );
    let current = app.player.borrow().index();
    assert_eq!(titles(&app)[current], "beta");

    // the Misc button's Sort is a menu of these
    app.take_requests();
    app.asked(&asks("PLAYLIST", Some("sort")));
    assert!(matches!(
        app.take_requests().as_slice(),
        [Request::Popup {
            menu: Menu::Sort,
            ..
        }]
    ));
    let sort = app.menu(Menu::Sort);
    assert!(
        sort.lines()
            .any(|l| l == "C\t49\t0\t0\tSort list by filename\tctrl+shift+2"),
        "{sort}"
    );
}

#[test]
fn a_file_tells_what_it_is_and_the_list_becomes_a_page() {
    let (mut app, dir) = with_songs("info", &["first.wav", "second & <third>.wav"]);
    // with nothing selected a question is about the current song
    app.asked(&asks("PLAYLIST", Some("file_info")));
    assert_eq!(app.take_requests(), [Request::Info(0)]);
    app.asked(&asks("TRACKINFO", None));
    assert_eq!(app.take_requests(), [Request::Info(0)]);
    // a right click on a row is about that row
    app.asked(&asks("PLAYLIST_MENU", Some("1")));
    assert_eq!(app.selection(), [1]);
    assert!(matches!(
        app.take_requests().as_slice(),
        [Request::Popup {
            menu: Menu::PlaylistRow,
            ..
        }]
    ));
    app.command(command::FILE_INFO);
    assert_eq!(app.take_requests(), [Request::Info(1)]);
    app.command(command::REVEAL);
    assert_eq!(
        app.take_requests(),
        [Request::Reveal(dir.join("second & <third>.wav"))]
    );
    app.command(command::PLAY_SELECTED);
    assert_eq!(app.player.borrow().index(), 1);
    app.command(command::STOP);

    let info = app.file_info(0).expect("the first song");
    let lines: Vec<&str> = info.lines().collect();
    assert_eq!(lines[0], "first");
    assert!(lines.contains(&"Length: 0:01"), "{info}");
    assert!(
        lines.contains(&"Format: pcm_s16le, 44100 Hz, stereo, 1411 kbps"),
        "{info}"
    );
    assert_eq!(
        *lines.last().unwrap(),
        format!("File: {}", dir.join("first.wav").display())
    );
    assert_eq!(app.file_info(7), None);

    app.asked(&asks("PLAYLIST", Some("misc_options")));
    assert!(matches!(
        app.take_requests().as_slice(),
        [Request::Popup {
            menu: Menu::MiscOptions,
            ..
        }]
    ));
    app.command(command::HTML_LIST);
    assert_eq!(app.take_requests(), [Request::Ask(Ask::SaveHtml)]);
    // wait for the background reader to fill in every entry's duration before exporting HTML
    wait_read(&mut app);
    let page = dir.join("list.html");
    app.picked(Ask::SaveHtml, &[page.to_string_lossy().into_owned()]);
    assert_eq!(app.take_requests(), [Request::Open(page.clone())]);
    let html = std::fs::read_to_string(page).unwrap();
    assert!(
        html.contains("<li>first <small>(0:01)</small></li>"),
        "{html}"
    );
    assert!(
        html.contains("<li>second &amp; &lt;third&gt; <small>(0:01)</small></li>"),
        "{html}"
    );
    assert!(html.contains("<p>2 songs, 0:02</p>"));
}

#[test]
fn the_skin_itself_selects_a_row_and_its_button_removes_it() {
    // through the engine: a press on a row of a classic playlist selects it, and a double
    // click on the Rem button picks its lowest item, Remove Selected. The engine clears what
    // it shows as selected right after the pick; the app still removes the row that was
    let (mut app, _) = with_songs("engine", &["a.wav", "b.wav", "c.wav"]);
    app.wear(&resources().join("skins/walkit-classic.wsz"));
    app.step();
    let playlist = {
        let windows = app.skin().unwrap().windows();
        // the playlist is the lowest of the three on the screen
        windows
            .iter()
            .map(|w| (w.rect.left, w.rect.top, w.rect.height))
            .max_by_key(|w| w.1)
            .unwrap()
    };
    let (left, top, height) = playlist;
    let skin = app.skin().unwrap();
    // the second row: rows are 13 high from 20 down
    skin.runtime.pointer_down(left + 60, top + 20 + 13 + 6, 1);
    skin.runtime.pointer_up(left + 60, top + 20 + 13 + 6);
    app.step();
    assert_eq!(app.selection(), [1]);
    // the Rem button: 43 from the left, 30 from the bottom
    let (x, y) = (left + 43 + 10, top + height - 30 + 8);
    let skin = app.skin().unwrap();
    skin.runtime.pointer_down(x, y, 2);
    skin.runtime.double_tap(x, y, 2);
    skin.runtime.pointer_up(x, y);
    app.step();
    assert_eq!(titles(&app), ["a", "c"]);
    assert!(app.selection().is_empty());
}

#[test]
fn the_system_is_told_of_the_song_when_something_changed() {
    let (mut app, _dir) = with_songs("now-playing", &["a.wav", "b.wav"]);
    wait_read(&mut app);
    // nothing plays: said once
    assert_eq!(app.now_playing_change(), Some(None));
    assert_eq!(app.now_playing_change(), None);

    // the one key for play and pause
    app.media_key(MediaKey::PlayPause);
    let song = app.now_playing_change().flatten().expect("a song plays");
    assert_eq!((song.title.as_str(), song.playing), ("a", true));
    assert_eq!((song.artist.as_str(), song.length_ms), ("", 1000));
    assert_eq!(app.now_playing_change(), None, "nothing changed since");
    app.media_key(MediaKey::PlayPause);
    let song = app
        .now_playing_change()
        .flatten()
        .expect("the song, paused");
    assert!(!song.playing);
    // a pause when nothing plays changes nothing
    app.media_key(MediaKey::Pause);
    assert_eq!(app.now_playing_change(), None);

    app.media_key(MediaKey::Play);
    app.media_key(MediaKey::Next);
    let song = app.now_playing_change().flatten().expect("the next song");
    assert_eq!((song.title.as_str(), song.playing), ("b", true));
    app.media_key(MediaKey::Previous);
    assert_eq!(app.now_playing_change().flatten().unwrap().title, "a");
    app.media_key(MediaKey::Stop);
    assert_eq!(app.now_playing_change(), Some(None), "nothing plays");
}

fn wait_read(app: &mut App) {
    let over = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.player.borrow().reading() && std::time::Instant::now() < over {
        app.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.step();
}

#[test]
fn dropped_folder_entries_join_unread_and_fill_on_step() {
    let dir = scratch("drop-async");
    let folder = dir.join("album");
    std::fs::create_dir_all(&folder).unwrap();
    song(&folder, "01.wav");
    song(&folder, "02.wav");
    let mut app = start("", &dir);
    app.drop_at(None, &[folder.to_string_lossy().into_owned()]);
    {
        let player = app.player.borrow();
        assert_eq!(player.entries().len(), 2);
        assert!(player.entries().iter().all(|e| !e.read));
    }
    wait_read(&mut app);
    let player = app.player.borrow();
    assert!(player
        .entries()
        .iter()
        .all(|e| e.read && e.info.length_ms == 1000));
}

#[test]
fn keys_from_outside_move_in_the_song_and_end_the_app() {
    let (mut app, _dir) = with_songs("media-seek", &["a.wav"]);
    app.media_key(MediaKey::Play);
    app.media_key(MediaKey::Pause);
    app.media_key(MediaKey::Seek(400));
    assert_eq!(app.player.borrow().position_ms(), 400);
    app.media_key(MediaKey::SeekBy(300));
    assert_eq!(app.player.borrow().position_ms(), 700);
    app.media_key(MediaKey::SeekBy(-5000));
    assert_eq!(app.player.borrow().position_ms(), 0, "not before its start");
    app.media_key(MediaKey::SeekBy(5000));
    assert_eq!(app.player.borrow().position_ms(), 1000, "not past its end");

    app.take_requests();
    app.media_key(MediaKey::Quit);
    assert!(app.take_requests().contains(&Request::Quit));
}
