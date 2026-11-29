// SPDX-License-Identifier: GPL-3.0-or-later

//! Music sources: what a source's lines say, a track's sound played as a file's is, a source
//! that is a program of its own, and the app's Play menu and playlist with one. No test makes
//! a sound.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_core::app::{command, App, Menu, Options, Request};
use alpaca_core::player::{Player, Status};
use alpaca_core::sources::{
    address, parts, Answer, Group, MusicSource, ProgramSource, Question, Track,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alpaca-sources-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn track(id: &str, title: &str, ms: i32) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: "Somebody".into(),
        album: "An Album".into(),
        length_ms: ms,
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
fn a_sources_lines_are_read_into_tracks_and_groups() {
    let answer = Answer::read(
        "track\tt1\tA Song\tAn Artist\tAn Album\t183000\r\n\
         track\tt2\tNo More Known\n\
         group\tg1\tAn Album\tAn Artist\n\
         something\telse\n\
         track\ttoo-short\n\
         more\n",
    );
    assert_eq!(
        answer.tracks,
        [
            Track {
                id: "t1".into(),
                title: "A Song".into(),
                artist: "An Artist".into(),
                album: "An Album".into(),
                length_ms: 183_000,
            },
            Track {
                id: "t2".into(),
                title: "No More Known".into(),
                ..Track::default()
            },
        ]
    );
    assert_eq!(
        answer.groups,
        [Group {
            id: "g1".into(),
            name: "An Album".into(),
            detail: "An Artist".into(),
        }]
    );
    assert!(answer.more);
    // a track's place in the playlist names its source and itself
    let place = address("fake", "albums/1/track 2");
    assert_eq!(place, Path::new("source:fake/albums/1/track 2"));
    assert_eq!(
        parts(&place),
        Some(("fake".into(), "albums/1/track 2".into()))
    );
    assert_eq!(parts(Path::new("/music/a.mp3")), None);
    assert_eq!(parts(Path::new("https://radio.example/stream")), None);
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
fn a_program_is_a_source() {
    let folder = scratch("program");
    let dir = program(&folder);
    let source = ProgramSource::open(&dir).expect("a folder with source.txt is a source");
    assert_eq!((source.id(), source.name()), ("tones", "Test Tones"));
    let first = source.ask(&Question::Tracks(String::new()), 0).unwrap();
    assert_eq!(first.tracks.len(), 1);
    assert_eq!(first.tracks[0].title, "Low Tone");
    assert!(first.more);
    let second = source.ask(&Question::Tracks(String::new()), 1).unwrap();
    assert!(!second.more && second.tracks[0].id == "high");
    // nothing there is an empty page
    assert_eq!(source.ask(&Question::Albums, 0).unwrap(), Answer::default());
    // the sound is what the program writes
    let mut heard = Vec::new();
    source
        .audio("low", 0)
        .unwrap()
        .read_to_end(&mut heard)
        .unwrap();
    assert_eq!(heard, sound(0.5));
    // a folder without the file is no source, nor one that says no way to run it
    assert!(ProgramSource::open(&folder).is_none());
    std::fs::write(dir.join("source.txt"), "name\tNo Program\n").unwrap();
    assert!(ProgramSource::open(&dir).is_none());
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
