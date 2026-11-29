// SPDX-License-Identifier: GPL-3.0-or-later

//! The song as a system shows it outside the app's windows (Control Center and the lock
//! screen on a Mac, the media overlay on Windows, a desktop's media controls on Linux), and
//! the keys such a place sends back: the keyboard's and the headphones' play, pause, next
//! and previous.

use std::time::Instant;

use alpaca_player::Status;

use super::{command, App};

/// How far the place in the song may be from where the system counts it to be before the
/// system is told again, in milliseconds: further off is a seek.
const DRIFT_MS: i32 = 1500;

/// The song that plays, as a system shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    /// Its title: the tag where the file has one, else what the playlist shows.
    pub title: String,
    /// Its artist, empty when the file names none.
    pub artist: String,
    /// Its album, empty when the file names none.
    pub album: String,
    /// Its length in milliseconds; 0 for a stream.
    pub length_ms: i32,
    /// The place in it, in milliseconds.
    pub position_ms: i32,
    /// Whether it plays; paused otherwise.
    pub playing: bool,
}

/// A key for the player from outside the app's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    /// Play.
    Play,
    /// Pause, when a song plays.
    Pause,
    /// The one key for both: play when nothing plays, else pause or go on.
    PlayPause,
    /// Stop.
    Stop,
    /// The next song.
    Next,
    /// The previous song.
    Previous,
    /// To a place in the song, in milliseconds.
    Seek(i32),
    /// On in the song by this many milliseconds, or back by them when below zero.
    SeekBy(i32),
    /// End the app, which a desktop's media controls can ask for.
    Quit,
}

/// What the system was last told, and when.
#[derive(Debug, Clone, Copy)]
pub(super) struct Told {
    index: usize,
    status: Status,
    count: usize,
    position_ms: i32,
    at: Instant,
}

impl App {
    /// What the system is to show of the song, when that changed since the last call:
    /// another song, the transport, or the place in the song after a seek. `Some(None)`
    /// says nothing plays. A shell asks after every step; most often nothing changed.
    pub fn now_playing_change(&mut self) -> Option<Option<NowPlaying>> {
        let player = self.player.borrow();
        let (index, status, count) = (player.index(), player.status(), player.entries().len());
        let position_ms = player.position_ms();
        if let Some(told) = self.told {
            // the system counts the time on by itself while the song plays
            let counted = match told.status {
                Status::Playing => told.position_ms + told.at.elapsed().as_millis() as i32,
                _ => told.position_ms,
            };
            let same = (told.index, told.status, told.count) == (index, status, count);
            let in_place = status == Status::Stopped || (position_ms - counted).abs() <= DRIFT_MS;
            if same && in_place {
                return None;
            }
        }
        self.told = Some(Told {
            index,
            status,
            count,
            position_ms,
            at: Instant::now(),
        });
        let entry = player.entry().filter(|_| status != Status::Stopped);
        Some(entry.map(|entry| {
            let tag = |name: &str| entry.info.tags.get(name).cloned();
            NowPlaying {
                title: tag("title").unwrap_or_else(|| entry.title.clone()),
                artist: tag("artist").unwrap_or_default(),
                album: tag("album").unwrap_or_default(),
                length_ms: entry.info.length_ms.max(0),
                position_ms,
                playing: status == Status::Playing,
            }
        }))
    }

    /// Does what a key for the player from outside the app's windows asks.
    pub fn media_key(&mut self, key: MediaKey) {
        let status = self.player.borrow().status();
        match key {
            MediaKey::Play => self.command(command::PLAY),
            MediaKey::Pause if status == Status::Playing => self.command(command::PAUSE),
            MediaKey::Pause => {}
            MediaKey::PlayPause if status == Status::Stopped => self.command(command::PLAY),
            MediaKey::PlayPause => self.command(command::PAUSE),
            MediaKey::Stop => self.command(command::STOP),
            MediaKey::Next => self.command(command::NEXT),
            MediaKey::Previous => self.command(command::PREVIOUS),
            MediaKey::Seek(ms) => self.player.borrow_mut().seek_to(ms),
            MediaKey::SeekBy(ms) => {
                let mut player = self.player.borrow_mut();
                let to = player.position_ms().saturating_add(ms).max(0);
                player.seek_to(to);
            }
            MediaKey::Quit => self.command(command::QUIT),
        }
    }
}
