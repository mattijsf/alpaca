// SPDX-License-Identifier: GPL-3.0-or-later

//! The transport: loading a song, playing, pausing, stopping, moving on to the next, seeking.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::decode::{self, Stream};
use crate::output::{Output, Source};
use alpaca_sources::{self as sources, MusicSource};

use crate::entry::Entry;
use crate::{Next, Player, Playing, Status};

/// How many songs in a row may fail before the player stops: a playlist of songs that
/// cannot be played is not run through to its end.
pub const GIVES_UP_AFTER: u32 = 3;

/// A song that could not be played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The song's title, as the playlist has it.
    pub title: String,
    /// Why: the words of what read it, a source's own among them.
    pub why: String,
    /// When it broke off.
    pub at: Instant,
}

impl Failure {
    /// The failure in a line for the listener.
    pub fn says(&self) -> String {
        format!("Could not play {}: {}", self.title, self.why)
    }
}

impl Player {
    /// Whether it plays, is paused or is stopped.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Where the song is, in milliseconds.
    pub fn position_ms(&self) -> i32 {
        match &self.playing {
            Some(p) => {
                let frames = p.stream.frames_played.load(Ordering::Relaxed);
                let rate = u64::from(p.stream.sample_rate.load(Ordering::Relaxed).max(1));
                let at = p.start_ms + (frames * 1000 / rate) as i32;
                match self.length_ms() {
                    0 => at,
                    length => at.min(length),
                }
            }
            None => self.resume_ms,
        }
    }

    /// The current song's length in milliseconds; 0 when it is not known, as for a radio stream.
    pub fn length_ms(&self) -> i32 {
        self.entry().map_or(0, |e| e.info.length_ms)
    }

    /// Loads the current entry from `start_ms` and hands it to the output, playing or held.
    pub(crate) fn load(&mut self, start_ms: i32, play: bool) {
        self.unload();
        let Some(entry) = self.entry() else {
            self.status = Status::Stopped;
            return;
        };
        // a radio stream says its sample rate once its first bytes are read, a file not read
        // yet once it is opened, and a source track once its sound opens
        let rate = if decode::is_url(&entry.path)
            || !entry.read
            || sources::parts(&entry.path).is_some()
        {
            0
        } else {
            entry.info.sample_rate.max(8000)
        };
        let (stream, ring) = self.begin(entry, start_ms, rate);
        self.playing = Some(Playing {
            stream,
            start_ms,
            unheard: None,
            waiting: Some(ring),
        });
        self.resume_ms = start_ms;
        self.status = if play {
            Status::Playing
        } else {
            Status::Paused
        };
        self.attach();
    }

    /// Hands the loaded song to an output for its sample rate, once that is known.
    pub(crate) fn attach(&mut self) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        let rate = playing.stream.sample_rate.load(Ordering::Acquire);
        if rate == 0 || playing.waiting.is_none() {
            return;
        }
        let Some(ring) = playing.waiting.take() else {
            return;
        };
        if let Some(open) = self.open {
            // the unit takes one sample rate: a song at another gets a unit of its own
            if self.output.as_ref().is_some_and(|o| o.sample_rate != rate) {
                self.output = None;
            }
            if self.output.is_none() {
                // the effects are built for the song's sample rate with the unit
                let rack = self.rack.connect(rate);
                match Output::new(rate, self.shared.clone(), rack, open) {
                    Ok(output) => self.output = Some(output),
                    Err(message) => eprintln!("alpaca: {message}"),
                }
            }
        }
        match &mut self.output {
            Some(output) => output.play(Source {
                stream: playing.stream.clone(),
                ring,
                follows: false,
            }),
            None => playing.unheard = Some(ring),
        }
        self.run(self.status == Status::Playing);
    }

    /// Lets the output run or holds it.
    pub(crate) fn run(&mut self, play: bool) {
        self.shared.playing.store(play, Ordering::Relaxed);
        if let Some(output) = &mut self.output {
            if play {
                output.start();
            } else {
                output.stop();
            }
        }
        self.status = if play {
            Status::Playing
        } else {
            Status::Paused
        };
    }

    /// Lets go of the song loaded: its decoder stops, and the next one's.
    pub(crate) fn unload(&mut self) {
        if let Some(p) = self.playing.take() {
            p.stream.cancel.store(true, Ordering::Release);
        }
        self.forget_next();
        self.shared.tap.clear();
    }

    /// The music sources whose tracks the playlist can hold are `sources` now.
    pub fn set_sources(&mut self, sources: Vec<Arc<dyn MusicSource>>) {
        self.sources = sources;
    }

    /// The music sources, as last set.
    pub fn sources(&self) -> &[Arc<dyn MusicSource>] {
        &self.sources
    }

    /// Adds a track of the source `source` to the end of the playlist; its place.
    pub fn add_track(&mut self, source: &str, track: &sources::Track) -> usize {
        self.forget_next();
        let address = sources::address(source, &track.id);
        self.playlist.push(Entry::of_source(
            &address,
            &track.title,
            &track.artist,
            track.length_ms,
        ));
        self.playlist_changed();
        self.playlist.len() - 1
    }

    /// Puts an entry made elsewhere at the end of the playlist: a source's track as it was
    /// kept between runs.
    pub fn add_entry(&mut self, entry: Entry) {
        self.forget_next();
        self.playlist.push(entry);
        self.playlist_changed();
    }

    /// Starts reading `entry` from `start_ms`: a file or a stream decoded at `rate`, or a
    /// source's track (plain samples or an HTTP stream address).
    pub(crate) fn begin(
        &self,
        entry: &Entry,
        start_ms: i32,
        rate: u32,
    ) -> (Arc<Stream>, rtrb::Consumer<f32>) {
        let Some((id, track)) = sources::parts(&entry.path) else {
            // An HTTP URL with a known duration (e.g. a LAN Connect range stream) uses the
            // seekable HTTP Range decoder so initial handoff position and seeking work.
            if decode::is_url(&entry.path) && entry.info.length_ms > 0 {
                let url = entry.path.to_string_lossy().into_owned();
                let extension = entry
                    .path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let open: decode::SourceOpener = Box::new(move || {
                    Ok(alpaca_sources::Sound::Stream(
                        alpaca_sources::StreamAddress {
                            url,
                            headers: Vec::new(),
                            extension,
                            sought: false,
                        },
                    ))
                });
                return decode::spawn_source(open, start_ms, entry.title.clone());
            }
            return decode::spawn(entry.path.clone(), start_ms, rate);
        };
        let source = self.sources.iter().find(|s| s.id() == id).cloned();
        let open: decode::SourceOpener = Box::new(move || match source {
            Some(source) => source.sound(&track, start_ms),
            None => Err(format!("the source {id} is not there")),
        });
        decode::spawn_source(open, start_ms, entry.title.clone())
    }

    /// Whether the player stops when the song that plays is over.
    pub fn stop_after_current(&self) -> bool {
        self.stop_after
    }

    /// Stops when the song that plays is over, in place of going on to the next, or not.
    /// It holds for that one song.
    pub fn set_stop_after_current(&mut self, on: bool) {
        self.stop_after = on;
        if on {
            self.forget_next();
        }
    }

    /// Lets go of the song picked to follow: the playlist or its order changed.
    pub(crate) fn forget_next(&mut self) {
        if let Some(stream) = self.next.take().and_then(|n| n.stream) {
            stream.cancel.store(true, Ordering::Release);
        }
    }

    /// Picks the song after the current one once the current one is decoded to its end, and
    /// starts decoding it, so that the output goes on to it with no gap. A song at another
    /// sample rate is only picked: the output is opened for it when it comes.
    pub(crate) fn decode_ahead(&mut self) {
        let Some(playing) = &self.playing else {
            return;
        };
        let ready = self.status == Status::Playing
            && !self.stop_after
            && self.next.is_none()
            && playing.waiting.is_none()
            && playing.stream.decoded_all.load(Ordering::Acquire)
            && !playing.stream.ended.load(Ordering::Acquire)
            && self.entry().is_some_and(|e| !decode::is_url(&e.path));
        if !ready {
            return;
        }
        let rate = playing.stream.sample_rate.load(Ordering::Acquire);
        let Some(index) = self.following() else {
            return;
        };
        let entry = &self.playlist[index];
        if sources::parts(&entry.path).is_some() {
            // a source track's rate is known once it opens; attach_next queues it on the
            // same output when its rate matches, or go_on_to reopens the output otherwise
            let (stream, ring) = self.begin(entry, 0, 0);
            self.next = Some(Next {
                index,
                stream: Some(stream),
                unheard: None,
                waiting: Some(ring),
            });
            return;
        }
        let same_rate =
            !decode::is_url(&entry.path) && entry.read && entry.info.sample_rate.max(8000) == rate;
        if !same_rate {
            self.next = Some(Next {
                index,
                stream: None,
                unheard: None,
                waiting: None,
            });
            return;
        }
        let (stream, ring) = self.begin(entry, 0, rate);
        let unheard = match &mut self.output {
            Some(output) => {
                output.play(Source {
                    stream: stream.clone(),
                    ring,
                    follows: true,
                });
                None
            }
            None => Some(ring),
        };
        self.next = Some(Next {
            index,
            stream: Some(stream),
            unheard,
            waiting: None,
        });
    }

    /// Queues a pre-opened next source track onto the current output once its sample rate
    /// is known and matches the playing song's.
    fn attach_next(&mut self) {
        let Some(playing_rate) = self
            .playing
            .as_ref()
            .map(|p| p.stream.sample_rate.load(Ordering::Acquire))
            .filter(|&r| r > 0)
        else {
            return;
        };
        let Some(next) = &mut self.next else {
            return;
        };
        let Some(stream) = &next.stream else {
            return;
        };
        if next.waiting.is_none() {
            return;
        }
        let next_rate = stream.sample_rate.load(Ordering::Acquire);
        if next_rate == 0 || next_rate != playing_rate {
            return;
        }
        let Some(ring) = next.waiting.take() else {
            return;
        };
        match &mut self.output {
            Some(output) => output.play(Source {
                stream: stream.clone(),
                ring,
                follows: true,
            }),
            None => next.unheard = Some(ring),
        }
    }

    /// The current song ended: the one picked ahead takes over, already playing when it was
    /// decoded ahead; else it is loaded now.
    pub(crate) fn go_on_to(&mut self, next: Next) {
        if self.shuffle {
            self.shuffled.push(self.index);
        }
        self.index = next.index;
        self.resume_ms = 0;
        match next.stream {
            Some(stream) => {
                self.playing = Some(Playing {
                    stream,
                    start_ms: 0,
                    unheard: next.unheard,
                    waiting: next.waiting,
                });
                self.attach();
            }
            None => self.load(0, true),
        }
    }

    /// Plays the current entry: from its start, or on from where it was paused.
    pub fn play(&mut self) {
        match self.status {
            Status::Paused if self.playing.is_some() => self.run(true),
            Status::Playing => self.load(0, true),
            _ => {
                let from = std::mem::take(&mut self.resume_ms);
                self.load(from, true);
            }
        }
    }

    /// Pauses, or goes on when paused.
    pub fn pause(&mut self) {
        match self.status {
            Status::Playing => self.run(false),
            Status::Paused => self.play(),
            Status::Stopped => {}
        }
    }

    /// Stops; the current entry stays current.
    pub fn stop(&mut self) {
        self.unload();
        self.shared.playing.store(false, Ordering::Relaxed);
        if let Some(output) = &mut self.output {
            output.stop();
            output.collect();
        }
        self.status = Status::Stopped;
        self.resume_ms = 0;
    }

    /// Makes entry `index` current and plays it.
    pub fn play_index(&mut self, index: usize) {
        self.play_index_at(index, 0);
    }

    /// Makes entry `index` current and starts playing it from `start_ms` milliseconds.
    pub fn play_index_at(&mut self, index: usize, start_ms: i32) {
        if index < self.playlist.len() {
            self.index = index;
            self.load(start_ms.max(0), true);
        }
    }

    /// Stirs `number` into what picks the songs with shuffle on, so that they are not
    /// the same ones in the same order at every run: any number does, as the clock's.
    pub fn stir(&mut self, number: u64) {
        self.stirred(number);
    }

    /// Stirs `number` in, and gives it with every bit of it mixed through the others: a
    /// clock's last digits are often the same.
    fn stirred(&mut self, number: u64) -> u64 {
        let mut mixed = number.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        // never 0, where the generator would stay
        self.seed = (self.seed ^ (mixed >> 32) as u32).max(1);
        mixed
    }

    /// Plays the list as one just put there, with no entry of it asked for: from its
    /// first entry, or with shuffle on from any. `pick` picks which, and is stirred into
    /// what picks the songs after it ([`Player::stir`]).
    pub fn play_from_start(&mut self, pick: u64) {
        let mixed = self.stirred(pick);
        let n = self.playlist.len() as u64;
        let first = if self.shuffle && n > 1 { mixed % n } else { 0 };
        self.play_index(first as usize);
    }

    /// Makes entry `index` current without playing it, when nothing plays.
    pub fn select(&mut self, index: usize) {
        if index < self.playlist.len() && self.status == Status::Stopped {
            self.index = index;
            self.resume_ms = 0;
        }
    }

    /// The entry after this one: the next in the list, or any other with shuffle on. `None`
    /// at the end of the list with repeat off.
    pub(crate) fn following(&mut self) -> Option<usize> {
        let n = self.playlist.len();
        if n == 0 {
            return None;
        }
        if self.shuffle && n > 1 {
            // a small generator is enough to pick a song
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let step = 1 + self.seed as usize % (n - 1);
            return Some((self.index + step) % n);
        }
        match self.index + 1 {
            next if next < n => Some(next),
            _ if self.repeat => Some(0),
            _ => None,
        }
    }

    /// Goes to the next entry, by the order shuffle and repeat give.
    pub fn next(&mut self) {
        let was = self.status;
        if let Some(next) = self
            .following()
            .or((!self.playlist.is_empty()).then_some(0))
        {
            if self.shuffle {
                self.shuffled.push(self.index);
            }
            self.index = next;
            self.resume_ms = 0;
            match was {
                Status::Stopped => self.unload(),
                _ => self.load(0, was == Status::Playing),
            }
        }
    }

    /// Goes to the entry before.
    pub fn previous(&mut self) {
        let was = self.status;
        let n = self.playlist.len();
        if n == 0 {
            return;
        }
        self.index = match self.shuffled.pop() {
            Some(before) if self.shuffle && before < n => before,
            _ => (self.index + n - 1) % n,
        };
        self.resume_ms = 0;
        match was {
            Status::Stopped => self.unload(),
            _ => self.load(0, was == Status::Playing),
        }
    }

    /// Moves the current song to `ms` milliseconds.
    pub fn seek_to(&mut self, ms: i32) {
        // a live radio stream (URL with no known length) has no other place to go to
        if self
            .entry()
            .is_some_and(|e| decode::is_url(&e.path) && e.info.length_ms <= 0)
        {
            return;
        }
        let length = self.length_ms();
        let ms = if length > 0 {
            ms.clamp(0, length)
        } else if self.entry().is_some_and(|e| !e.read) {
            ms.max(0)
        } else {
            0
        };
        match self.status {
            Status::Stopped => self.resume_ms = ms,
            status => self.load(ms, status == Status::Playing),
        }
    }

    /// Moves on when the song has ended. Called before the skin reads the player.
    pub fn poll(&mut self) {
        if let Some(output) = &mut self.output {
            output.collect();
        }
        self.rack.collect();
        self.attach();
        self.attach_next();
        // after the output was opened: what a stream said of itself comes with its rate
        self.hear_news();
        // a stream that ended before it said what it is could not be opened
        let failed = self.playing.as_ref().is_some_and(|p| {
            p.waiting.is_some()
                && p.stream.decoded_all.load(Ordering::Acquire)
                && p.stream.sample_rate.load(Ordering::Acquire) == 0
        });
        if failed {
            // a file that could not be opened is passed over, as one that broke off
            let file = self.entry().is_some_and(|e| !decode::is_url(&e.path));
            match (&mut self.playing, self.status) {
                (Some(playing), Status::Playing) if file => {
                    playing.waiting = None;
                    playing.stream.ended.store(true, Ordering::Release);
                }
                _ => {
                    self.note_end();
                    self.stop();
                }
            }
        }
        // with no output the player takes what the decoder made, and the song is over when
        // the decoder is done and the ring is empty
        if let (Status::Playing, Some(p)) = (self.status, &mut self.playing) {
            if let Some(ring) = &mut p.unheard {
                let done = p.stream.decoded_all.load(Ordering::Acquire);
                let mut taken = 0;
                while let Ok(chunk) = ring.read_chunk(ring.slots()) {
                    if chunk.is_empty() {
                        break;
                    }
                    taken += chunk.len();
                    chunk.commit_all();
                }
                p.stream
                    .frames_played
                    .fetch_add((taken / 2) as u64, Ordering::Relaxed);
                if done && ring.is_empty() {
                    p.stream.ended.store(true, Ordering::Release);
                }
            }
        }
        let ended = self.status == Status::Playing
            && self
                .playing
                .as_ref()
                .is_some_and(|p| p.stream.ended.load(Ordering::Acquire));
        if !ended {
            self.decode_ahead();
            return;
        }
        // songs that cannot be played are passed over, but not a whole playlist of them:
        // after a few in a row the player stops and says so
        if self.note_end() && self.failures >= GIVES_UP_AFTER {
            self.failures = 0;
            self.gave_up = true;
            self.stop();
            return;
        }
        // asked to stop after this song: it is the next one that waits, not playing
        if std::mem::take(&mut self.stop_after) {
            let next = self.following();
            self.stop();
            if let Some(next) = next {
                self.index = next;
            }
            return;
        }
        if let Some(next) = self.next.take() {
            self.go_on_to(next);
        } else if let Some(next) = self.following() {
            if self.shuffle {
                self.shuffled.push(self.index);
            }
            self.index = next;
            self.load(0, true);
        } else {
            self.stop();
            self.index = 0;
        }
    }

    /// Looks whether the song that played broke off, and keeps why. True when it did.
    fn note_end(&mut self) -> bool {
        let stream = self.playing.as_ref().map(|playing| &playing.stream);
        let news = stream.and_then(|stream| stream.news.lock().ok());
        let why = news.and_then(|mut news| news.failed.take());
        let Some(why) = why else {
            self.failures = 0;
            return false;
        };
        let title = self.entry().map(|entry| entry.title.clone());
        self.failures += 1;
        self.failure = Some(Failure {
            title: title.unwrap_or_default(),
            why,
            at: Instant::now(),
        });
        true
    }

    /// The last song that could not be played, and why: a file that could not be read, a
    /// track a source could not give, a station that could not be reached.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// What there is to tell the listener of a song that could not be played less than
    /// `within` ago; `None` when none was.
    pub fn trouble(&self, within: Duration) -> Option<String> {
        let failure = self.failure.as_ref()?;
        (failure.at.elapsed() < within).then(|| failure.says())
    }

    /// Whether the player stopped because [`GIVES_UP_AFTER`] songs in a row could not be
    /// played, since this was last asked.
    pub fn take_gave_up(&mut self) -> bool {
        std::mem::take(&mut self.gave_up)
    }

    /// Takes over what a radio stream said of itself: its format, the station and the song.
    pub(crate) fn hear_news(&mut self) {
        let Some(playing) = &self.playing else {
            return;
        };
        let Ok(mut news) = playing.stream.news.lock() else {
            return;
        };
        let (info, station, title) = (news.info.take(), news.station.take(), news.title.take());
        drop(news);
        let changed = info.is_some() || station.is_some() || title.is_some();
        let Some(entry) = self.playlist.get_mut(self.index) else {
            return;
        };
        if let Some(mut info) = info {
            if !entry.read && !decode::is_url(&entry.path) {
                entry.title = Entry::title_of(&entry.path, &info);
                entry.read = true;
                self.filled = true;
            }
            if sources::parts(&entry.path).is_some()
                && info.length_ms == 0
                && entry.info.length_ms > 0
            {
                info.length_ms = entry.info.length_ms;
            }
            entry.info = info;
        }
        if let Some(station) = station {
            entry.info.tags.insert("album".into(), station.clone());
            entry.title = station;
        }
        if let Some(title) = title {
            // the song, with the station after it when there is one
            entry.title = match entry.info.tags.get("album") {
                Some(station) => format!("{title} ({station})"),
                None => title.clone(),
            };
            entry.info.tags.insert("title".into(), title);
        }
        if changed {
            self.playlist_changed();
        }
    }
}
