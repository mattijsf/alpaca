// SPDX-License-Identifier: GPL-3.0-or-later

//! The player on files made here: what it reads of a file, that a song plays to its end and the
//! next one starts, and what the equalizer and the spectrum make of a tone. No test opens the
//! audio output, so none makes a sound.

use std::f32::consts::PI;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use alpaca_player::rack::Rack;
use alpaca_player::{spectrum, Entry, Player, Status};
use rustfft::FftPlanner;

/// Writes `seconds` of a `hz` tone as a 16-bit stereo WAV file and gives its path.
fn tone_file(name: &str, hz: f32, seconds: f32, sample_rate: u32) -> PathBuf {
    let frames = (seconds * sample_rate as f32) as u32;
    let mut bytes = Vec::new();
    let data_len = frames * 4;
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(2u16.to_le_bytes()); // stereo
    bytes.extend(sample_rate.to_le_bytes());
    bytes.extend((sample_rate * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    for i in 0..frames {
        let v = (2.0 * PI * hz * i as f32 / sample_rate as f32).sin() * 0.5;
        let s = (v * 32767.0) as i16;
        bytes.extend(s.to_le_bytes());
        bytes.extend(s.to_le_bytes());
    }
    // not emptied: a test may make several files
    let dir = alpaca_scratch::place("sound");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Polls `player` until `done` says so, for at most five seconds.
fn wait(player: &mut Player, done: impl Fn(&Player) -> bool) {
    let began = Instant::now();
    while !done(player) {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the player did not get there"
        );
        std::thread::sleep(Duration::from_millis(2));
        player.poll();
    }
}

#[test]
fn a_file_is_read_for_what_it_is() {
    let path = tone_file("probe.wav", 440.0, 1.5, 44100);
    let mut player = Player::silent();
    assert_eq!(player.add(&path), Ok(0));
    let entry = &player.entries()[0];
    assert_eq!(entry.title, "probe");
    assert_eq!(entry.info.length_ms, 1500);
    assert_eq!(entry.info.sample_rate, 44100);
    assert_eq!(entry.info.channels, 2);
    assert_eq!(entry.info.bitrate_kbps, 1411);
    assert!(player
        .add(std::path::Path::new("/nonexistent/song.mp3"))
        .is_err());
}

#[test]
fn a_song_plays_to_its_end_and_the_next_one_starts() {
    let first = tone_file("first.wav", 440.0, 0.5, 44100);
    let second = tone_file("second.wav", 880.0, 0.25, 48000);
    let mut player = Player::silent();
    player.add(&first).unwrap();
    player.add(&second).unwrap();
    assert_eq!(player.status(), Status::Stopped);
    player.play();
    assert_eq!(player.status(), Status::Playing);
    assert_eq!(player.index(), 0);
    wait(&mut player, |p| p.index() == 1);
    assert_eq!(
        player.status(),
        Status::Playing,
        "the second song follows the first"
    );
    // the list ends: the player stops at its top
    wait(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.index(), 0);
    assert_eq!(player.position_ms(), 0);
}

#[test]
fn a_file_not_read_is_read_as_it_plays_and_one_not_there_is_passed_over() {
    let kept = tone_file("unread.wav", 440.0, 0.5, 48000);
    let after = tone_file("after.wav", 880.0, 0.25, 44100);
    let gone = kept.with_file_name("gone.wav");
    let mut player = Player::silent();
    // as a kept list puts them back: what the list showed, nothing opened
    player.add_entry(Entry::unread(&gone, "gone", 1000));
    player.add_entry(Entry::unread(&kept, "as it was kept", 0));
    player.add(&after).unwrap();
    assert!(!player.entries()[1].read);
    assert_eq!(player.entries()[1].info.sample_rate, 0);
    player.play();
    // the file that is not there is passed over, as one that broke off, and the list
    // plays on to its end
    wait(&mut player, |p| p.status() == Status::Stopped);
    assert!(player.failure().is_some_and(|f| f.title == "gone"));
    let entry = &player.entries()[1];
    assert!(entry.read);
    assert_eq!(
        entry.title, "unread",
        "the file's own title, once it is read"
    );
    assert_eq!(entry.info.sample_rate, 48000);
    assert_eq!(entry.info.length_ms, 500);
    assert!(player.take_filled() && !player.take_filled());
}

#[test]
fn files_not_read_are_read_on_a_thread() {
    let path = tone_file("later.wav", 440.0, 0.25, 44100);
    let gone = path.with_file_name("not-there.wav");
    let mut player = Player::silent();
    for _ in 0..2 {
        player.add_entry(Entry::unread(&path, "later", 0));
    }
    player.add_entry(Entry::unread(&gone, "not-there", 0));
    assert!(!player.take_filled());
    player.read_later(vec![path.clone(), gone.clone(), path.clone()]);
    assert!(player.reading());
    let mut filled = false;
    let began = Instant::now();
    while player.reading() || !filled {
        filled |= player.take_filled();
        assert!(began.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
    let entries = player.entries();
    assert!(entries[0].read && entries[1].read, "both rows of the file");
    assert_eq!(entries[0].info.length_ms, 250);
    assert!(
        !entries[2].read,
        "a file that cannot be read stays as it was"
    );
    assert_eq!(entries[2].title, "not-there");
}

#[test]
fn the_position_follows_what_was_played_and_a_seek_starts_from_there() {
    let path = tone_file("seek.wav", 440.0, 2.0, 44100);
    let mut player = Player::silent();
    player.add(&path).unwrap();
    player.play();
    player.pause();
    assert_eq!(player.status(), Status::Paused);
    player.seek_to(1500);
    assert_eq!(
        player.status(),
        Status::Paused,
        "a seek while paused stays paused"
    );
    assert_eq!(player.position_ms(), 1500);
    player.pause();
    wait(&mut player, |p| p.status() == Status::Stopped);
    // stopped: a seek is kept for the next play
    player.seek_to(1900);
    assert_eq!(player.position_ms(), 1900);
    player.play();
    wait(&mut player, |p| p.status() == Status::Stopped);
}

#[test]
fn a_tone_shows_in_its_own_band_of_the_spectrum() {
    let fft = FftPlanner::new().plan_fft_forward(1024);
    let tone = |hz: f32| -> Vec<f32> {
        (0..1024)
            .map(|i| (2.0 * PI * hz * i as f32 / 44100.0).sin())
            .collect()
    };
    let low = spectrum(&tone(200.0), 44100, &*fft);
    let high = spectrum(&tone(5000.0), 44100, &*fft);
    assert_eq!(low.len(), 75);
    let peak = |bands: &[f32]| {
        bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap()
    };
    assert!(
        peak(&low) < peak(&high),
        "a higher tone peaks further right"
    );
    assert!(
        low[peak(&low)] > 0.9,
        "a full-scale tone fills its band: {}",
        low[peak(&low)]
    );
    assert!(high[peak(&high)] > 0.9);
    assert!(
        low[70] < 0.2,
        "a low tone leaves the top bands empty: {}",
        low[70]
    );
    let silence = spectrum(&vec![0.0; 1024], 44100, &*fft);
    assert!(silence.iter().all(|b| *b == 0.0));
}

#[test]
fn the_equalizer_lifts_its_band_and_leaves_the_others() {
    /// How loud `hz` comes out of the built-in 10-band EQ DSP, against going in.
    fn gain_db(bands: [i32; 10], preamp: i32, hz: f32) -> f32 {
        let mut player = Player::silent();
        player.set_eq_enabled(true);
        player.set_eq_preamp(preamp);
        for (band, value) in bands.into_iter().enumerate() {
            player.set_eq_band(band, value);
        }
        let mut voice = player.rack.connect(44100);
        let mut samples: Vec<f32> = (0..44100)
            .flat_map(|i| {
                let v = (2.0 * PI * hz * i as f32 / 44100.0).sin() * 0.1;
                [v, v]
            })
            .collect();
        voice.run(&mut samples);
        // the second half, after smoothing and the filter settled
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        20.0 * (rms(&samples[44100..]) / (0.1 / 2f32.sqrt())).log10()
    }
    let mut bands = [128; 10];
    bands[4] = 255; // 1 kHz all the way up
    let at_band = gain_db(bands, 128, 1000.0);
    assert!((at_band - 12.0).abs() < 0.5, "12 dB at the band: {at_band}");
    let far = gain_db(bands, 128, 60.0);
    assert!(far.abs() < 0.5, "nothing far from it: {far}");
    let flat = gain_db([128; 10], 128, 1000.0);
    assert!(flat.abs() < 0.01, "flat is flat: {flat}");
    let preamp = gain_db([128; 10], 0, 1000.0);
    assert!(
        (preamp + 12.0).abs() < 0.2,
        "the preamp all the way down takes 12 dB: {preamp}"
    );
    // Also verify Rack::ensure_builtin_eq is idempotent.
    let mut rack = Rack::default();
    let idx = rack.ensure_builtin_eq();
    assert_eq!(rack.ensure_builtin_eq(), idx);
}

#[test]
fn rows_are_removed_cropped_and_sorted_around_the_song_playing() {
    let mut player = Player::silent();
    for name in ["d.wav", "b.wav", "a.wav", "c.wav"] {
        player.add(&tone_file(name, 440.0, 5.0, 44100)).unwrap();
    }
    let titles = |p: &Player| {
        p.entries()
            .iter()
            .map(|e| e.title.clone())
            .collect::<Vec<_>>()
    };
    player.play_index(2);
    assert_eq!(titles(&player)[player.index()], "a");
    // a row before the song goes: the song stays current and keeps playing
    player.remove(&[0]);
    assert_eq!(titles(&player), ["b", "a", "c"]);
    assert_eq!((player.index(), player.status()), (1, Status::Playing));
    player.sort_by_title();
    assert_eq!(titles(&player), ["a", "b", "c"]);
    assert_eq!((player.index(), player.status()), (0, Status::Playing));
    // the song itself goes: the player stops
    player.crop(&[1, 2]);
    assert_eq!(titles(&player), ["b", "c"]);
    assert_eq!(player.status(), Status::Stopped);
    assert!(player.index() < 2);
}

#[test]
fn a_list_is_saved_and_read_back() {
    let mut player = Player::silent();
    let first = tone_file("one.wav", 440.0, 1.0, 44100);
    let second = tone_file("two.wav", 440.0, 2.0, 44100);
    player.add(&first).unwrap();
    player.add(&second).unwrap();
    let list = first.with_file_name("list.m3u8");
    player.save_list(&list).unwrap();
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(text.starts_with("#EXTM3U\n#EXTINF:1,one\n"), "{text}");
    let mut other = Player::silent();
    assert_eq!(other.add_list(&list), Ok(2));
    assert_eq!(other.entries()[1].title, "two");
    // a .pls, with names beside the list
    let pls = first.with_file_name("list.pls");
    std::fs::write(
        &pls,
        "[playlist]\nFile1=one.wav\nTitle1=One\nFile2=missing.wav\nNumberOfEntries=2\n",
    )
    .unwrap();
    let mut third = Player::silent();
    assert_eq!(third.add_list(&pls), Ok(1));
    let over = Instant::now() + Duration::from_secs(5);
    while third.reading() && Instant::now() < over {
        third.take_filled();
        std::thread::sleep(Duration::from_millis(5));
    }
    third.take_filled();
    assert!(third.entries()[0].read);
    assert_eq!(third.entries()[0].info.length_ms, 1000);
}

#[test]
fn add_location_reads_off_main_thread_and_keeps_overlapping_batches() {
    let first = tone_file("async-a.wav", 440.0, 1.0, 44100);
    let second = tone_file("async-b.wav", 660.0, 2.0, 44100);
    let mut player = Player::silent();
    assert_eq!(player.add_location(&first), 1);
    assert!(!player.entries()[0].read);
    // a second batch while the first may still be running does not drop the first
    assert_eq!(player.add_location(&second), 1);
    assert!(!player.entries()[1].read);
    let over = Instant::now() + Duration::from_secs(5);
    while player.reading() && Instant::now() < over {
        player.take_filled();
        std::thread::sleep(Duration::from_millis(5));
    }
    player.take_filled();
    assert!(player.entries().iter().all(|e| e.read));
    assert_eq!(player.entries()[0].info.length_ms, 1000);
    assert_eq!(player.entries()[1].info.length_ms, 2000);
}

/// `audio` as a radio stream sends it: after every `every` bytes a block with the song's title.
fn with_titles(audio: &[u8], every: usize, title: &str) -> Vec<u8> {
    let mut text = format!("StreamTitle='{title}';").into_bytes();
    text.resize(text.len().div_ceil(16) * 16, 0);
    let mut out = Vec::new();
    for chunk in audio.chunks(every) {
        out.extend(chunk);
        if chunk.len() == every {
            out.push((text.len() / 16) as u8);
            out.extend(&text);
        }
    }
    out
}

#[test]
fn a_radio_streams_titles_are_taken_out_of_its_audio() {
    use alpaca_player::decode::IcyReader;
    use std::io::Read;
    let audio: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let sent = with_titles(&audio, 64, "Artist - Song");
    let mut reader = IcyReader::new(&sent[..], 64, None);
    let mut heard = Vec::new();
    reader.read_to_end(&mut heard).unwrap();
    assert_eq!(heard, audio, "what is left is the audio, byte for byte");
    assert_eq!(reader.title(), "Artist - Song");
}

#[test]
fn a_radio_stream_plays_and_says_what_it_is() {
    use std::io::{Read, Write};
    let wav = std::fs::read(tone_file("radio.wav", 440.0, 1.0, 48000)).unwrap();
    let body = with_titles(&wav, 8192, "Artist - Song");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0u8; 2048];
        let _ = socket.read(&mut request);
        let asked = String::from_utf8_lossy(&request).to_lowercase();
        let head = "HTTP/1.0 200 OK\r\nContent-Type: audio/wav\r\nicy-name: Test FM\r\nicy-br: 128\r\nicy-metaint: 8192\r\n\r\n";
        let _ = socket.write_all(head.as_bytes());
        let _ = socket.write_all(&body);
        asked.contains("icy-metadata: 1")
    });
    let mut player = Player::silent();
    let url = format!("http://{address}/stream");
    assert_eq!(player.add(std::path::Path::new(&url)), Ok(0));
    assert_eq!(
        player.entries()[0].title,
        url,
        "before it plays a stream is known by its address"
    );
    player.play();
    assert_eq!(player.status(), Status::Playing);
    wait(&mut player, |p| {
        p.entries()[0].title.contains("Artist - Song")
    });
    let entry = &player.entries()[0];
    assert_eq!(entry.title, "Artist - Song (Test FM)");
    assert_eq!(
        (
            entry.info.sample_rate,
            entry.info.channels,
            entry.info.bitrate_kbps
        ),
        (48000, 2, 128)
    );
    // a stream has no other place to seek to: asking changes nothing
    player.seek_to(500);
    assert_eq!(player.entries()[0].title, "Artist - Song (Test FM)");
    // the server hangs up: the stream is over, and the list with it
    wait(&mut player, |p| p.status() == Status::Stopped);
    assert!(
        server.join().unwrap(),
        "the stream was asked for with its titles"
    );
    // an address nothing answers at stops the player and does not hang it
    let mut player = Player::silent();
    player
        .add(std::path::Path::new("http://127.0.0.1:1/none"))
        .unwrap();
    player.play();
    wait(&mut player, |p| p.status() == Status::Stopped);
}

#[test]
fn a_list_just_put_there_starts_with_any_song_when_shuffle_is_on() {
    let mut player = Player::silent();
    for name in ["s1.wav", "s2.wav", "s3.wav", "s4.wav", "s5.wav"] {
        player.add(&tone_file(name, 440.0, 0.2, 44100)).unwrap();
    }
    // in the list's order it is the first, whatever the number
    player.play_from_start(123_456_000);
    assert_eq!((player.index(), player.status()), (0, Status::Playing));
    // with shuffle on the number picks: numbers as a clock gives them, a thousand
    // apart, start every song of the five
    player.set_shuffle(true);
    let mut starts = std::collections::BTreeSet::new();
    for tick in 0..40_u64 {
        player.play_from_start(1_700_000_000_000_000_000 + tick * 1000);
        assert_eq!(player.status(), Status::Playing);
        starts.insert(player.index());
    }
    assert_eq!(starts.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    // the same number, the same song; and a list of one has one song to start with
    player.play_from_start(7);
    let first = player.index();
    player.play_from_start(7);
    assert_eq!(player.index(), first);
    player.crop(&[2]);
    player.play_from_start(99);
    assert_eq!(player.index(), 0);
    // another list has none of the songs shuffle went through: the one before the
    // first played of it is the one before it in the list
    for _ in 0..3 {
        player.add(&tone_file("s1.wav", 440.0, 0.2, 44100)).unwrap();
        player.next();
    }
    player.clear();
    for name in ["s1.wav", "s2.wav", "s3.wav", "s4.wav", "s5.wav", "s6.wav"] {
        player.add(&tone_file(name, 440.0, 0.2, 44100)).unwrap();
    }
    // the last of six: the list before had four songs to go through
    player.play_index(5);
    player.previous();
    assert_eq!(player.index(), 4);
}

#[test]
fn playlist_version_moves_on_every_list_change() {
    let mut player = Player::silent();
    let v0 = player.playlist_version();
    player.set_volume(100);
    player.set_shuffle(true);
    assert_eq!(player.playlist_version(), v0);

    player.add(&tone_file("v1.wav", 440.0, 0.2, 44100)).unwrap();
    let v1 = player.playlist_version();
    assert!(v1 > v0);

    player.add(&tone_file("v2.wav", 440.0, 0.2, 44100)).unwrap();
    let v2 = player.playlist_version();
    assert!(v2 > v1);

    player.reverse();
    let v3 = player.playlist_version();
    assert!(v3 > v2);

    player.remove(&[0]);
    let v4 = player.playlist_version();
    assert!(v4 > v3);

    player.clear();
    let v5 = player.playlist_version();
    assert!(v5 > v4);
    // clearing an already empty playlist leaves the version alone
    player.clear();
    assert_eq!(player.playlist_version(), v5);
}
