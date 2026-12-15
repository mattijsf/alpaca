// SPDX-License-Identifier: GPL-3.0-or-later

//! What the playlist holds: an entry, and what a file or an address the listener opens is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::decode::{self, FileInfo};
use alpaca_sources as sources;

/// The file name endings of the audio files a folder is searched for.
pub const AUDIO_TYPES: [&str; 13] = [
    "mp3", "m4a", "m4b", "mp4", "aac", "flac", "ogg", "oga", "wav", "wave", "aif", "aiff", "caf",
];
/// The file name endings of a playlist file.
pub const LIST_TYPES: [&str; 3] = ["m3u", "m3u8", "pls"];
/// The file name endings of a skin.
pub const SKIN_TYPES: [&str; 3] = ["wsz", "wal", "zip"];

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

/// One entry of the playlist.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The file, or the address of a radio stream.
    pub path: PathBuf,
    /// The title shown: "artist - title" from the tags, else the file's name.
    pub title: String,
    /// What the file is: its length, its format, its tags.
    pub info: FileInfo,
    /// Whether the file was read. One put back from a kept list is not: it shows what the
    /// list kept of it, and its format and tags come when it plays or is read later.
    pub read: bool,
    /// Cached listener rating on a `0..=100` scale (`0` = unrated).
    pub rating: u8,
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
            read: true,
            rating: 0,
        }
    }

    /// A file the playlist names before it is read, with what a kept list says of it: its
    /// title and its length, 0 when not known. Nothing is opened.
    pub fn unread(path: &Path, title: &str, length_ms: i32) -> Entry {
        Entry {
            path: path.to_path_buf(),
            title: title.to_string(),
            info: FileInfo {
                length_ms,
                ..FileInfo::default()
            },
            read: false,
            rating: 0,
        }
    }

    /// A file's name without its ending, the title of a file whose tags give none.
    pub fn name_of(path: &Path) -> String {
        path.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The title shown for the file at `path` that `info` says is what it is: "artist -
    /// title" from its tags, else its name.
    pub fn title_of(path: &Path, info: &FileInfo) -> String {
        match (info.tags.get("artist"), info.tags.get("title")) {
            (Some(artist), Some(title)) => format!("{artist} - {title}"),
            (None, Some(title)) => title.clone(),
            _ => Entry::name_of(path),
        }
    }

    /// Reads the file at `path`: what it is and what it is called. A radio stream's address is
    /// taken as it is: what the stream is shows when it plays.
    ///
    /// # Errors
    /// Says why the file could not be read as audio.
    pub fn read(path: &Path) -> Result<Entry, String> {
        if decode::is_url(path) {
            return Ok(Entry {
                path: path.to_path_buf(),
                title: path.to_string_lossy().into_owned(),
                info: FileInfo::default(),
                read: true,
                rating: 0,
            });
        }
        let info = decode::probe(path)?;
        let rating = ["fmps_rating", "rating", "rate", "popularimeter"]
            .iter()
            .find_map(|k| info.tags.get(*k))
            .map_or(0, |v| alpaca_tags::parse_rating(v));
        Ok(Entry {
            path: path.to_path_buf(),
            title: Entry::title_of(path, &info),
            info,
            read: true,
            rating,
        })
    }
}
