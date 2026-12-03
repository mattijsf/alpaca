// SPDX-License-Identifier: GPL-3.0-or-later

//! Music sources that hand over HTTP stream addresses: decoded over HTTP, sought with
//! `Range` requests, or played straight through when pre-sought by a server.

#![cfg(feature = "http")]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_player::{Player, Status};
use alpaca_sources::{Answer, MusicSource, Question, Sound, StreamAddress, Track};

/// Builds a valid stereo 16-bit PCM WAV file of `ms` milliseconds at `rate` Hz.
fn wav_bytes(rate: u32, ms: u32) -> Vec<u8> {
    let frames = (u64::from(rate) * u64::from(ms) / 1000) as usize;
    let data_len = (frames * 4) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        let sample = ((i as f32 * 0.05).sin() * 6000.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Minimal local HTTP server that supports `Range: bytes=N-` and records every request.
struct TestHttp {
    base: String,
    ranges: Arc<Mutex<Vec<String>>>,
    headers: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl TestHttp {
    fn start(files: Vec<(&'static str, Vec<u8>)>) -> TestHttp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let headers = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (r_log, h_log, stopping) = (ranges.clone(), headers.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => serve_one(stream, &files, &r_log, &h_log),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        TestHttp {
            base: format!("http://{addr}"),
            ranges,
            headers,
            stop,
        }
    }
}

fn serve_one(
    mut stream: std::net::TcpStream,
    files: &[(&str, Vec<u8>)],
    ranges: &Mutex<Vec<String>>,
    headers: &Mutex<Vec<String>>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let mut range: Option<u64> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        if k.eq_ignore_ascii_case("range") {
            let val = v.trim();
            ranges.lock().unwrap().push(val.to_string());
            range = val
                .strip_prefix("bytes=")
                .and_then(|s| s.split('-').next())
                .and_then(|s| s.parse().ok());
        } else if k.eq_ignore_ascii_case("x-test-token") {
            headers.lock().unwrap().push(v.trim().to_string());
        }
    }
    let Some((_, data)) = files.iter().find(|(p, _)| *p == path) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    if let Some(start) = range {
        let from = (start as usize).min(data.len());
        let slice = &data[from..];
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            data.len().saturating_sub(1),
            data.len(),
            slice.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(slice);
    } else {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            data.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(data);
    }
}

impl Drop for TestHttp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct StreamSource {
    base: String,
    sought: bool,
}

impl MusicSource for StreamSource {
    fn id(&self) -> &'static str {
        "http-test"
    }

    fn name(&self) -> &'static str {
        "HTTP Test"
    }

    fn ask(&self, _question: &Question, _page: u32) -> Result<Answer, String> {
        Ok(Answer::default())
    }

    fn sound(&self, track: &str, _from_ms: i32) -> Result<Sound, String> {
        Ok(Sound::Stream(StreamAddress {
            url: format!("{}/{track}", self.base),
            headers: vec![("X-Test-Token".into(), "ok-42".into())],
            extension: "wav".into(),
            sought: self.sought,
        }))
    }
}

fn until(player: &mut Player, done: impl Fn(&Player) -> bool) {
    let over = Instant::now() + Duration::from_secs(5);
    while !done(player) && Instant::now() < over {
        player.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn track(id: &str, title: &str, ms: i32) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: "Tester".into(),
        length_ms: ms,
        ..Track::default()
    }
}

#[test]
fn plays_http_stream_seeks_with_range_and_handles_rate_change() {
    // 2 seconds at 44.1 kHz (~352 KiB, large enough that seeking to 1.2s triggers a Range request)
    // and 0.3 seconds at 48 kHz to verify mixed sample-rate transition
    let http = TestHttp::start(vec![
        ("/long.wav", wav_bytes(44_100, 2_000)),
        ("/hi.wav", wav_bytes(48_000, 300)),
    ]);
    let mut player = Player::silent();
    player.set_sources(vec![Arc::new(StreamSource {
        base: http.base.clone(),
        sought: false,
    })]);
    player.add_track("http-test", &track("long.wav", "Long", 2_000));
    player.add_track("http-test", &track("hi.wav", "Hi", 300));

    // start in the middle via seek: triggers HTTP Range request and sends custom headers
    player.play_index(0);
    player.seek_to(1_200);
    until(&mut player, |p| p.index() == 1);
    assert_eq!(player.index(), 1);
    assert!(
        !http.ranges.lock().unwrap().is_empty(),
        "seeking far ahead should send an HTTP Range request"
    );
    assert!(
        http.headers.lock().unwrap().iter().any(|h| h == "ok-42"),
        "custom StreamAddress headers must be forwarded"
    );

    // second track at 48 kHz plays cleanly and updates entry sample rate
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.status(), Status::Stopped);
    assert!(player.failure().is_none());
    assert_eq!(player.entries()[1].info.sample_rate, 48_000);
}

#[test]
fn pre_sought_stream_plays_from_start_without_range_requests() {
    let http = TestHttp::start(vec![("/trans.wav", wav_bytes(44_100, 400))]);
    let mut player = Player::silent();
    player.set_sources(vec![Arc::new(StreamSource {
        base: http.base.clone(),
        sought: true,
    })]);
    player.add_track("http-test", &track("trans.wav", "Transcoded", 2_000));
    player.play_index(0);
    player.seek_to(1_000);
    until(&mut player, |p| p.status() == Status::Stopped);
    assert_eq!(player.status(), Status::Stopped);
    assert!(player.failure().is_none());
    assert!(
        http.ranges.lock().unwrap().is_empty(),
        "a pre-sought stream should not issue Range requests"
    );
}
