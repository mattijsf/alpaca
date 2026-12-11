// SPDX-License-Identifier: GPL-3.0-or-later

//! The app from its start to the next run: the command line, the first start, what is kept and
//! put back, what the system opens, the listener's own plug-ins. No test opens a window or
//! makes a sound.

mod common;

use std::path::{Path, PathBuf};

use alpaca_app::{command, App, Ask, Options, Request, Run};
use alpaca_player::Player;

use common::*;

#[test]
fn the_command_line_is_read_the_same_everywhere() {
    let options = Options::parse(&args(
        "Some.wsz a.mp3 https://radio.example/stream --zoom 2 --volume 0 --effect tone --effect width \
         -NSDocumentRevisionsDebugMode YES --click 10,20 --click 30,40 --bench 5 --show-vis --key-window 5 b.flac",
    ));
    // files are kept from the root, so the next run finds them from another folder
    let here = |name: &str| std::env::current_dir().unwrap().join(name);
    assert_eq!(options.skin, Some(here("Some.wsz")));
    let songs = [
        here("a.mp3"),
        PathBuf::from("https://radio.example/stream"),
        here("b.flac"),
    ];
    assert_eq!(
        options.songs,
        songs.map(|song| song.to_string_lossy().into_owned())
    );
    assert_eq!((options.zoom, options.volume), (Some(2), Some(0)));
    assert_eq!(options.effects, ["tone", "width"]);
    assert_eq!(options.clicks, ["10,20", "30,40"]);
    assert_eq!(options.bench.as_deref(), Some("5"));
    assert_eq!(options.key_window.as_deref(), Some("5"));
    assert!(options.show_vis && !options.hidden);
    assert_eq!(options.dump, None);
}

#[test]
fn a_first_start_wears_the_default_skin_and_tells_the_shell() {
    let config = scratch("first");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(config),
        Player::silent(),
    );
    assert!(app.skin().is_none());
    app.start();
    assert_eq!(app.skin_name(), "walkit-classic.wsz");
    assert_eq!(app.take_requests(), [Request::Skin, Request::Menu]);
    app.step();
    assert_eq!(
        app.skin().unwrap().windows().len(),
        3,
        "main, equalizer and playlist"
    );
    assert_eq!(main_corner(&mut app), (120, 80));
    assert_eq!((app.zoom(), app.on_top(), app.opacity()), (1, false, 100));
}

#[test]
fn what_andamp_kept_comes_back_in_alpaca() {
    let home = scratch("old-name");
    let old = home.join("Andamp");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(
        old.join("settings.txt"),
        "skin\t/Applications/Andamp.app/Contents/Resources/skins/AndAmp Light.wsz\nzoom\t2\n",
    )
    .unwrap();
    let app = start("", &home.join("Alpaca"));
    assert_eq!(
        app.skin_name(),
        "walkit-classic.wsz",
        "a skin the app no longer comes with gives way to the default"
    );
    assert_eq!(app.zoom(), 2);
    assert!(!old.exists(), "the folder moved");
}

#[test]
fn a_skin_that_breaks_the_engine_does_nothing_more() {
    let mut app = start("", &scratch("broken"));
    assert_eq!(app.guarded(1, |_| 2), 2, "no panic: the answer");
    let before = app.frames();
    let answer = app.guarded(7, |app| {
        app.skin().unwrap().move_windows(10, 10);
        panic!("the engine stopped here");
    });
    assert_eq!(answer, 7, "a panic: the fallback");
    assert!(app.skin().unwrap().broken);
    assert_eq!(app.step(), 0, "a broken skin is not run");
    assert_eq!(app.frames(), before, "and its windows stay where they were");
}

#[test]
fn the_next_run_starts_from_what_this_one_left() {
    let dir = scratch("kept");
    let (a, b) = (song(&dir, "a.wav"), song(&dir, "b.wav"));
    let mut app = start("", &dir);
    app.command(command::SKIN + 1);
    app.step();
    app.skin().unwrap().move_windows(300, 200);
    app.step();
    let corner = main_corner(&mut app);
    app.command(command::DOUBLE_SIZE);
    app.command(command::ON_TOP);
    app.command(command::OPACITY + 2);
    app.picked(Ask::AddSongs, &[a, b]);
    app.player.borrow_mut().select(1);
    app.player.borrow_mut().set_volume(77);
    app.step();
    app.save();
    let summary = app.summary();
    drop(app);

    let mut again = start("", &dir);
    assert_eq!(again.skin_name(), "walkit-modern.wal");
    assert_eq!(
        (again.zoom(), again.on_top(), again.opacity()),
        (2, true, 80)
    );
    assert_eq!(main_corner(&mut again), corner);
    assert_eq!(again.player.borrow().entries().len(), 2);
    assert_eq!(again.player.borrow().index(), 1);
    assert_eq!(again.player.borrow().volume(), 77);
    assert_eq!(again.summary(), summary);

    // a run that only measures starts from nothing and leaves nothing
    let mut bench = start("--bench 5", &dir);
    assert_eq!(bench.skin_name(), "walkit-classic.wsz");
    assert_eq!(
        (bench.zoom(), bench.player.borrow().entries().len()),
        (1, 0)
    );
    bench.command(command::SKIN + 1);
    bench.save();
    assert_eq!(start("", &dir).skin_name(), "walkit-modern.wal");
}

#[test]
fn a_kept_playlist_comes_back_without_its_files_being_opened() {
    let dir = scratch("kept-unread");
    let tagged_song = tagged(&dir, "tagged.mp3", ("Band", "Record", 1, "Tune"));
    let tagged_song = tagged_song.to_string_lossy().into_owned();
    let (plain, gone) = (song(&dir, "plain.wav"), song(&dir, "gone.wav"));
    let mut app = start("", &dir);
    app.picked(
        Ask::AddSongs,
        &[tagged_song.clone(), plain.clone(), gone.clone()],
    );
    wait_read(&mut app);
    let shown = titles(&app);
    assert_eq!(shown, ["Band - Tune", "plain", "gone"]);
    app.save();
    drop(app);

    // the files change and one goes before the next run: what the list showed comes back
    tagged(&dir, "tagged.mp3", ("Other", "Record", 1, "Song"));
    std::fs::remove_file(&gone).unwrap();
    let again = start("", &dir);
    assert_eq!(titles(&again), shown, "nothing was opened");
    {
        let player = again.player.borrow();
        let entries = player.entries();
        assert!(entries.iter().all(|e| !e.read));
        assert_eq!(entries[1].info.length_ms, 1000);
        assert!(!player.reading(), "nothing to read on a thread");
    }
    // a file is read when it plays, and when what it is is asked
    assert!(again.file_info(0).unwrap().starts_with("Other - Song"));
    assert_eq!(titles(&again)[0], "Other - Song");

    // a list kept before the titles were: its files are read on a thread
    let settings = dir.join("settings.txt");
    let text = std::fs::read_to_string(&settings).unwrap();
    let older: String = text
        .lines()
        .filter(|line| !line.starts_with("songs.shown\t"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(older.len() < text.len());
    drop(again);
    std::fs::write(&settings, older).unwrap();
    let mut older = start("", &dir);
    assert_eq!(titles(&older).len(), 3);
    let began = std::time::Instant::now();
    while titles(&older) != ["Other - Song", "plain", "gone"] {
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(2));
        older.step();
    }
    assert!(
        !older.player.borrow().entries()[2].read,
        "not there: as it was"
    );
}

#[test]
fn what_the_system_opens_before_the_start_waits_for_it() {
    let dir = scratch("waiting");
    let a = song(&dir, "a.wav");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(dir),
        Player::silent(),
    );
    app.open(&[a]);
    assert_eq!(app.player.borrow().entries().len(), 0);
    app.start();
    assert_eq!(app.next_due_ms(), 0);
    app.step();
    assert_eq!(
        app.player.borrow().entries().len(),
        0,
        "the skin shows before the songs are read"
    );
    assert_eq!(app.next_due_ms(), 0);
    app.step();
    assert_eq!(app.player.borrow().entries().len(), 1);
    assert_eq!(app.player.borrow().status(), alpaca_player::Status::Playing);
    app.command(command::STOP);
}

#[test]
fn the_listeners_own_plugins_are_kept_and_can_go() {
    let dir = scratch("plugins");
    let mut app = start("", &dir);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plugins/gain.lua");
    let index = app.add_plugin(&file).expect("the plug-in loads");
    assert!(app.is_own(index));
    assert!(
        !app.is_own(0),
        "one that comes with the app is not the listener's"
    );
    let id = app.player.borrow().rack.effects()[index]
        .plugin
        .info
        .id
        .clone();
    let kept = dir.join("Plugins").join(format!("{id}.lua"));
    assert!(kept.exists());
    assert!(app
        .add_plugin(&resources().join("skins/walkit-classic.wsz"))
        .is_err());
    app.player.borrow_mut().rack.set_on(index, true);
    app.save();
    drop(app);

    // left on: loaded at the start, and on again
    let mut again = start("", &dir);
    let index = again
        .player
        .borrow()
        .rack
        .effects()
        .iter()
        .position(|e| e.plugin.info.id == id)
        .expect("still there");
    assert!(again.player.borrow().rack.effects()[index].on);
    assert!(again.is_own(index));
    again.remove_plugin(0);
    assert_eq!(
        again.player.borrow().rack.effects().len(),
        index + 1,
        "only the listener's own can go"
    );
    again.remove_plugin(index);
    assert!(!kept.exists());
}

#[test]
fn a_measured_stretch_is_printed_as_shares_and_rates() {
    let mut app = App::with(
        Options::parse(&args("--bench 10")),
        &resources(),
        (1280, 800),
        Some(scratch("bench")),
        Player::silent(),
    );
    app.start();
    app.step();
    let from = app.cost(1.0, 0.5);
    let to = app.cost(1.2, 0.6);
    let run = Run {
        memory_bytes: 26 << 20,
        first_window_ms: 120.4,
        start_ms: 31.6,
    };
    let line = app.bench_line(from, to, 10.0, run);
    assert_eq!(
        line,
        "walkit-classic.wsz zoom 1, 10 s: 3.0% of a core (2.0% own code, 1.0% system); \
         0.0 steps/s, 0.0 windows drawn/s; engine 0.00 ms/s, drawing 0.00 ms/s (0 us a window); \
         memory 26 MB; 0 songs, 0 underruns; first window 120 ms after the start, of which \
         the skin, the playlist and the first drawing took 32 ms"
    );
}

#[test]
fn the_apps_icon_comes_with_it() {
    let icon = alpaca_app::icon(&resources()).expect("the icon among what comes with the app");
    assert_eq!((icon.width, icon.height), (128, 128));
    assert_eq!(icon.rgba.len(), 128 * 128 * 4);
    let alpha = |x: usize, y: usize| icon.rgba[(y * 128 + x) * 4 + 3];
    assert_eq!(alpha(64, 64), 255, "solid in the middle");
    assert_eq!(alpha(0, 0), 0, "clear in the corner");
    assert_eq!(alpaca_app::icon(std::path::Path::new("/nowhere")), None);
}
