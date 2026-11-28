// SPDX-License-Identifier: GPL-3.0-or-later

//! The player: the playlist, the transport and the audio behind them.
//!
//! [`Player`] lives on the main thread. A song is decoded on a thread of its own
//! ([`decode`]) into a ring that the output's callback empties ([`output`]). The skin reads and
//! drives the player through [`SkinPlayer`], which is walkit's `Player` over the same object,
//! so the app's menus and the skin's buttons act on one player, and a skin can be changed
//! while a song plays.

pub mod decode;
pub mod device;
pub mod output;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
/// Whether the player plays, is paused or stopped, as [`Player::status`] says.
pub use walkit::player::Status;
use walkit::player::Track;

use crate::dsp::rack::Rack;
use crate::sources::{self, MusicSource};
use decode::{FileInfo, Stream};
use output::{Output, Shared, Source};

/// How many samples the spectrum is worked out from.
const FFT_SIZE: usize = 1024;
/// How many bands a skin's visualizer gets, as Winamp hands them out.
const SPECTRUM_BANDS: usize = 75;
/// The lowest and highest frequency the bands cover, in Hz.
const SPECTRUM_RANGE: (f32, f32) = (40.0, 16000.0);
/// How far below full scale a band still shows, in dB.
const SPECTRUM_FLOOR_DB: f32 = 66.0;
/// How many samples of the wave a skin's oscilloscope gets.
const WAVE_SAMPLES: usize = 576;

/// The equalizer's seventeen factory presets: a name, the preamp and the ten bands, on
/// Winamp's slider scale of 0..63 with 32 in the middle. The same table as Alpaca on Android,
/// which has it from webamp's reading of Winamp's preset file.
pub const EQ_PRESETS: [(&str, i32, [i32; 10]); 17] = [
    ("Classical", 32, [32, 32, 32, 32, 32, 32, 19, 19, 19, 15]),
    ("Club", 32, [32, 32, 37, 41, 41, 41, 37, 32, 32, 32]),
    ("Dance", 32, [47, 43, 35, 31, 31, 21, 19, 19, 31, 31]),
    (
        "Laptop speakers/headphones",
        32,
        [39, 49, 40, 25, 27, 34, 39, 47, 52, 55],
    ),
    ("Large hall", 32, [48, 48, 41, 41, 32, 23, 23, 23, 32, 32]),
    ("Party", 32, [43, 43, 32, 32, 32, 32, 32, 32, 43, 43]),
    ("Pop", 32, [28, 39, 43, 44, 40, 29, 27, 27, 28, 28]),
    ("Reggae", 32, [32, 32, 30, 21, 32, 42, 42, 32, 32, 32]),
    ("Rock", 32, [44, 39, 22, 18, 25, 38, 46, 49, 49, 49]),
    ("Soft", 32, [39, 34, 29, 27, 29, 38, 45, 47, 49, 51]),
    ("Ska", 32, [27, 23, 24, 30, 38, 41, 46, 47, 49, 47]),
    ("Full Bass", 32, [47, 47, 47, 41, 34, 24, 17, 14, 13, 13]),
    ("Soft Rock", 32, [38, 38, 35, 30, 24, 22, 25, 30, 36, 46]),
    ("Full Treble", 32, [15, 15, 15, 24, 36, 49, 57, 57, 57, 59]),
    (
        "Full Bass & Treble",
        32,
        [43, 41, 32, 19, 23, 34, 45, 49, 51, 51],
    ),
    ("Live", 32, [23, 32, 38, 40, 41, 41, 38, 36, 36, 35]),
    ("Techno", 32, [44, 41, 32, 22, 23, 32, 44, 47, 47, 46]),
];

/// The file name endings of the audio files a folder is searched for.
pub(crate) const AUDIO_TYPES: [&str; 13] = [
    "mp3", "m4a", "m4b", "mp4", "aac", "flac", "ogg", "oga", "wav", "wave", "aif", "aiff", "caf",
];
/// The file name endings of a playlist file, and of a skin.
pub(crate) const LIST_TYPES: [&str; 3] = ["m3u", "m3u8", "pls"];
pub(crate) const SKIN_TYPES: [&str; 3] = ["wsz", "wal", "zip"];

/// What a file or an address the listener opens is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationKind {
    /// A song, a folder of songs or a radio stream: for the playlist.
    Audio,
    /// A skin: to wear.
    Skin,
    /// A playlist file: its songs are for the playlist.
    List,
}

/// What `location` is, by its name.
pub fn location_kind(location: &Path) -> LocationKind {
    let ending = location
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if decode::is_url(location) {
        LocationKind::Audio
    } else if SKIN_TYPES.contains(&ending.as_str()) {
        LocationKind::Skin
    } else if LIST_TYPES.contains(&ending.as_str()) {
        LocationKind::List
    } else {
        LocationKind::Audio
    }
}

/// The volume a player starts at, of 255.
const FIRST_VOLUME: i32 = 200;

/// A request the player cannot answer by itself: the app does.
pub const REQUEST_OPEN_FILES: u32 = 1;

/// One entry of the playlist.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The file, or the address of a radio stream.
    pub path: PathBuf,
    /// The title shown: "artist - title" from the tags, else the file's name.
    pub title: String,
    /// What the file is: its length, its format, its tags.
    pub info: FileInfo,
}

impl Entry {
    /// A track of a music source, at its place `address` in the playlist, with what the
    /// source says of it: its title, with the artist before it when it names one, and its
    /// length. Its sound comes as plain samples at the sources' rate.
    pub fn of_source(address: &Path, title: &str, artist: &str, length_ms: i32) -> Entry {
        let title = if artist.is_empty() {
            title.to_string()
        } else {
            format!("{artist} - {title}")
        };
        Entry {
            path: address.to_path_buf(),
            title,
            info: FileInfo {
                length_ms,
                sample_rate: sources::SAMPLE_RATE,
                channels: 2,
                bitrate_kbps: 1411,
                tags: BTreeMap::new(),
                codec: "PCM".into(),
            },
        }
    }

    /// Reads the file at `path`: what it is and what it is called. A radio stream's address is
    /// taken as it is: what the stream is shows when it plays.
    pub fn read(path: &Path) -> Result<Entry, String> {
        if decode::is_url(path) {
            return Ok(Entry {
                path: path.to_path_buf(),
                title: path.to_string_lossy().into_owned(),
                info: FileInfo::default(),
            });
        }
        let info = decode::probe(path)?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = match (info.tags.get("artist"), info.tags.get("title")) {
            (Some(artist), Some(title)) => format!("{artist} - {title}"),
            (None, Some(title)) => title.clone(),
            _ => name,
        };
        Ok(Entry {
            path: path.to_path_buf(),
            title,
            info,
        })
    }
}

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
    eq_bands: [i32; 10],
    eq_preamp: i32,
    eq_on: bool,
    requests: u32,
    fft: Arc<dyn Fft<f32>>,
    /// The entries played since shuffle came on, so that previous goes back through them.
    shuffled: Vec<usize>,
    seed: u32,
    /// Whether the output may make sound: tests leave it shut.
    audible: bool,
    /// The effects the audio passes through after the equalizer.
    pub rack: Rack,
    /// Up to where the visualizer window has taken the samples heard.
    wave_cursor: usize,
}

impl Default for Player {
    fn default() -> Self {
        Player::new()
    }
}

impl Player {
    /// A player with an empty playlist, stopped.
    pub fn new() -> Player {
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
            resume_ms: 0,
            volume: FIRST_VOLUME,
            pan: 0,
            shuffle: false,
            stop_after: false,
            sources: Vec::new(),
            repeat: false,
            crossfade: false,
            eq_bands: [128; 10],
            eq_preamp: 128,
            eq_on: false,
            requests: 0,
            fft: FftPlanner::new().plan_fft_forward(FFT_SIZE),
            shuffled: Vec::new(),
            seed: 0x2545_f491,
            audible: true,
            rack: Rack::default(),
            wave_cursor: 0,
        }
    }

    /// A player that decodes and keeps time but opens no audio output.
    pub fn silent() -> Player {
        let mut player = Player::new();
        player.audible = false;
        player
    }

    // the playlist

    /// Adds the file at `path` to the end of the playlist; its place, or what is wrong with it.
    pub fn add(&mut self, path: &Path) -> Result<usize, String> {
        self.playlist.push(Entry::read(path)?);
        Ok(self.playlist.len() - 1)
    }

    /// Adds whatever `location` is to the end of the playlist: a song, a radio stream by its
    /// address, the songs a playlist file names, or the songs of a folder and the folders
    /// under it, by name. Gives how many entries joined.
    pub fn add_location(&mut self, location: &Path) -> usize {
        if decode::is_url(location) {
            return usize::from(self.add(location).is_ok());
        }
        if location.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(location)
                .map(|entries| entries.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            inside.sort_by_key(|path| path.to_string_lossy().to_lowercase());
            return inside
                .iter()
                .filter(|path| {
                    let hidden = path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
                    !hidden
                        && (path.is_dir()
                            || ending.is_some_and(|e| AUDIO_TYPES.contains(&e.as_str())))
                })
                .map(|path| self.add_location(path))
                .sum();
        }
        match location_kind(location) {
            LocationKind::List => self.add_list(location).unwrap_or(0),
            _ => usize::from(self.add(location).is_ok()),
        }
    }

    /// Answers one of Winamp's keys, by its name: `z` previous, `x` play, `c` or `space`
    /// pause, `v` stop, `b` next, `up` and `down` for the volume, `left` and `right` for five
    /// seconds back and on. False for any other key.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "z" => self.previous(),
            "x" => self.play(),
            "c" | "space" => self.pause(),
            "v" => self.stop(),
            "b" => self.next(),
            "up" => self.set_volume(self.volume + 5),
            "down" => self.set_volume(self.volume - 5),
            "left" => self.seek_to(self.position_ms().saturating_sub(5000)),
            "right" => self.seek_to(self.position_ms().saturating_add(5000)),
            _ => return false,
        }
        true
    }

    /// Empties the playlist and stops.
    pub fn clear(&mut self) {
        self.stop();
        self.playlist.clear();
        self.index = 0;
    }

    /// The playlist, in order.
    pub fn entries(&self) -> &[Entry] {
        &self.playlist
    }

    /// Takes the entries at `rows` out of the playlist. The song playing goes on when it stays;
    /// when it goes, the player stops.
    pub fn remove(&mut self, rows: &[usize]) {
        self.keep(|row| !rows.contains(&row));
    }

    /// Keeps only the entries at `rows`.
    pub fn crop(&mut self, rows: &[usize]) {
        self.keep(|row| rows.contains(&row));
    }

    /// Keeps the entries `keep` says to, by their place in the list.
    fn keep(&mut self, keep: impl Fn(usize) -> bool) {
        self.forget_next();
        let current_stays = keep(self.index);
        if !current_stays {
            self.stop();
        }
        // the current entry's new place: as many kept entries as lie before it
        let before = (0..self.index.min(self.playlist.len()))
            .filter(|row| keep(*row))
            .count();
        let mut row = 0;
        self.playlist.retain(|_| {
            row += 1;
            keep(row - 1)
        });
        self.index = if current_stays {
            before
        } else {
            before.min(self.playlist.len().saturating_sub(1))
        };
        self.shuffled.clear();
    }

    /// Puts the playlist in the order `arrange` gives it; the current entry stays current, and
    /// the song playing goes on. `arrange` gets each entry with the place it had.
    fn rearrange(&mut self, arrange: impl FnOnce(&mut Vec<(usize, Entry)>)) {
        self.forget_next();
        let mut list: Vec<(usize, Entry)> = std::mem::take(&mut self.playlist)
            .into_iter()
            .enumerate()
            .collect();
        arrange(&mut list);
        if let Some(at) = list.iter().position(|(row, _)| *row == self.index) {
            self.index = at;
        }
        self.playlist = list.into_iter().map(|(_, entry)| entry).collect();
        self.shuffled.clear();
    }

    /// Sorts the playlist by title; the song playing goes on.
    pub fn sort_by_title(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| (e.title.to_lowercase(), e.path.clone()));
        });
    }

    /// Sorts the playlist by the files' names, without their folders.
    pub fn sort_by_filename(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| {
                let name = e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase());
                (name.unwrap_or_default(), e.path.clone())
            });
        });
    }

    /// Sorts the playlist by the files' whole paths.
    pub fn sort_by_path(&mut self) {
        self.rearrange(|list| {
            list.sort_by_cached_key(|(_, e)| e.path.to_string_lossy().to_lowercase());
        });
    }

    /// Turns the playlist round: the last entry first.
    pub fn reverse(&mut self) {
        self.rearrange(|list| list.reverse());
    }

    /// Puts the playlist in an order `seed` picks: the same seed, the same order.
    pub fn randomize(&mut self, seed: u64) {
        // an xorshift generator
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        self.rearrange(|list| {
            // each place from the end takes one of those up to it
            for at in (1..list.len()).rev() {
                list.swap(at, (next() % (at as u64 + 1)) as usize);
            }
        });
    }

    /// Takes out the entries whose file is no longer there; a radio stream stays. Gives how
    /// many went.
    pub fn remove_dead(&mut self) -> usize {
        let dead: Vec<usize> = self
            .playlist
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !decode::is_url(&e.path) && sources::parts(&e.path).is_none() && !e.path.exists()
            })
            .map(|(row, _)| row)
            .collect();
        self.remove(&dead);
        dead.len()
    }

    /// Takes out every entry that names a file an earlier entry names. Gives how many went.
    pub fn remove_duplicates(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let again: Vec<usize> = self
            .playlist
            .iter()
            .enumerate()
            .filter(|(_, e)| !seen.insert(e.path.clone()))
            .map(|(row, _)| row)
            .collect();
        self.remove(&again);
        again.len()
    }

    /// Reads the files at `rows` again: their tags, length and title as they are now.
    pub fn reread(&mut self, rows: &[usize]) {
        self.forget_next();
        for &row in rows {
            let Some(path) = self.playlist.get(row).map(|e| e.path.clone()) else {
                continue;
            };
            if let Ok(entry) = Entry::read(&path) {
                self.playlist[row] = entry;
            }
        }
    }

    /// Whether the next song is picked at random.
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Picks the next song at random, or in the list's order.
    pub fn set_shuffle(&mut self, on: bool) {
        self.forget_next();
        self.shuffle = on;
        self.shuffled.clear();
    }

    /// Whether the list starts over after its last song.
    pub fn repeat(&self) -> bool {
        self.repeat
    }

    /// Starts the list over after its last song, or stops there.
    pub fn set_repeat(&mut self, on: bool) {
        self.forget_next();
        self.repeat = on;
    }

    /// Adds the songs a playlist file names (`.m3u`, `.m3u8` or `.pls`); how many joined.
    pub fn add_list(&mut self, list: &Path) -> Result<usize, String> {
        let text = std::fs::read(list).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&text);
        let folder = list.parent().unwrap_or(Path::new("."));
        let mut added = 0;
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            // a .pls names its files as File1=..., an .m3u one to a line, with # for comments
            let name = match line.split_once('=') {
                Some((key, value)) if key.to_ascii_lowercase().starts_with("file") => value.trim(),
                _ if line.is_empty() || line.starts_with('#') || line.starts_with('[') => continue,
                _ if line.contains('=') && !Path::new(line).exists() => continue,
                _ => line,
            };
            // a radio stream by its address, a file beside the list or by its whole path
            let path = if decode::is_url(Path::new(name)) {
                PathBuf::from(name)
            } else if name.contains("://") {
                continue;
            } else {
                folder.join(name)
            };
            if self.add(&path).is_ok() {
                added += 1;
            }
        }
        Ok(added)
    }

    /// Writes the playlist as an `.m3u8` file, with each song's length and title.
    pub fn save_list(&self, list: &Path) -> Result<(), String> {
        let mut text = String::from("#EXTM3U\n");
        for entry in &self.playlist {
            text.push_str(&format!(
                "#EXTINF:{},{}\n{}\n",
                entry.info.length_ms / 1000,
                entry.title.replace('\n', " "),
                entry.path.display()
            ));
        }
        std::fs::write(list, text).map_err(|e| e.to_string())
    }

    /// Which entry of the playlist is current.
    pub fn index(&self) -> usize {
        self.index
    }

    fn entry(&self) -> Option<&Entry> {
        self.playlist.get(self.index)
    }

    // the transport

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
    fn load(&mut self, start_ms: i32, play: bool) {
        self.unload();
        let Some(entry) = self.entry() else {
            self.status = Status::Stopped;
            return;
        };
        // a radio stream says its sample rate once its first bytes are read
        let rate = if decode::is_url(&entry.path) {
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
    fn attach(&mut self) {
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
        if self.audible {
            // the unit takes one sample rate: a song at another gets a unit of its own
            if self.output.as_ref().is_some_and(|o| o.sample_rate != rate) {
                self.output = None;
            }
            if self.output.is_none() {
                // the effects are built for the song's sample rate with the unit
                let rack = self.rack.connect(rate);
                match Output::new(rate, self.shared.clone(), rack) {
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
    fn run(&mut self, play: bool) {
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
    fn unload(&mut self) {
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
        self.playlist.len() - 1
    }

    /// Puts an entry made elsewhere at the end of the playlist: a source's track as it was
    /// kept between runs.
    pub fn add_entry(&mut self, entry: Entry) {
        self.forget_next();
        self.playlist.push(entry);
    }

    /// Starts reading `entry` from `start_ms`: a file or a stream decoded at `rate`, a
    /// source's track as the plain samples its source hands over.
    fn begin(&self, entry: &Entry, start_ms: i32, rate: u32) -> (Arc<Stream>, rtrb::Consumer<f32>) {
        let Some((id, track)) = sources::parts(&entry.path) else {
            return decode::spawn(entry.path.clone(), start_ms, rate);
        };
        let source = self.sources.iter().find(|s| s.id() == id).cloned();
        let open: decode::Opener = Box::new(move || match source {
            Some(source) => source.audio(&track, start_ms),
            None => Err(format!("the source {id} is not there")),
        });
        decode::spawn_plain(open, sources::SAMPLE_RATE, entry.title.clone())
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
    fn forget_next(&mut self) {
        if let Some(stream) = self.next.take().and_then(|n| n.stream) {
            stream.cancel.store(true, Ordering::Release);
        }
    }

    /// Picks the song after the current one once the current one is decoded to its end, and
    /// starts decoding it, so that the output goes on to it with no gap. A song at another
    /// sample rate is only picked: the output is opened for it when it comes.
    fn decode_ahead(&mut self) {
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
        let same_rate = !decode::is_url(&entry.path) && entry.info.sample_rate.max(8000) == rate;
        if !same_rate {
            self.next = Some(Next {
                index,
                stream: None,
                unheard: None,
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
        });
    }

    /// The current song ended: the one picked ahead takes over, already playing when it was
    /// decoded ahead; else it is loaded now.
    fn go_on_to(&mut self, next: Next) {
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
                    waiting: None,
                });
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
        if index < self.playlist.len() {
            self.index = index;
            self.load(0, true);
        }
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
    fn following(&mut self) -> Option<usize> {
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
        // a radio stream has no other place to go to
        if self.entry().is_some_and(|e| decode::is_url(&e.path)) {
            return;
        }
        let ms = ms.clamp(0, self.length_ms().max(0));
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
        self.hear_news();
        self.attach();
        // a stream that ended before it said what it is could not be opened
        let failed = self
            .playing
            .as_ref()
            .is_some_and(|p| p.waiting.is_some() && p.stream.decoded_all.load(Ordering::Acquire));
        if failed {
            self.stop();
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

    /// Takes over what a radio stream said of itself: its format, the station and the song.
    fn hear_news(&mut self) {
        let Some(playing) = &self.playing else {
            return;
        };
        let Ok(mut news) = playing.stream.news.lock() else {
            return;
        };
        let (info, station, title) = (news.info.take(), news.station.take(), news.title.take());
        drop(news);
        let Some(entry) = self.playlist.get_mut(self.index) else {
            return;
        };
        if let Some(info) = info {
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
    }

    // what is heard

    /// The volume, 0..255.
    pub fn volume(&self) -> i32 {
        self.volume
    }

    /// Sets the volume, 0..255.
    pub fn set_volume(&mut self, v: i32) {
        self.volume = v.clamp(0, 255);
        self.shared.volume.set(self.volume as f32 / 255.0);
    }

    /// The balance, -127 for all left to 127 for all right.
    pub fn pan(&self) -> i32 {
        self.pan
    }

    /// Sets the balance, -127..127.
    pub fn set_pan(&mut self, v: i32) {
        self.pan = v.clamp(-127, 127);
        let p = self.pan as f32 / 127.0;
        self.shared.left.set(1.0 - p.max(0.0));
        self.shared.right.set(1.0 + p.min(0.0));
    }

    /// Switches the equalizer on or off.
    pub fn set_eq_enabled(&mut self, on: bool) {
        self.eq_on = on;
        self.shared.eq_on.store(on, Ordering::Relaxed);
    }

    /// Sets one of the equalizer's ten bands, 0..255 with 128 in the middle.
    pub fn set_eq_band(&mut self, band: usize, value: i32) {
        if let Some(slot) = self.eq_bands.get_mut(band) {
            *slot = value.clamp(0, 255);
            self.shared.eq_bands[band].store(*slot, Ordering::Relaxed);
            self.shared.eq_version.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The switches and sliders a run leaves for the next, as one line of text: the equalizer
    /// with its bands and preamp, the balance, shuffle and repeat.
    pub fn state(&self) -> String {
        let bands: Vec<String> = self.eq_bands.iter().map(i32::to_string).collect();
        format!(
            "eq={};bands={};preamp={};pan={};shuffle={};repeat={}",
            u8::from(self.eq_on),
            bands.join(","),
            self.eq_preamp,
            self.pan,
            u8::from(self.shuffle),
            u8::from(self.repeat)
        )
    }

    /// Puts back what [`Player::state`] gave; what the text does not say stays as it is.
    pub fn restore(&mut self, state: &str) {
        for part in state.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            let number = value.parse::<i32>().ok();
            match (key, number) {
                ("eq", Some(on)) => self.set_eq_enabled(on != 0),
                ("preamp", Some(v)) => self.set_eq_preamp(v),
                ("pan", Some(v)) => self.set_pan(v),
                ("shuffle", Some(on)) => self.shuffle = on != 0,
                ("repeat", Some(on)) => self.repeat = on != 0,
                ("bands", _) => {
                    for (band, v) in value.split(',').filter_map(|v| v.parse().ok()).enumerate() {
                        self.set_eq_band(band, v);
                    }
                }
                _ => {}
            }
        }
    }

    /// Sets the equalizer to factory preset `index` and switches it on; `None` sets it flat.
    pub fn apply_eq_preset(&mut self, index: Option<usize>) {
        // the slider's 0..63 on the player's 0..255
        let wide = |v: i32| (v * 255 + 31) / 63;
        let (preamp, bands) = match index.and_then(|i| EQ_PRESETS.get(i)) {
            Some((_, preamp, bands)) => (wide(*preamp), bands.map(wide)),
            None => (128, [128; 10]),
        };
        for (band, value) in bands.into_iter().enumerate() {
            self.set_eq_band(band, value);
        }
        self.set_eq_preamp(preamp);
        if index.is_some() {
            self.set_eq_enabled(true);
        }
    }

    /// Sets the equalizer's preamp, 0..255 with 128 in the middle.
    pub fn set_eq_preamp(&mut self, value: i32) {
        self.eq_preamp = value.clamp(0, 255);
        self.shared
            .eq_preamp
            .store(self.eq_preamp, Ordering::Relaxed);
        self.shared.eq_version.fetch_add(1, Ordering::Relaxed);
    }

    /// The spectrum of what is heard: 75 bands, 0..1; empty when nothing plays.
    pub fn spectrum(&self) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        let rate = self.playing.as_ref().map_or(44100, |p| {
            p.stream.sample_rate.load(Ordering::Relaxed).max(1)
        });
        spectrum(&self.shared.tap.last(FFT_SIZE), rate, &*self.fft)
    }

    /// The wave being heard: 576 samples, -1..1; empty when nothing plays.
    pub fn waveform(&self) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        self.shared.tap.last(WAVE_SAMPLES)
    }

    /// The samples heard since the last call, both sides mixed, oldest first, at most `max`:
    /// for a visualizer that takes every sample once. Empty when nothing plays.
    pub fn take_wave(&mut self, max: usize) -> Vec<f32> {
        if self.status != Status::Playing {
            return Vec::new();
        }
        self.shared.tap.since(&mut self.wave_cursor, max)
    }

    /// The level of each side, 0..255.
    pub fn vu(&self) -> (i32, i32) {
        if self.status != Status::Playing {
            return (0, 0);
        }
        let level = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as i32;
        (
            level(self.shared.level_left.get()),
            level(self.shared.level_right.get()),
        )
    }

    /// Blocks in which the output ran dry while a song went on.
    pub fn underruns(&self) -> u64 {
        self.shared.underruns.load(Ordering::Relaxed)
    }

    /// What the player asked the app for since the last call, as `REQUEST_` bits.
    pub fn take_requests(&mut self) -> u32 {
        std::mem::take(&mut self.requests)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The spectrum of `samples` at `sample_rate`: `SPECTRUM_BANDS` bands spaced evenly in
/// pitch across `SPECTRUM_RANGE`, each the loudest frequency in it, 0 at
/// `SPECTRUM_FLOOR_DB` below full scale and 1 at full scale.
pub fn spectrum(samples: &[f32], sample_rate: u32, fft: &dyn Fft<f32>) -> Vec<f32> {
    let n = fft.len();
    if samples.len() < n {
        return vec![0.0; SPECTRUM_BANDS];
    }
    let mut bins: Vec<Complex32> = samples[samples.len() - n..]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // a Hann window keeps a steady tone in its own band
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
            Complex32::new(s * w, 0.0)
        })
        .collect();
    fft.process(&mut bins);
    // a full-scale sine comes out of the windowed transform at a quarter of its length
    let full = n as f32 / 4.0;
    let hz_per_bin = sample_rate as f32 / n as f32;
    let (low, high) = SPECTRUM_RANGE;
    let edge = |band: usize| low * (high / low).powf(band as f32 / SPECTRUM_BANDS as f32);
    (0..SPECTRUM_BANDS)
        .map(|band| {
            let first = ((edge(band) / hz_per_bin).floor() as usize).clamp(1, n / 2 - 1);
            let last = ((edge(band + 1) / hz_per_bin).ceil() as usize).clamp(first + 1, n / 2);
            let peak = bins[first..last]
                .iter()
                .map(|c| c.norm())
                .fold(0.0f32, f32::max);
            let db = 20.0 * (peak / full).max(1e-9).log10();
            ((db + SPECTRUM_FLOOR_DB) / SPECTRUM_FLOOR_DB).clamp(0.0, 1.0)
        })
        .collect()
}

/// The player as a skin sees it: walkit's `Player` over the app's one [`Player`]. While the
/// second field is set, the skin's visualizers get silence, as Winamp's do while a visualizer
/// plug-in runs.
pub struct SkinPlayer(pub Rc<RefCell<Player>>, pub Rc<Cell<bool>>);

impl SkinPlayer {
    /// Whether the skin's visualizers get silence in place of what plays.
    fn quiet(&self) -> bool {
        self.1.get() && self.0.borrow().status() == Status::Playing
    }
}

impl walkit::player::Player for SkinPlayer {
    fn status(&self) -> Status {
        self.0.borrow().status()
    }
    fn position_ms(&self) -> i32 {
        self.0.borrow().position_ms()
    }
    fn length_ms(&self) -> i32 {
        self.0.borrow().length_ms()
    }
    fn title(&self) -> String {
        self.0
            .borrow()
            .entry()
            .map(|e| e.title.clone())
            .unwrap_or_default()
    }
    fn bitrate_kbps(&self) -> i32 {
        self.0.borrow().entry().map_or(0, |e| e.info.bitrate_kbps)
    }
    fn sample_rate_khz(&self) -> i32 {
        self.0
            .borrow()
            .entry()
            .map_or(0, |e| (e.info.sample_rate / 1000) as i32)
    }
    fn channels(&self) -> i32 {
        self.0
            .borrow()
            .entry()
            .map_or(0, |e| e.info.channels as i32)
    }
    fn tags(&self) -> BTreeMap<String, String> {
        self.0
            .borrow()
            .entry()
            .map(|e| e.info.tags.clone())
            .unwrap_or_default()
    }
    fn decoder_name(&self) -> String {
        self.0
            .borrow()
            .entry()
            .map(|e| e.info.codec.clone())
            .unwrap_or_default()
    }
    fn volume(&self) -> i32 {
        self.0.borrow().volume()
    }
    fn set_volume(&mut self, v: i32) {
        self.0.borrow_mut().set_volume(v);
    }
    fn shuffle(&self) -> bool {
        self.0.borrow().shuffle
    }
    fn set_shuffle(&mut self, on: bool) {
        let mut p = self.0.borrow_mut();
        p.shuffle = on;
        p.shuffled.clear();
    }
    fn repeat(&self) -> bool {
        self.0.borrow().repeat
    }
    fn set_repeat(&mut self, on: bool) {
        self.0.borrow_mut().repeat = on;
    }
    fn crossfade(&self) -> bool {
        self.0.borrow().crossfade
    }
    fn set_crossfade(&mut self, on: bool) {
        self.0.borrow_mut().crossfade = on;
    }
    fn eq_enabled(&self) -> bool {
        self.0.borrow().eq_on
    }
    fn set_eq_enabled(&mut self, on: bool) {
        self.0.borrow_mut().set_eq_enabled(on);
    }
    fn eq_bands(&self) -> Vec<i32> {
        self.0.borrow().eq_bands.to_vec()
    }
    fn eq_preamp(&self) -> i32 {
        self.0.borrow().eq_preamp
    }
    fn set_eq_preamp(&mut self, v: i32) {
        self.0.borrow_mut().set_eq_preamp(v);
    }
    fn pan(&self) -> i32 {
        self.0.borrow().pan()
    }
    fn set_pan(&mut self, v: i32) {
        self.0.borrow_mut().set_pan(v);
    }
    fn play(&mut self) {
        self.0.borrow_mut().play();
    }
    fn pause(&mut self) {
        self.0.borrow_mut().pause();
    }
    fn stop(&mut self) {
        self.0.borrow_mut().stop();
    }
    fn next(&mut self) {
        self.0.borrow_mut().next();
    }
    fn previous(&mut self) {
        self.0.borrow_mut().previous();
    }
    fn eject(&mut self) {
        self.0.borrow_mut().requests |= REQUEST_OPEN_FILES;
    }
    fn seek_to(&mut self, ms: i32) {
        self.0.borrow_mut().seek_to(ms);
    }
    fn set_eq_band(&mut self, band: i32, value: i32) {
        if let Ok(band) = usize::try_from(band) {
            self.0.borrow_mut().set_eq_band(band, value);
        }
    }
    fn tracks(&self) -> Vec<Track> {
        self.0
            .borrow()
            .entries()
            .iter()
            .map(|e| Track {
                title: e.title.clone(),
                length_ms: e.info.length_ms,
            })
            .collect()
    }
    fn track_index(&self) -> i32 {
        self.0.borrow().index() as i32
    }
    fn play_track(&mut self, index: i32) {
        if let Ok(index) = usize::try_from(index) {
            self.0.borrow_mut().play_index(index);
        }
    }
    fn spectrum(&self) -> Vec<f32> {
        if self.quiet() {
            return vec![0.0; SPECTRUM_BANDS];
        }
        self.0.borrow().spectrum()
    }
    fn waveform(&self) -> Vec<f32> {
        if self.quiet() {
            return vec![0.0; WAVE_SAMPLES];
        }
        self.0.borrow().waveform()
    }
    fn vu(&self) -> (i32, i32) {
        self.0.borrow().vu()
    }
}
