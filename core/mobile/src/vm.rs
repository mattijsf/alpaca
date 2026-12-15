// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable view models emitted by [`crate::AlpacaMobile`] for thin Android and iOS shells.

use serde::{Deserialize, Serialize};

/// Top-level Media Library view model (Direction B: Filter Chips & Direct Browse).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibraryVm {
    /// Navigation bar title (shown when drilled in, or `"Library"` on root with a single source).
    pub title: String,
    /// Whether the user is at a top-level root view (shows filter chips and hides Back).
    pub at_root: bool,
    /// Present only when multiple sources exist and the user is at root.
    pub source_switcher: Option<SourceSwitcherVm>,
    /// Horizontally scrollable filter chips shown on root views.
    pub chips: Vec<ChipVm>,
    /// Index of the currently active chip in `chips`.
    pub active_chip: usize,
    /// Whether the inline search bar is expanded.
    pub search_open: bool,
    /// Current search query text.
    pub search_query: String,
    /// Which list or grid layout the current screen displays.
    pub view: LibraryViewKind,
    /// Editorial split album header shown above track rows when viewing a single album.
    pub album_header: Option<AlbumHeaderVm>,
    /// Action header shown above an artist's albums when viewing a single artist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_header: Option<ArtistHeaderVm>,
    /// Total rows or tiles in the current view (for virtualized `LazyColumn`/`LazyVerticalGrid`).
    pub item_count: usize,
    /// URI/location of the currently playing track, if any.
    pub playing_location: Option<String>,
    /// Whether playback is actively running (animates the 3-bar playing equalizer).
    pub playing_active: bool,
    /// Whether remote music sources are currently answering a playlists or search request.
    #[serde(default)]
    pub asking: bool,
}

/// Top-left source switcher pill and dropdown options (shown only when 2+ sources exist).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceSwitcherVm {
    /// Currently selected source label (e.g. `"All Sources"`, `"This Phone"`, or a server name).
    pub active_label: String,
    /// Currently selected source key (`""` for all sources).
    pub active_key: String,
    /// All selectable source options in dropdown order.
    pub options: Vec<SourceOptionVm>,
}

/// One option inside the source switcher dropdown.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceOptionVm {
    /// Source key (`""` for all sources, `"phone"` for local device, or a source id).
    pub key: String,
    /// Display label.
    pub label: String,
}

/// One filter chip in the horizontal chip strip.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChipVm {
    /// Stable identifier (e.g. `"albums"`, `"music"`, `"folders"`, `"genres"`).
    pub id: String,
    /// Short display label.
    pub label: String,
}

/// Layout kind for the active Media Library screen.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LibraryViewKind {
    /// 2-column cover art grid (Albums chip).
    AlbumsGrid,
    /// Vertical artist list (Music chip).
    ArtistsList,
    /// Vertical album list (drilled into an artist).
    AlbumsList,
    /// Vertical track list (drilled into an album, or Recent / Most Played / History / Unplayed).
    TracksList,
    /// Vertical genre list (Genres chip).
    GenresList,
    /// Vertical folder list (Folders chip).
    FoldersList,
    /// Vertical remote source playlist list (Playlists chip).
    PlaylistsList,
}

/// Editorial split header displayed above an album's tracks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlbumHeaderVm {
    /// Album title.
    pub title: String,
    /// Subtitle (artist, year, track count, duration).
    pub subtitle: String,
    /// Sample track location for loading the album's cover art.
    pub cover_location: Option<String>,
}

/// Action header displayed above an artist's albums when drilled into an artist.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtistHeaderVm {
    /// Artist display name.
    pub name: String,
    /// Summary subtitle (album and track counts).
    pub subtitle: String,
}

/// One album item returned by [`crate::AlpacaMobile::albums_page`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlbumRowVm {
    /// Stable album row id in the index (`0` for the "All Albums" synthetic tile).
    pub id: i64,
    /// Album title.
    pub title: String,
    /// Artist and optional year subtitle.
    pub subtitle: String,
    /// Track count.
    pub track_count: i64,
    /// Sample track location for loading cover art, if any.
    pub cover_location: Option<String>,
    /// Deterministic tint seed for placeholder cover art.
    pub tint_seed: String,
    /// Optional music source id for a live remote album not yet stored in SQLite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
    /// Optional remote album id within `source_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// Whether the currently playing track belongs to this album.
    #[serde(default)]
    pub is_playing: bool,
}

/// One artist item returned by [`crate::AlpacaMobile::artists_page`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtistRowVm {
    /// Stable artist row id in the index (`0` for "All Artists").
    pub id: i64,
    /// Artist name.
    pub name: String,
    /// Subtitle (album & track count).
    pub subtitle: String,
    /// Optional music source id for a live remote artist not yet stored in SQLite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
    /// Optional remote artist id within `source_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// Whether the currently playing track is by this artist.
    #[serde(default)]
    pub is_playing: bool,
}

/// One genre, folder, or remote playlist item returned by [`crate::AlpacaMobile::groups_page`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GroupRowVm {
    /// Stable group id in the index.
    pub id: i64,
    /// Display name.
    pub name: String,
    /// Track count (`0` when unknown for a remote playlist).
    pub track_count: i64,
    /// Optional music source id when this row represents a remote source playlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_key: Option<String>,
    /// Optional remote playlist id within `source_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// Optional secondary label (e.g. source display name for playlists).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
}

/// One track item returned by [`crate::AlpacaMobile::tracks_page`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackRowVm {
    /// Track location/URI used for playback and cover lookup.
    pub location: String,
    /// Track title.
    pub title: String,
    /// Artist (and album when browsing mixed tracks).
    pub subtitle: String,
    /// Formatted duration string (e.g. `"3:42"`).
    pub duration: String,
    /// Duration in milliseconds.
    pub length_ms: i32,
    /// Whether this track is the currently playing track.
    pub is_playing: bool,
}

/// Lightweight track payload carried by playback effects.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayTrackVm {
    /// Track location/URI.
    pub location: String,
    /// Track title.
    pub title: String,
    /// Track artist.
    pub artist: String,
    /// Duration in milliseconds.
    pub length_ms: i32,
}

/// Party-agnostic view model for Preferences -> Music Sources.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourcesVm {
    /// Built-in sources compiled in that have not been added yet.
    pub addable: Vec<SourceDescriptorVm>,
    /// Built-in sources currently added by the listener.
    pub added: Vec<AddedSourceVm>,
}

/// Descriptor for a built-in music source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceDescriptorVm {
    /// Stable source id.
    pub id: String,
    /// Display name.
    pub name: String,
}

/// Account state of an added built-in music source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceAccountVm {
    /// Source requires no account and is ready as soon as it is added.
    NoAccount,
    /// Account is signed out.
    SignedOut,
    /// Account is signed in under `name`.
    SignedIn {
        /// Display name of the signed-in account.
        name: String,
    },
}

impl SourceAccountVm {
    /// Whether the source can be browsed and played.
    pub fn is_ready(&self) -> bool {
        !matches!(self, Self::SignedOut)
    }
}

/// One added built-in music source with its account state, sign-in fields, and settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddedSourceVm {
    /// Stable source id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Current account state.
    pub account: SourceAccountVm,
    /// Form fields required to sign in (empty if OAuth/code flow or no account needed).
    pub sign_in_fields: Vec<SignInFieldVm>,
    /// Configurable settings offered by the source.
    pub settings: Vec<SourceSettingVm>,
}

/// One text field in a source sign-in form.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignInFieldVm {
    /// Field identifier.
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// Placeholder text.
    pub placeholder: String,
    /// Whether the input should be masked (password/token).
    pub secret: bool,
    /// Pre-filled value.
    pub value: String,
}

/// One configurable setting offered by a built-in source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceSettingVm {
    /// Setting identifier.
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// Current value and control kind.
    pub value: SettingValueVm,
}

/// Typed value for a [`SourceSettingVm`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingValueVm {
    /// On/off switch.
    Toggle {
        /// Current switch state.
        on: bool,
    },
    /// Selection from a fixed list of options.
    Choice {
        /// Selected option value.
        picked: String,
        /// Available options as `(value, label)` pairs.
        options: Vec<(String, String)>,
    },
    /// Free-form text value.
    Text {
        /// Current text.
        text: String,
    },
}

/// Resolved HTTP stream address and headers for playing a remote source track.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceStreamVm {
    /// Stream URL.
    pub url: String,
    /// File extension hint (e.g. `"flac"`, `"mp3"`).
    pub extension: String,
    /// Extra HTTP headers required by the server.
    pub headers: Vec<(String, String)>,
}

fn default_locale() -> String {
    "system".into()
}

/// Persisted mobile app preferences owned by Rust.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SettingsVm {
    /// Whether the shared Media Library is enabled (defaults to `true`).
    pub core_library: bool,
    /// Preferred album sort order (`"title"`, `"artist"`, or `"year"`).
    pub album_order: String,
    /// Whether shuffle is enabled.
    pub shuffle: bool,
    /// Repeat mode (`"off"`, `"all"`, `"one"`).
    pub repeat: String,
    /// UI language preference (`"system"` or BCP-47 code: `"en"`, `"de"`, `"fr"`, `"nl"`, `"zh-CN"`).
    #[serde(default = "default_locale")]
    pub locale: String,
}

impl Default for SettingsVm {
    fn default() -> Self {
        Self {
            core_library: true,
            album_order: "title".into(),
            shuffle: false,
            repeat: "off".into(),
            locale: default_locale(),
        }
    }
}

/// Live state of an asynchronous browser/PIN sign-in flow for a built-in music source.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceAuthFlowVm {
    /// Identifier of the source currently signing in, if any.
    pub source_id: Option<String>,
    /// Whether the sign-in flow is actively running in the background.
    pub busy: bool,
    /// One-shot `https://` or `http://` URL to open in the OS browser.
    pub open_url: Option<String>,
    /// Human-readable status note or PIN code emitted by the source.
    pub status_note: Option<String>,
    /// Error message if sign-in failed.
    pub error: Option<String>,
    /// `true` once the flow completed successfully (cleared after one poll).
    pub completed: bool,
}
