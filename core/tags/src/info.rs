// SPDX-License-Identifier: GPL-3.0-or-later

//! Rich unified metadata, artwork, lyrics, technical details, and edit patch types shared
//! across desktop and mobile.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Semantic role of an artwork image (covers ID3 APIC, FLAC Picture, MP4 covr, sidecar files,
/// and music source slots).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtworkRole {
    /// Primary front album cover.
    #[default]
    FrontCover,
    /// Back sleeve / back cover.
    BackCover,
    /// Disc / vinyl / physical media art.
    Disc,
    /// Booklet or leaflet page.
    Leaflet,
    /// Artist or band photograph.
    Artist,
    /// Wide background / fanart image.
    Backdrop,
    /// Wide banner image.
    Banner,
    /// Band or publisher logo.
    Logo,
    /// Illustration or alternate cover art.
    Illustration,
    /// Any other picture type.
    Other,
}

impl ArtworkRole {
    /// All standard roles in display order (for role pickers).
    pub const ALL: &'static [ArtworkRole] = &[
        ArtworkRole::FrontCover,
        ArtworkRole::BackCover,
        ArtworkRole::Disc,
        ArtworkRole::Leaflet,
        ArtworkRole::Artist,
        ArtworkRole::Backdrop,
        ArtworkRole::Banner,
        ArtworkRole::Logo,
        ArtworkRole::Illustration,
        ArtworkRole::Other,
    ];

    /// Short English fallback label for this role.
    pub const fn label(self) -> &'static str {
        match self {
            ArtworkRole::FrontCover => "Front Cover",
            ArtworkRole::BackCover => "Back Cover",
            ArtworkRole::Disc => "Disc / Media",
            ArtworkRole::Leaflet => "Leaflet / Booklet",
            ArtworkRole::Artist => "Artist",
            ArtworkRole::Backdrop => "Backdrop",
            ArtworkRole::Banner => "Banner",
            ArtworkRole::Logo => "Logo",
            ArtworkRole::Illustration => "Illustration",
            ArtworkRole::Other => "Other",
        }
    }
}

/// Where an artwork image comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtOrigin {
    /// Embedded inside the audio file's tag container.
    #[default]
    Embedded,
    /// Image file sitting beside the audio file on disk (e.g. `cover.jpg`, `back.png`).
    Sidecar,
    /// Served by an online or local music source (Subsonic, Jellyfin, Plex, plugin).
    Source,
}

/// One artwork slot associated with a track.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ArtworkInfo {
    /// Stable slot identifier (e.g. `"emb:0"`, `"sidecar:back.jpg"`, or source slot id).
    pub id: String,
    /// Semantic role (front cover, back cover, disc, leaflet, backdrop, etc.).
    pub role: ArtworkRole,
    /// Whether this picture is embedded in the audio file, a sidecar file, or from a source.
    pub origin: ArtOrigin,
    /// MIME type such as `"image/jpeg"` or `"image/png"`; empty when unknown before load.
    pub mime: String,
    /// Pixel width; 0 when unknown.
    pub width: u32,
    /// Pixel height; 0 when unknown.
    pub height: u32,
    /// Encoded byte length; 0 when unknown.
    pub size_bytes: u64,
    /// Embedded picture description or filename.
    pub description: String,
    /// Disk path when `origin == ArtOrigin::Sidecar`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Index among embedded pictures when `origin == ArtOrigin::Embedded`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_index: Option<usize>,
    /// Encoded image bytes when loaded in memory (omitted from JSON summaries).
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// One timestamped line of synchronized lyrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedLine {
    /// Start time in milliseconds.
    pub time_ms: u32,
    /// Line text.
    pub text: String,
}

/// Lyrics attached to a track (plain text, synchronized LRC, or both).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LyricsInfo {
    /// Plain lyrics text (or LRC text without timestamps).
    pub text: String,
    /// Synchronized timestamped lines sorted by `time_ms`; empty for plain lyrics.
    pub synced: Vec<SyncedLine>,
    /// Optional ISO-639 language code (e.g. `"eng"`).
    pub language: String,
    /// Origin label (e.g. `"Embedded"`, `"Sidecar .lrc"`, `"OpenSubsonic"`, `"Jellyfin"`).
    pub origin: String,
    /// True when synchronized timestamps are present.
    pub is_synced: bool,
}

impl LyricsInfo {
    /// True when neither plain text nor synced lines hold content.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.synced.is_empty()
    }

    /// Formats synchronized lyrics back to `[mm:ss.xx] text` LRC format, or returns plain text.
    pub fn to_editable_text(&self) -> String {
        if self.synced.is_empty() {
            return self.text.clone();
        }
        self.synced
            .iter()
            .map(|l| {
                let mins = l.time_ms / 60_000;
                let secs = (l.time_ms / 1000) % 60;
                let centis = (l.time_ms % 1000) / 10;
                format!("[{mins:02}:{secs:02}.{centis:02}] {}", l.text)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Technical audio, container, loudness, and file/source details.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TechnicalInfo {
    /// Codec name (e.g. `"FLAC"`, `"MP3"`, `"AAC"`, `"Opus"`, `"ALAC"`, `"PCM"`).
    pub codec: String,
    /// Container format (e.g. `"FLAC"`, `"MPEG"`, `"MP4"`, `"Ogg"`, `"RIFF WAV"`, `"AIFF"`).
    pub container: String,
    /// Profile or mode label (e.g. `"Lossless"`, `"VBR"`, `"CBR"`), empty if unknown.
    pub profile: String,
    /// Audio bitrate in kbps; 0 when unknown.
    pub bitrate_kbps: u32,
    /// Overall container bitrate in kbps; 0 when unknown.
    pub overall_bitrate_kbps: u32,
    /// Sample rate in Hz; 0 when unknown.
    pub sample_rate: u32,
    /// Bits per sample (16, 24, 32); 0 when lossy or unknown.
    pub bit_depth: u32,
    /// Channel count; 0 when unknown.
    pub channels: u32,
    /// Human-readable channel layout (`"Mono"`, `"Stereo"`, `"5.1"`, etc.).
    pub channel_layout: String,
    /// Duration in milliseconds; 0 when unknown.
    pub length_ms: i32,
    /// File size in bytes; 0 when unknown.
    pub file_size: u64,
    /// Last-modified UNIX timestamp in seconds; 0 when unknown.
    pub modified_unix: u64,
    /// Encoder / writing tool string, if tagged.
    pub encoder: String,
    /// Tag containers found in the file (e.g. `["ID3v2.4", "ID3v1"]`, `["Vorbis Comments"]`).
    pub tag_formats: Vec<String>,
    /// Track `ReplayGain` string (e.g. `"-6.42 dB"`).
    pub replay_gain_track: String,
    /// Album `ReplayGain` string.
    pub replay_gain_album: String,
    /// Track `ReplayGain` peak.
    pub replay_gain_track_peak: String,
    /// Album `ReplayGain` peak.
    pub replay_gain_album_peak: String,
    /// Server-side file path when reported by a remote music source.
    pub server_path: String,
}

/// Where the inspected item lives.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceOrigin {
    /// A file on local storage.
    #[default]
    LocalFile,
    /// A track from a music source (built-in or plugin).
    MusicSource {
        /// Source id (e.g. `"subsonic"`, `"jellyfin"`, `"plex"`).
        id: String,
        /// Human-readable source name (e.g. `"Jellyfin"`).
        name: String,
        /// Source track id.
        track_id: String,
    },
    /// An HTTP/HTTPS internet radio stream.
    RadioStream {
        /// Stream URL.
        url: String,
    },
}

/// Playback statistics and listener ratings, when available.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrackStats {
    /// Total play count.
    pub play_count: u64,
    /// Listener rating on a 0..=100 scale (0 = unrated).
    pub rating: u8,
    /// Favorite / starred flag when supported.
    pub favorite: Option<bool>,
}

/// Declares which edits are allowed on this track.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EditCapabilities {
    /// Canonical lowercase tag keys that can be edited.
    pub editable_fields: Vec<String>,
    /// Whether arbitrary new/custom tag keys can be added.
    pub can_edit_custom_tags: bool,
    /// Whether lyrics can be edited and saved.
    pub can_edit_lyrics: bool,
    /// Whether embedded artwork can be added, replaced, retyped, or removed.
    pub can_edit_artwork: bool,
    /// Whether listener rating can be edited.
    pub can_rate: bool,
    /// Whether favorite / star state can be toggled.
    pub can_favorite: bool,
    /// Explanation shown when the track is read-only.
    pub read_only_reason: String,
}

impl EditCapabilities {
    /// True when at least one editing action is supported.
    pub fn can_edit_anything(&self) -> bool {
        !self.editable_fields.is_empty()
            || self.can_edit_custom_tags
            || self.can_edit_lyrics
            || self.can_edit_artwork
            || self.can_rate
            || self.can_favorite
    }

    /// Standard full local-file capabilities for writable formats.
    pub fn full_local() -> EditCapabilities {
        EditCapabilities {
            editable_fields: CORE_AND_EXTENDED_KEYS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            can_edit_custom_tags: true,
            can_edit_lyrics: true,
            can_edit_artwork: true,
            can_rate: false,
            can_favorite: false,
            read_only_reason: String::new(),
        }
    }

    /// Read-only capabilities with an explanation.
    pub fn read_only(reason: impl Into<String>) -> EditCapabilities {
        EditCapabilities {
            read_only_reason: reason.into(),
            ..EditCapabilities::default()
        }
    }
}

/// Complete rich file/track inspection snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileInfo {
    /// File path, `source:<id>/<track>`, or stream URL.
    pub location: String,
    /// Short display title (file stem or track title fallback).
    pub display_name: String,
    /// Origin of the track (local file, music source, or radio stream).
    pub source: SourceOrigin,
    /// Normalized tags by lowercase key (`title`, `artist`, `album`, `albumartist`, `track`,
    /// `tracktotal`, `disc`, `disctotal`, `year`, `date`, `genre`, `composer`, `comment`, `bpm`,
    /// `key`, `mood`, `label`, `isrc`, `copyright`, `grouping`, `conductor`, `remixer`, etc.).
    pub tags: BTreeMap<String, String>,
    /// Raw frame/key pairs exactly as stored in the file for power-user inspection.
    pub raw_tags: Vec<(String, String)>,
    /// Lyrics if present (embedded, sidecar `.lrc`, or source).
    pub lyrics: Option<LyricsInfo>,
    /// All artwork slots (embedded front/back/disc/leaflet + sidecar folder art + source slots).
    pub artworks: Vec<ArtworkInfo>,
    /// Technical audio, container, loudness, and file/source properties.
    pub technical: TechnicalInfo,
    /// Playback stats, rating, and favorite flag when available.
    pub stats: TrackStats,
    /// What edits are permitted on this track.
    pub capabilities: EditCapabilities,
}

impl FileInfo {
    /// Returns the tag value for `key` when non-empty.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Best title to display in headers.
    pub fn title_or_name(&self) -> &str {
        self.tag("title").unwrap_or(&self.display_name)
    }

    /// Compact quality summary pills (e.g. `["FLAC", "24-bit / 96 kHz", "2,840 kbps", "Stereo"]`).
    pub fn quality_pills(&self) -> Vec<String> {
        let mut pills = Vec::new();
        let t = &self.technical;
        if !t.codec.is_empty() {
            pills.push(t.codec.to_uppercase());
        } else if !t.container.is_empty() {
            pills.push(t.container.to_uppercase());
        }
        match (t.bit_depth > 0, t.sample_rate > 0) {
            (true, true) => pills.push(format!(
                "{}-bit / {}",
                t.bit_depth,
                format_khz(t.sample_rate)
            )),
            (true, false) => pills.push(format!("{}-bit", t.bit_depth)),
            (false, true) => pills.push(format_khz(t.sample_rate)),
            (false, false) => {}
        }
        let kbps = if t.bitrate_kbps > 0 {
            t.bitrate_kbps
        } else {
            t.overall_bitrate_kbps
        };
        if kbps > 0 {
            pills.push(format!("{kbps} kbps"));
        }
        if !t.channel_layout.is_empty() {
            pills.push(t.channel_layout.clone());
        } else if t.channels > 0 {
            pills.push(channel_layout_label(t.channels));
        }
        if t.length_ms > 0 {
            pills.push(format_duration(t.length_ms));
        }
        pills
    }
}

/// One artwork mutation inside a [`TagEdit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ArtworkAction {
    /// Adds a new embedded picture.
    Add {
        /// Semantic picture role.
        role: ArtworkRole,
        /// MIME type (sniffed if empty).
        mime: String,
        /// Optional description.
        description: String,
        /// Encoded JPEG/PNG/WebP/GIF bytes.
        bytes: Vec<u8>,
    },
    /// Replaces an existing embedded picture at `index`.
    Replace {
        /// Zero-based index among embedded pictures.
        index: usize,
        /// Semantic picture role.
        role: ArtworkRole,
        /// MIME type (sniffed if empty).
        mime: String,
        /// Optional description.
        description: String,
        /// Encoded JPEG/PNG/WebP/GIF bytes.
        bytes: Vec<u8>,
    },
    /// Changes the role and/or description of an existing embedded picture.
    SetRole {
        /// Zero-based index among embedded pictures.
        index: usize,
        /// New semantic role.
        role: ArtworkRole,
        /// Optional new description (`None` keeps existing).
        description: Option<String>,
    },
    /// Removes an existing embedded picture at `index`.
    Remove {
        /// Zero-based index among embedded pictures.
        index: usize,
    },
}

/// Partial edit patch applied to a local file or editable source track.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TagEdit {
    /// Canonical lowercase field updates: `Some(value)` sets, `None` removes.
    #[serde(default)]
    pub fields: BTreeMap<String, Option<String>>,
    /// Optional lyrics update: `Some(Some(text))` sets, `Some(None)` removes.
    #[serde(default)]
    pub lyrics: Option<Option<String>>,
    /// Embedded artwork mutations applied in order.
    #[serde(default)]
    pub artwork_ops: Vec<ArtworkAction>,
    /// Optional rating update (0..=100; 0 clears).
    #[serde(default)]
    pub rating: Option<u8>,
    /// Optional favorite / star update.
    #[serde(default)]
    pub favorite: Option<bool>,
}

impl TagEdit {
    /// True when the edit contains no changes.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
            && self.lyrics.is_none()
            && self.artwork_ops.is_empty()
            && self.rating.is_none()
            && self.favorite.is_none()
    }
}

/// Description of one registered audio format supported by [`crate::TagRegistry`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatInfo {
    /// Short identifier (e.g. `"flac"`, `"mp3"`).
    pub id: String,
    /// Display name (e.g. `"FLAC"`, `"MP3 (MPEG Audio)"`).
    pub name: String,
    /// Lowercase file extensions handled without leading dot.
    pub extensions: Vec<String>,
    /// Whether this format can be inspected.
    pub can_read: bool,
    /// Whether tags can be written back to disk.
    pub can_write: bool,
    /// Whether embedded artwork is supported.
    pub supports_artwork: bool,
    /// Whether embedded lyrics are supported.
    pub supports_lyrics: bool,
}

/// Canonical core + extended tag keys recognized across formats.
pub const CORE_AND_EXTENDED_KEYS: &[&str] = &[
    "title",
    "artist",
    "album",
    "albumartist",
    "track",
    "tracktotal",
    "disc",
    "disctotal",
    "year",
    "genre",
    "composer",
    "comment",
    "bpm",
    "key",
    "mood",
    "grouping",
    "label",
    "isrc",
    "copyright",
    "conductor",
    "remixer",
    "lyricist",
    "subtitle",
    "catalognumber",
    "barcode",
    "originalyear",
];

/// Parses LRC-formatted text (`[mm:ss.xx] line`) into sorted [`SyncedLine`]s.
/// Returns an empty list if no valid timestamps are found.
pub fn parse_lrc(raw: &str) -> Vec<SyncedLine> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some((stamp, tail)) = after_open.split_once(']') else {
                break;
            };
            let Some(ms) = parse_lrc_stamp(stamp) else {
                break;
            };
            stamps.push(ms);
            rest = tail;
        }
        let text = rest.trim().to_string();
        for time_ms in stamps {
            out.push(SyncedLine {
                time_ms,
                text: text.clone(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_lrc_stamp(stamp: &str) -> Option<u32> {
    let (mins, sec_part) = stamp.split_once(':')?;
    let m: u32 = mins.trim().parse().ok()?;
    let (secs, frac) = sec_part
        .split_once('.')
        .or_else(|| sec_part.split_once(':'))
        .unwrap_or((sec_part, "0"));
    let s: u32 = secs.trim().parse().ok()?;
    let frac_ms: u32 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u32>().ok()? * 100,
        2 => frac.parse::<u32>().ok()? * 10,
        _ => frac[..3].parse::<u32>().ok()?,
    };
    Some(m.saturating_mul(60_000) + s.saturating_mul(1000) + frac_ms)
}

/// Builds a [`LyricsInfo`] from raw embedded or file text, auto-detecting embedded LRC timestamps.
pub fn lyrics_from_text(raw: &str, language: String, origin: String) -> Option<LyricsInfo> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let synced = parse_lrc(trimmed);
    let is_synced = !synced.is_empty();
    let text = if is_synced {
        synced
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        trimmed.to_string()
    };
    Some(LyricsInfo {
        text,
        synced,
        language,
        origin,
        is_synced,
    })
}

/// Guesses core tags (`track`, `disc`, `artist`, `album`, `year`, `title`) from a file's name
/// and parent folders (`Artist/Album (2020)/01 - Artist - Title.flac`, `1-03 Song.mp3`, etc.).
pub fn guess_from_filename(path: &Path) -> BTreeMap<String, String> {
    let mut guessed = BTreeMap::new();
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return guessed;
    };
    let clean = stem.replace('_', " ");
    let mut rest = clean.trim();

    // Leading disc-track prefix such as "1-03 Title" or "2-04 - Title"
    if let Some((disc, track, tail)) = strip_disc_track_prefix(rest) {
        guessed.insert("disc".into(), disc.to_string());
        guessed.insert("track".into(), track.to_string());
        rest = tail;
    } else if let Some((track, tail)) = strip_track_prefix(rest) {
        guessed.insert("track".into(), track.to_string());
        rest = tail;
    }

    // "Artist - Title" or "Artist - Album - Title"
    let parts: Vec<&str> = rest
        .split(" - ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    match parts.as_slice() {
        [] => {}
        [title] => {
            guessed.insert("title".into(), (*title).to_string());
        }
        [artist, title] => {
            guessed.insert("artist".into(), (*artist).to_string());
            guessed.insert("title".into(), (*title).to_string());
        }
        [artist, album, title, ..] => {
            guessed.insert("artist".into(), (*artist).to_string());
            guessed.insert("album".into(), (*album).to_string());
            guessed.insert("title".into(), (*title).to_string());
        }
    }

    // Parent folder hints: "Album (2020)" or "Artist - Album" and grandparent "Artist"
    if let Some(parent) = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
    {
        let (folder_name, year) = extract_trailing_year(parent.trim());
        if let Some(y) = year {
            guessed.entry("year".into()).or_insert(y);
        }
        if let Some((a, b)) = folder_name.split_once(" - ") {
            if !a.trim().is_empty() {
                guessed
                    .entry("artist".into())
                    .or_insert_with(|| a.trim().to_string());
            }
            if !b.trim().is_empty() {
                guessed
                    .entry("album".into())
                    .or_insert_with(|| b.trim().to_string());
            }
        } else if !folder_name.is_empty() && !is_generic_folder(folder_name) {
            guessed
                .entry("album".into())
                .or_insert_with(|| folder_name.to_string());
            if let Some(grandparent) = path
                .parent()
                .and_then(Path::parent)
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
            {
                let gp = grandparent.trim();
                if !gp.is_empty() && !is_generic_folder(gp) {
                    guessed
                        .entry("artist".into())
                        .or_insert_with(|| gp.to_string());
                }
            }
        }
    }

    guessed
}

fn strip_disc_track_prefix(s: &str) -> Option<(u32, u32, &str)> {
    let bytes = s.as_bytes();
    let d_end = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if d_end == 0 || d_end > 2 || bytes.get(d_end) != Some(&b'-') {
        return None;
    }
    let after_dash = &s[d_end + 1..];
    let t_end = after_dash.bytes().take_while(u8::is_ascii_digit).count();
    if t_end == 0 || t_end > 3 {
        return None;
    }
    let tail = after_dash[t_end..].trim_start_matches([' ', '-', '.', ')']);
    if tail.is_empty() {
        return None;
    }
    let disc = s[..d_end].parse().ok()?;
    let track = after_dash[..t_end].parse().ok()?;
    Some((disc, track, tail))
}

fn strip_track_prefix(s: &str) -> Option<(u32, &str)> {
    let end = s.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 || end > 3 {
        return None;
    }
    let after = &s[end..];
    let first = after.chars().next()?;
    if !matches!(first, ' ' | '.' | '-' | ')') {
        return None;
    }
    let tail = after.trim_start_matches([' ', '.', '-', ')']);
    if tail.is_empty() {
        return None;
    }
    let track = s[..end].parse().ok()?;
    Some((track, tail))
}

fn extract_trailing_year(name: &str) -> (&str, Option<String>) {
    let trimmed = name.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(inner) = trimmed.strip_suffix(close) {
            if let Some((prefix, year)) = inner.rsplit_once(open) {
                let y = year.trim();
                if y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()) {
                    return (prefix.trim(), Some(y.to_string()));
                }
            }
        }
    }
    (trimmed, None)
}

fn is_generic_folder(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "music" | "downloads" | "audio" | "songs" | "tracks" | "desktop" | "documents" | "tmp"
    )
}

/// Formats a sample rate in Hz as `"44.1 kHz"`, `"48 kHz"`, `"96 kHz"`, etc.
pub fn format_khz(hz: u32) -> String {
    if hz == 0 {
        return String::new();
    }
    if hz.is_multiple_of(1000) {
        format!("{} kHz", hz / 1000)
    } else {
        format!("{:.1} kHz", f64::from(hz) / 1000.0)
    }
}

/// Formats channel count into a human-readable layout label.
pub fn channel_layout_label(channels: u32) -> String {
    match channels {
        0 => String::new(),
        1 => "Mono".into(),
        2 => "Stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} ch"),
    }
}

/// Formats milliseconds as `m:ss` or `h:mm:ss`.
pub fn format_duration(ms: i32) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let h = total_secs / 3600;
    let m = (total_secs / 60) % 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Formats a byte count into human-readable units (`412 KB`, `28.4 MB`, etc.).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
