// SPDX-License-Identifier: GPL-3.0-or-later

//! What a music file says of itself: its tags, its length, its format and its picture.
//! Nothing is decoded: the file's start is read, and for most formats that is all.
//!
//! The player reads a song's tags with this when the song joins the playlist, and the
//! Media Library when it goes through the listener's folders.
//!
//! ```no_run
//! let tags = alpaca_tags::read(std::path::Path::new("a/song.flac"))?;
//! println!("{} by {}", tags.get("title").unwrap_or("?"), tags.get("artist").unwrap_or("?"));
//! // "3/12" is track 3, "2004-05-01" the year 2004
//! let (track, year) = (tags.number("track"), tags.number("year"));
//! # let _ = (track, year);
//! # Ok::<(), String>(())
//! ```

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod image_meta;
mod info;
mod lofty_backend;
mod port;
mod registry;
mod sidecar;

pub use image_meta::{dimensions as image_dimensions, sniff_mime as sniff_image_mime};
pub use info::{
    channel_layout_label, format_bytes, format_duration, format_khz, guess_from_filename,
    lyrics_from_text, parse_lrc, ArtOrigin, ArtworkAction, ArtworkInfo, ArtworkRole,
    EditCapabilities, FileInfo, FormatInfo, LyricsInfo, SourceOrigin, SyncedLine, TagEdit,
    TechnicalInfo, TrackStats, CORE_AND_EXTENDED_KEYS,
};
pub use lofty_backend::LoftyBackend;
pub use port::FileInfoPort;
pub use registry::{SymphoniaBackend, TagBackend, TagRegistry};

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::{CodecParameters, CODEC_TYPE_NULL};
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{
    MetadataOptions, MetadataRevision, StandardTagKey, StandardVisualKey, Visual,
};
use symphonia::core::probe::{Hint, ProbeResult};

/// A tag longer than this is left out: a file's lyrics, or a picture written as text.
const LONGEST: usize = 4096;

/// What a file says of itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    /// Its length in milliseconds; 0 when the file does not say.
    pub length_ms: i32,
    /// Samples a second; 0 when the file does not say.
    pub sample_rate: u32,
    /// How many channels it has.
    pub channels: u32,
    /// The decoder's short name, such as "mp3" or "flac".
    pub codec: String,
    /// Its tags by lowercase name: `title`, `artist`, `album`, `albumartist`, `genre`,
    /// `year`, `track`, `disc`, `comment`, `composer`, and whatever else it carries by the
    /// name the file gives it.
    pub named: BTreeMap<String, String>,
}

impl Tags {
    /// The tag `name`, when the file has it.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.named.get(name).map(String::as_str)
    }

    /// The number the tag `name` starts with: 3 of a track written "3/12", 2004 of a date
    /// written "2004-05-01". `None` when the file has no such tag or it starts with no
    /// number.
    pub fn number(&self, name: &str) -> Option<i32> {
        let text = self.get(name)?.trim_start();
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        text[..digits].parse().ok()
    }

    /// Listener rating parsed from `fmps_rating`, `rating`, `rate`, or `popularimeter` on a
    /// `0..=100` scale (`0` when unrated or absent).
    pub fn rating(&self) -> u8 {
        lofty_backend::rating_from_map(&self.named)
    }
}

/// Parses a raw rating tag string (`0.0..=1.0`, `1..=5`, `6..=100`, or `email|stars|count`)
/// into the canonical `0..=100` scale.
pub fn parse_rating(raw: &str) -> u8 {
    lofty_backend::parse_rating_value(raw)
}

/// A picture a file carries, as the file has it: a JPEG or a PNG as a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// What kind of picture the file says it is, such as "image/jpeg"; may be empty.
    pub kind: String,
    /// The picture's file, whole.
    pub bytes: Vec<u8>,
}

/// What the file at `path` says of itself.
///
/// # Errors
/// Says why the file could not be read as audio.
pub fn read(path: &Path) -> Result<Tags, String> {
    let (format, params, mut named, _) = open(path, false)?;
    drop(format);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let trailing_meta = matches!(
        ext.as_deref(),
        Some("wav" | "wave" | "aif" | "aiff" | "aifc" | "wv" | "ape" | "mpc")
    );
    if named.is_empty() || trailing_meta {
        for (k, v) in lofty_backend::read_quick_tags(path) {
            if trailing_meta {
                named.insert(k, v);
            } else {
                named.entry(k).or_insert(v);
            }
        }
    }
    let sample_rate = params.sample_rate.unwrap_or(0);
    let length_ms = params
        .n_frames
        .filter(|_| sample_rate > 0)
        .map_or(0, |frames| (frames * 1000 / u64::from(sample_rate)) as i32);
    let codec = symphonia::default::get_codecs()
        .get_codec(params.codec)
        .map(|described| described.short_name.to_string())
        .unwrap_or_default();
    Ok(Tags {
        length_ms,
        sample_rate,
        channels: params.channels.map_or(2, |c| c.count() as u32),
        codec,
        named,
    })
}

/// The picture the file at `path` carries: its front cover when it says which that is,
/// else the first it has. `None` for a file with no picture, or one that is not audio.
pub fn picture(path: &Path) -> Option<Picture> {
    let (_, _, _, picture) = open(path, true).ok()?;
    picture
}

/// Inspects `path` with the default [`TagRegistry`], returning rich tags, embedded and sidecar
/// artwork, embedded or sidecar `.lrc` lyrics, technical details, raw tags, and edit capabilities.
///
/// # Errors
/// Says why the file could not be inspected.
pub fn inspect(path: &Path) -> Result<FileInfo, String> {
    TagRegistry::default_registry().inspect(path)
}

/// Applies `edit` to `path` with the default [`TagRegistry`] and returns the refreshed
/// [`FileInfo`].
///
/// # Errors
/// Says why the file could not be updated.
pub fn write(path: &Path, edit: &TagEdit) -> Result<FileInfo, String> {
    TagRegistry::default_registry().write(path, edit)
}

/// Lists all audio formats supported by the default [`TagRegistry`].
pub fn supported_formats() -> Vec<FormatInfo> {
    TagRegistry::default_registry().supported_formats()
}

/// Adds the tags of `revision` to `tags` by their lowercase names; a name `tags` has
/// already keeps what it has. Tags a format gives no standard name keep the file's name
/// for them.
pub fn collect(revision: &MetadataRevision, tags: &mut BTreeMap<String, String>) {
    for tag in revision.tags() {
        let name = match tag.std_key {
            Some(StandardTagKey::TrackTitle) => "title".to_string(),
            Some(StandardTagKey::Artist) => "artist".to_string(),
            Some(StandardTagKey::Album) => "album".to_string(),
            Some(StandardTagKey::AlbumArtist) => "albumartist".to_string(),
            Some(StandardTagKey::Genre) => "genre".to_string(),
            Some(StandardTagKey::Date) => "year".to_string(),
            Some(StandardTagKey::TrackNumber) => "track".to_string(),
            Some(StandardTagKey::DiscNumber) => "disc".to_string(),
            Some(StandardTagKey::Comment) => "comment".to_string(),
            Some(StandardTagKey::Composer) => "composer".to_string(),
            Some(StandardTagKey::Rating) => "rating".to_string(),
            _ => tag.key.to_lowercase(),
        };
        // a WAV file ends its names with a zero, and some writers pad with spaces
        let value = tag.value.to_string();
        let value = value.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        if !name.is_empty() && !value.is_empty() && value.len() < LONGEST {
            tags.entry(name).or_insert_with(|| value.to_string());
        }
    }
}

/// What opening a file gives: its container, the parameters of the track that plays, its
/// tags and, when asked for, its picture.
type Opened = (
    Box<dyn FormatReader>,
    CodecParameters,
    BTreeMap<String, String>,
    Option<Picture>,
);

fn open(path: &Path, with_picture: bool) -> Result<Opened, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let source = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ending) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ending);
    }
    let ProbeResult {
        mut format,
        mut metadata,
    } = symphonia::default::get_probe()
        .format(
            &hint,
            source,
            // as the player opens it, so both give a song the same length: without the
            // encoder's silence at the start and the end of an MP3 or AAC file
            &FormatOptions {
                enable_gapless: true,
                ..FormatOptions::default()
            },
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio in the file")?;
    let params = track.codec_params.clone();
    // tags before the container (ID3v2) and tags inside it (Vorbis comments, MP4 atoms)
    let mut named = BTreeMap::new();
    let mut picture = None;
    let mut take = |revision: &MetadataRevision| {
        collect(revision, &mut named);
        if with_picture && picture.is_none() {
            picture = cover(revision.visuals());
        }
    };
    if let Some(revision) = metadata.get().as_ref().and_then(|found| found.current()) {
        take(revision);
    }
    if let Some(revision) = format.metadata().current() {
        take(revision);
    }
    Ok((format, params, named, picture))
}

/// The front cover among `visuals`, else the first of them.
fn cover(visuals: &[Visual]) -> Option<Picture> {
    let front = |visual: &&Visual| visual.usage == Some(StandardVisualKey::FrontCover);
    let visual = visuals.iter().find(front).or(visuals.first())?;
    Some(Picture {
        kind: visual.media_type.clone(),
        bytes: visual.data.to_vec(),
    })
}
