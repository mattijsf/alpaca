// SPDX-License-Identifier: GPL-3.0-or-later

//! Music sources in the player and the app: a track's sound played as a file's is, and the
//! Play menu and the playlist with a source that is a program. No test makes a sound.

use std::io::Read;
#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

// the app's part has a source that is a script, which only a Unix runs
#[cfg(unix)]
use alpaca_app::{command, App, Menu, Options, Request};
use alpaca_player::{Player, Status};
use alpaca_sources::{Answer, MusicSource, Question, Track};

#[cfg(unix)]
fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

fn track(id: &str, title: &str, ms: i32) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: "Somebody".into(),
        album: "An Album".into(),
        length_ms: ms,
        ..Track::default()
    }
}

/// `seconds` of a quiet tone as a source hands sound over: 16-bit, two channels, 44,100 a
/// second, the low byte first.
fn sound(seconds: f32) -> Vec<u8> {
    let frames = (seconds * 44_100.0) as usize;
    let mut bytes = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let v = ((i as f32 * 0.05).sin() * 8000.0) as i16;
        bytes.extend(v.to_le_bytes());
        bytes.extend(v.to_le_bytes());
    }
    bytes
}

/// A source inside the test: two tracks of half a second.
struct Fake;

impl MusicSource for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn name(&self) -> &'static str {
        "A Fake Source"
    }

    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        match (question, page) {
            // a page each, so the second is asked for
            (Question::Tracks(of), 0) if of.is_empty() => Ok(Answer {
                tracks: vec![track("one", "First", 500)],
                more: true,
                ..Answer::default()
            }),
            (Question::Tracks(of), 1) if of.is_empty() => Ok(Answer {
                tracks: vec![track("two", "Second", 500)],
                ..Answer::default()
            }),
            _ => Err("not asked in this test".into()),
        }
    }

    fn audio(&self, track: &str, from_ms: i32) -> Result<Box<dyn Read + Send>, String> {
        if track == "gone" {
            return Err("no such track".into());
        }
        let all = sound(0.5);
        let from = (from_ms.max(0) as usize * 44_100 / 1000 * 4).min(all.len());
        Ok(Box::new(std::io::Cursor::new(all[from..].to_vec())))
    }
}

/// Lets the player move on until `done` says so, for at most five seconds.
fn until(player: &mut Player, done: impl Fn(&Player) -> bool) {
    let over = Instant::now() + Duration::from_secs(5);
    while !done(player) && Instant::now() < over {
        player.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_sources_track_plays_as_a_file_does() {
    let mut player = Player::silent();
    player.set_sources(vec![Arc::new(Fake)]);
    assert_eq!(player.add_track("fake", &track("one", "First", 500)), 0);
    player.add_track("fake", &track("two", "Second", 500));
    let entry = &player.entries()[0];
    assert_eq!(entry.title, "Somebody - First");
    assert_eq!(
        (entry.info.length_ms, entry.info.sample_rate),
        (500, 44_100)
    );
    player.play_index(0);
    assert_eq!(player.status(), Status::Playing);
    // it goes on to the second track by itself, and stops after it
    until(&mut player, |p| p.index() == 1);
    assert_eq!(player.index(), 1);
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.status(), Status::Stopped);
    // from the middle it has half as far to go
    player.play_index(0);
    player.seek_to(400);
    assert!(player.position_ms() >= 400);
    // dead files go, a source's tracks are not files and stay
    assert_eq!(player.remove_dead(), 0);
    assert_eq!(player.entries().len(), 2);
    // a track whose source is gone, or that the source does not have, just ends
    let mut alone = Player::silent();
    alone.add_track("nobody", &track("one", "First", 500));
    alone.play_index(0);
    until(&mut alone, |p| p.status() == Status::Stopped);
    assert_eq!(alone.status(), Status::Stopped);
}

#[test]
fn a_track_that_cannot_be_played_is_passed_over_and_said_and_three_in_a_row_stop() {
    let with = |ids: &[&str]| {
        let mut player = Player::silent();
        player.set_sources(vec![Arc::new(Fake)]);
        for id in ids {
            let title = if *id == "gone" { "Missing" } else { "There" };
            player.add_track("fake", &track(id, title, 500));
        }
        player.play_index(0);
        player
    };
    // one that cannot be played: the player goes on to the next, and keeps why
    let mut player = with(&["one", "gone", "two"]);
    until(&mut player, |p| p.index() == 2);
    assert_eq!((player.index(), player.status()), (2, Status::Playing));
    let failure = player.failure().expect("the failure is kept");
    assert_eq!(
        (failure.title.as_str(), failure.why.as_str()),
        ("Somebody - Missing", "no such track")
    );
    let said = "Could not play Somebody - Missing: no such track";
    assert_eq!(
        player.trouble(Duration::from_secs(60)).as_deref(),
        Some(said)
    );
    // it is said for a while only
    assert_eq!(player.trouble(Duration::ZERO), None);
    assert!(!player.take_gave_up());
    // two in a row and then one that plays: the player goes on
    let mut player = with(&["gone", "gone", "one", "gone", "gone", "two"]);
    until(&mut player, |p| p.index() == 5);
    assert_eq!((player.index(), player.status()), (5, Status::Playing));
    assert!(!player.take_gave_up());
    // three in a row: it stops there and says so, once
    let mut player = with(&["one", "gone", "gone", "gone", "two"]);
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!((player.index(), player.status()), (3, Status::Stopped));
    assert!(player.take_gave_up());
    assert!(!player.take_gave_up());
    // so a list of nothing but such songs, on repeat, does not go round for ever
    let mut player = with(&["gone"]);
    player.set_repeat(true);
    player.play_index(0);
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.status(), Status::Stopped);
    assert!(player.take_gave_up());
}

/// A source as a program: a shell script that answers from files beside it.
#[cfg(unix)]
fn program(folder: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder.join("tones");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("source.txt"), "name\tTest Tones\nrun\tsource.sh\n").unwrap();
    std::fs::write(
        dir.join("tracks-0.txt"),
        "track\tlow\tLow Tone\tThe Tester\tTones\t500\nmore\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("tracks-1.txt"),
        "track\thigh\tHigh Tone\tThe Tester\tTones\t500\n",
    )
    .unwrap();
    std::fs::write(dir.join("sound.pcm"), sound(0.5)).unwrap();
    let script = "#!/bin/sh\n\
        case \"$1\" in\n\
        describe) printf 'api\\t1\\nname\\tTest Tones\\n' ;;\n\
        ask) cat \"$2-$4.txt\" 2>/dev/null || true ;;\n\
        audio) [ \"$2\" = low ] || [ \"$2\" = high ] || exit 1; cat sound.pcm ;;\n\
        esac\n";
    let file = dir.join("source.sh");
    std::fs::write(&file, script).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn the_play_menu_names_the_sources_and_plays_all_of_one() {
    let config = scratch("app");
    program(&config.join("Sources"));
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources");
    let start = |config: &Path| {
        let mut app = App::with(
            Options::default(),
            &resources,
            (1728, 1000),
            Some(config.to_path_buf()),
            Player::silent(),
        );
        app.start();
        app.step();
        app.step();
        app.take_requests();
        app
    };
    let mut app = start(&config);
    assert_eq!(app.source_names(), ["Test Tones"]);
    let line = format!("C\t{}\t0\t0\tTest Tones\t", command::SOURCE);
    assert!(
        app.menu(Menu::Popup).lines().any(|l| l == line),
        "{}",
        app.menu(Menu::Popup)
    );
    app.command(command::SOURCE);
    assert!(app
        .take_requests()
        .iter()
        .all(|r| !matches!(r, Request::Error(_))));
    {
        let player = app.player.borrow();
        let titles: Vec<&str> = player.entries().iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["The Tester - Low Tone", "The Tester - High Tone"]);
        assert_eq!(player.status(), Status::Playing);
        assert_eq!(player.entries()[0].path, Path::new("source:tones/low"));
    }
    // the next run has the tracks in its playlist again, as the list showed them, with
    // nothing asked of the source
    app.save();
    let next = start(&config);
    let player = next.player.borrow();
    let titles: Vec<&str> = player.entries().iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["The Tester - Low Tone", "The Tester - High Tone"]);
    assert_eq!(player.entries()[1].info.length_ms, 500);
}

/// A source as a plugin: a Python program that stays running and answers frames from the
/// files beside it.
#[cfg(unix)]
fn plugin(folder: &Path) -> PathBuf {
    let dir = folder.join("plugged");
    std::fs::create_dir_all(&dir).unwrap();
    let text = "name\tTest Plugin\nkind\tplugin\napi\t1.1\nrun\tpython3\tplugin.py\n";
    std::fs::write(dir.join("source.txt"), text).unwrap();
    std::fs::write(dir.join("sound.pcm"), sound(0.5)).unwrap();
    let script = r#"
import struct, sys
read, out = sys.stdin.buffer, sys.stdout.buffer
def send(number, verb, payload):
    out.write(struct.pack("<IIB", len(payload) + 5, number, verb) + payload)
    out.flush()
pages = ["track\tlow\tLow Tone\tThe Tester\tTones\t500\nmore\n",
         "track\thigh\tHigh Tone\tThe Tester\tTones\t500\n"]
sound = open("sound.pcm", "rb").read()
streams = {}
while True:
    head = read.read(4)
    if len(head) < 4:
        break
    body = read.read(struct.unpack("<I", head)[0])
    number, verb = struct.unpack("<IB", body[:5])
    words = body[5:].decode().split("\t")
    if verb == 1:
        send(number, 100, b"api\t1.1\nname\tTest Plugin\n")
    elif verb == 2 and words[0] == "tracks" and words[2] == "":
        page = int(words[1])
        send(number, 100, pages[page].encode() if page < 2 else b"")
    elif verb == 3:
        stream = len(streams) + 1
        streams[stream] = [sound[int(words[0]) * 441 // 10 * 4:], 0]
        send(number, 100, str(stream).encode())
    elif verb == 4:
        left, at = streams[int(words[0])]
        most = int(words[1])
        streams[int(words[0])][1] = at + most
        send(number, 100, left[at:at + most])
    elif verb in (5, 9):
        send(number, 100, b"")
    else:
        send(number, 101, b"not in this test")
"#;
    std::fs::write(dir.join("plugin.py"), script).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn a_plugin_is_found_and_played_as_a_program_source_is() {
    if std::process::Command::new("python3")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("python3 is not installed: the plugin is not tried");
        return;
    }
    let config = scratch("app");
    plugin(&config.join("Sources"));
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources");
    let mut app = App::with(
        Options::default(),
        &resources,
        (1728, 1000),
        Some(config.clone()),
        Player::silent(),
    );
    app.start();
    app.step();
    app.step();
    app.take_requests();
    assert_eq!(app.source_names(), ["Test Plugin"]);
    app.command(command::SOURCE);
    assert!(app
        .take_requests()
        .iter()
        .all(|r| !matches!(r, Request::Error(_))));
    let mut player = app.player.borrow_mut();
    let titles: Vec<&str> = player.entries().iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["The Tester - Low Tone", "The Tester - High Tone"]);
    assert_eq!(player.entries()[0].path, Path::new("source:plugged/low"));
    // both play to their end: a track that could not be played would be kept as a failure
    until(&mut player, |p| p.index() == 1);
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.status(), Status::Stopped);
    assert!(
        player.failure().is_none(),
        "{:?}",
        player.failure().map(|f| &f.why)
    );
    assert!(!player.take_gave_up());
}
