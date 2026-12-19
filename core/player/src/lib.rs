// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca's player: the playlist, the transport and the audio behind them.
//!
//! [`Player`] lives on the main thread. A song is decoded on a thread of its own
//! ([`decode`]) into a ring that the output's callback empties ([`output`]). The audio device
//! is not here: the player is handed a way to open one ([`device`]).
//!
//! A player that makes no sound, as the tests use it:
//!
//! ```
//! use std::path::Path;
//!
//! use alpaca_player::{location_kind, LocationKind, Player, Status};
//!
//! let mut player = Player::silent();
//! assert_eq!(player.status(), Status::Stopped);
//! assert!(player.entries().is_empty());
//! player.set_volume(128);
//! assert_eq!(player.volume(), 128);
//!
//! // what the listener opens is told apart by its ending
//! assert_eq!(location_kind(Path::new("a/song.flac")), LocationKind::Audio);
//! assert_eq!(location_kind(Path::new("a/skin.wsz")), LocationKind::Skin);
//! assert_eq!(location_kind(Path::new("a/list.m3u")), LocationKind::List);
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod decode;
pub mod device;
mod entry;
mod heard;
#[cfg(feature = "http")]
mod http_range;
pub mod output;
mod playlist;
pub mod rack;
pub mod rack_api;
mod transport;

pub use entry::{location_kind, Entry, LocationKind, AUDIO_TYPES, LIST_TYPES, SKIN_TYPES};
pub use heard::{spectrum, EQ_PRESETS, SPECTRUM_BANDS, WAVE_SAMPLES};
pub use rack::{BUILTIN_EQ_ID, BUILTIN_EQ_LUA};
pub use transport::{Failure, GIVES_UP_AFTER};

use std::sync::Arc;

use rustfft::{Fft, FftPlanner};

use alpaca_sources::MusicSource;
use decode::Stream;
use output::{Output, Shared};
use rack::Rack;

/// The volume a player starts at, of 255.
const FIRST_VOLUME: i32 = 200;

/// Whether the player plays, is paused or stopped, as [`Player::status`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Nothing plays.
    Stopped,
    /// The song plays.
    Playing,
    /// The song is paused.
    Paused,
}

/// A request the player cannot answer by itself: the app does.
pub const REQUEST_OPEN_FILES: u32 = 1;

/// The song the output has, and where in the file it started.
struct Playing {
    stream: Arc<Stream>,
    start_ms: i32,
    /// The ring's reading end when there is no output to hand it to: the player empties it
    /// itself, as fast as the decoder fills it.
    unheard: Option<rtrb::Consumer<f32>>,
    /// The ring's reading end until the stream's sample rate is known and an output can be
    /// opened for it: at once for a file, after its first bytes for a radio stream.
    waiting: Option<rtrb::Consumer<f32>>,
}

/// The song after the current one, picked and decoded ahead so that it follows with no gap.
struct Next {
    /// Its place in the playlist.
    index: usize,
    /// Its decoder; `None` when its sample rate differs from the output's, so the output is
    /// opened again for it when the current song ends.
    stream: Option<Arc<Stream>>,
    /// Its ring while there is no output to queue it in.
    unheard: Option<rtrb::Consumer<f32>>,
    /// Its ring until its sample rate is known and it can be queued on the same output (or
    /// handed over on transition when its sample rate differs).
    waiting: Option<rtrb::Consumer<f32>>,
}

/// The player.
pub struct Player {
    shared: Arc<Shared>,
    output: Option<Output>,
    playlist: Vec<Entry>,
    index: usize,
    status: Status,
    playing: Option<Playing>,
    /// The song after it, once the current one is decoded to its end.
    next: Option<Next>,
    /// The last song that could not be played, and why.
    failure: Option<Failure>,
    /// How many songs in a row could not be played.
    failures: u32,
    /// Set when the player stopped because of them, until it is asked.
    gave_up: bool,
    /// Where the song stands while nothing is loaded for it: after a stop, or a seek while stopped.
    resume_ms: i32,
    volume: i32,
    pan: i32,
    shuffle: bool,
    /// Set to stop when the song that plays is over, in place of going on to the next.
    stop_after: bool,
    /// The music sources whose tracks the playlist can hold.
    sources: Vec<Arc<dyn MusicSource>>,
    repeat: bool,
    crossfade: bool,
    /// Moves whenever the player's EQ API mutates the built-in EQ DSP.
    eq_version: u64,
    requests: u32,
    fft: Arc<dyn Fft<f32>>,
    /// The entries played since shuffle came on, so that previous goes back through them.
    shuffled: Vec<usize>,
    seed: u32,
    /// How the audio device is opened; `None` for a player that makes no sound, as the
    /// tests' is.
    open: Option<device::Open>,
    /// The effects the audio passes through, including the built-in 10-band equalizer.
    pub rack: Rack,
    /// Up to where the visualizer window has taken the samples heard.
    wave_cursor: usize,
    /// The files of the playlist that are being read on background threads, as they are read.
    reading: Vec<std::sync::mpsc::Receiver<Entry>>,
    /// Set when entries that were not read were, until it is asked.
    filled: bool,
    /// Moves whenever `playlist` or an entry's shown title or length changes.
    playlist_version: u64,
    /// Ratings requested from a skin (`0..=100`), drained by the app to persist asynchronously.
    pending_ratings: Vec<(std::path::PathBuf, u8)>,
}

impl Player {
    /// A player with an empty playlist, stopped, that plays through the device `open` opens.
    pub fn new(open: device::Open) -> Player {
        let mut player = Player::silent();
        player.open = Some(open);
        player
    }

    /// A player that decodes and keeps time but opens no audio output.
    pub fn silent() -> Player {
        let shared = Shared::new();
        // not all the way up at the first start
        shared.volume.set(FIRST_VOLUME as f32 / 255.0);
        Player {
            shared,
            output: None,
            playlist: Vec::new(),
            index: 0,
            status: Status::Stopped,
            playing: None,
            next: None,
            failure: None,
            failures: 0,
            gave_up: false,
            resume_ms: 0,
            volume: FIRST_VOLUME,
            pan: 0,
            shuffle: false,
            stop_after: false,
            sources: Vec::new(),
            repeat: false,
            crossfade: false,
            eq_version: 0,
            requests: 0,
            fft: FftPlanner::new().plan_fft_forward(heard::FFT_SIZE),
            shuffled: Vec::new(),
            seed: 0x2545_f491,
            open: None,
            rack: Rack::default(),
            wave_cursor: 0,
            reading: Vec::new(),
            filled: false,
            playlist_version: 0,
            pending_ratings: Vec::new(),
        }
    }

    /// A number that moves whenever the playlist or any entry's title or length changes, so
    /// the skin engine reads the playlist once per change instead of on every tick.
    pub fn playlist_version(&self) -> u64 {
        self.playlist_version
    }

    /// A number that moves whenever the player's EQ API updates the built-in EQ DSP.
    pub fn eq_version(&self) -> u64 {
        self.eq_version
    }

    pub(crate) fn playlist_changed(&mut self) {
        self.playlist_version = self.playlist_version.wrapping_add(1);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}
