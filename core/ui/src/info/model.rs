// SPDX-License-Identifier: GPL-3.0-or-later

//! Data model, edit state, and outcome events for [`super::InfoWindow`].

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::paint::Picture;

/// Active tab of the File Info window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InfoTab {
    /// Core and extended metadata tags (always available).
    #[default]
    Tags,
    /// Embedded, sidecar, and source artwork gallery & editor.
    Artwork,
    /// Embedded, sidecar `.lrc`, or source lyrics viewer & editor.
    Lyrics,
    /// Technical audio specs, loudness, source/path, and collapsible raw tags.
    Technical,
}

/// One key/value field displayed or edited in the Tags tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoField {
    /// Canonical lowercase key (e.g. `"title"`, `"artist"`, `"bpm"`).
    pub key: String,
    /// Localized display label (e.g. `"Title"`, `"Album Artist"`).
    pub label: String,
    /// Current value; empty if unset.
    pub value: String,
    /// True for extended/extra fields (shown in the secondary section when populated).
    pub extended: bool,
    /// True if this field can be edited on this file/source.
    pub editable: bool,
    /// True if this field pairs nicely in a compact half-width column (Track, Total, Disc, Year, BPM).
    pub compact: bool,
}

/// One artwork slot in the Artwork gallery.
#[derive(Debug, Clone)]
pub struct InfoArt {
    /// Stable slot identifier (e.g. `"emb:0"`, `"sidecar:cover.jpg"`, or source art id).
    pub id: String,
    /// Semantic role key (`"front"`, `"back"`, `"disc"`, `"leaflet"`, `"artist"`, `"backdrop"`,
    /// `"banner"`, `"logo"`, `"illustration"`, `"other"`).
    pub role_key: String,
    /// Localized display label for the role (e.g. `"Front Cover"`, `"Back Cover"`).
    pub role_label: String,
    /// Origin badge (`"Embedded"`, `"Folder"`, `"Source"`).
    pub origin_label: String,
    /// True when stored inside the audio file (editable when file is writable).
    pub embedded: bool,
    /// Index among embedded pictures when `embedded` is true.
    pub embedded_index: Option<usize>,
    /// Technical summary line (e.g. `"1200 × 1200 · JPEG · 412 KB"`).
    pub details: String,
    /// Optional description or filename.
    pub description: String,
    /// Decoded preview image, if loaded.
    pub picture: Option<Arc<Picture>>,
}

/// One synchronized lyric line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoLyricLine {
    /// Formatted timestamp such as `"[01:24]"`.
    pub stamp: String,
    /// Line text.
    pub text: String,
}

/// Lyrics data shown in the Lyrics tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InfoLyrics {
    /// Editable text (plain text or `[mm:ss.xx]` LRC lines).
    pub editable_text: String,
    /// Display lines when viewing plain lyrics.
    pub plain_lines: Vec<String>,
    /// Synchronized lines when timestamps are present.
    pub synced_lines: Vec<InfoLyricLine>,
    /// Origin label (e.g. `"Embedded"`, `"Sidecar .lrc"`, `"Jellyfin"`).
    pub origin: String,
    /// Optional language code (e.g. `"eng"`).
    pub language: String,
}

impl InfoLyrics {
    /// True when there is no lyric content.
    pub fn is_empty(&self) -> bool {
        self.editable_text.trim().is_empty()
            && self.plain_lines.is_empty()
            && self.synced_lines.is_empty()
    }
}

/// Complete document rendered by [`super::InfoWindow`].
#[derive(Debug, Clone, Default)]
pub struct InfoDoc {
    /// Window header title (e.g. `"File Info"`).
    pub window_title: String,
    /// Hero title (track title or filename).
    pub title: String,
    /// Hero subtitle (e.g. `"Artist · Album (1999)"`).
    pub subtitle: String,
    /// Compact quality chips (e.g. `["FLAC", "24-bit / 96 kHz", "912 kbps", "Stereo", "4:12"]`).
    pub quality_pills: Vec<String>,
    /// Source badge label (e.g. `"Local File"`, `"Jellyfin"`, `"Subsonic"`, `"Radio"`).
    pub source_badge: String,
    /// Optional playlist position badge (`"3 / 18"`), empty if not browsing a list.
    pub nav_label: String,
    /// Whether previous / next navigation buttons are active.
    pub can_prev: bool,
    /// Whether next navigation button is active.
    pub can_next: bool,
    /// True while loading remote source details asynchronously.
    pub loading: bool,
    /// Core and extended metadata fields in display order.
    pub fields: Vec<InfoField>,
    /// Optional extra fields that can be added via `"+ Add field"` in Edit mode (`(key, label)`).
    pub addable_fields: Vec<(String, String)>,
    /// Artwork slots (front, back, disc, leaflet, folder art, source art).
    pub artworks: Vec<InfoArt>,
    /// Lyrics if present.
    pub lyrics: Option<InfoLyrics>,
    /// Technical audio & container spec pairs (`(label, value)`).
    pub tech_specs: Vec<(String, String)>,
    /// Loudness / `ReplayGain` spec pairs (section hidden when empty).
    pub loudness_specs: Vec<(String, String)>,
    /// Tag format badges (e.g. `["ID3v2", "RIFF INFO"]`).
    pub tag_formats: Vec<String>,
    /// Source / file location string (full path, stream URL, or server path).
    pub location: String,
    /// True when `Reveal in Folder` should be offered for this location.
    pub can_reveal: bool,
    /// Raw frame / tag pairs for the collapsible Raw Tags drawer.
    pub raw_tags: Vec<(String, String)>,
    /// Optional source stats: play count.
    pub play_count: u64,
    /// Optional rating (0..=100; 0 = unrated).
    pub rating: u8,
    /// Optional favorite toggle state.
    pub favorite: Option<bool>,
    /// True if any field, lyrics, artwork, rating, or favorite can be edited.
    pub can_edit_tags: bool,
    /// True if lyrics can be edited.
    pub can_edit_lyrics: bool,
    /// True if embedded artwork can be added/replaced/retyped/removed.
    pub can_edit_artwork: bool,
    /// True if filename tag guessing is supported (local writable file).
    pub can_guess_filename: bool,
    /// True if rating can be edited.
    pub can_rate: bool,
    /// True if favorite can be toggled.
    pub can_favorite: bool,
    /// Optional footer hint when read-only.
    pub read_only_reason: String,
}

impl InfoDoc {
    /// True if any editing capability is available.
    pub fn can_edit_anything(&self) -> bool {
        self.can_edit_tags || self.can_edit_lyrics || self.can_edit_artwork
    }
}

/// Pending edits collected when the listener clicks **Save**.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingSave {
    /// Changed tag fields (`Some(val)` to set, `None` to clear).
    pub fields: BTreeMap<String, Option<String>>,
    /// Changed lyrics (`Some(Some(text))` to set, `Some(None)` to clear), `None` if unchanged.
    pub lyrics: Option<Option<String>>,
}

/// Actions emitted by [`super::InfoWindow`] back to `alpaca-app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InfoOutcome {
    /// Nothing for the app to do.
    Nothing,
    /// Close the File Info window.
    Close,
    /// Navigate to previous or next track in the playlist (`-1` or `+1`).
    StepTrack(i32),
    /// Save edited tags and/or lyrics.
    Save(PendingSave),
    /// Ask the app to guess tags from the file's name and populate editable fields.
    GuessFromFilename,
    /// Copy a string to the system clipboard (path, tag value, lyrics, etc.).
    CopyText(String),
    /// Reveal the local file in Finder / Explorer / file manager.
    RevealFile,
    /// Open file picker to add a new embedded artwork image with the given role key.
    AddArtwork(String),
    /// Open file picker to replace an existing embedded artwork at `embedded_index`.
    ReplaceArtwork(usize),
    /// Cycle / set role of embedded artwork at `embedded_index` to `role_key`.
    SetArtworkRole(usize, String),
    /// Remove embedded artwork at `embedded_index`.
    RemoveArtwork(usize),
    /// Export the selected artwork slot (`art_id`) to a file chosen by the listener.
    ExportArtwork(String),
    /// Request lazy loading of a source artwork slot (`art_id`).
    LoadArtwork(String),
    /// Set rating (0..=100) on a source that supports ratings.
    SetRating(u8),
    /// Toggle favorite on a source that supports favorites.
    ToggleFavorite(bool),
}
