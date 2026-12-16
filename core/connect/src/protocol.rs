// SPDX-License-Identifier: GPL-3.0-or-later

//! Wire protocol types shared between LAN discovery, HTTP control, and playback handoff.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Protocol version advertised in beacons and HTTP paths.
pub const PROTOCOL_VERSION: u32 = 1;

/// Errors returned by [`crate::ConnectNode`] operations.
#[derive(Debug, Error)]
pub enum ConnectError {
    /// Underlying network or filesystem I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Requested peer ID is not currently discovered.
    #[error("peer not found: {0}")]
    PeerNotFound(String),
    /// Remote peer returned a non-2xx HTTP status.
    #[error("remote peer returned HTTP {status}: {body}")]
    RemoteStatus {
        /// HTTP status code.
        status: u16,
        /// Response body snippet.
        body: String,
    },
    /// Malformed HTTP response from peer.
    #[error("invalid HTTP response from peer: {0}")]
    Protocol(String),
}

/// Playback transport state reported across devices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportState {
    /// Playback is stopped.
    #[default]
    Stopped,
    /// Playback is active.
    Playing,
    /// Playback is paused.
    Paused,
}

/// Compact now-playing summary broadcast in discovery beacons and state snapshots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NowPlayingSummary {
    /// Display title of the active track (empty when nothing is loaded).
    #[serde(default)]
    pub title: String,
    /// Artist tag, if known.
    #[serde(default)]
    pub artist: String,
    /// Transport status.
    #[serde(default)]
    pub status: TransportState,
    /// Current playback position in milliseconds.
    #[serde(default)]
    pub position_ms: i32,
    /// Track duration in milliseconds.
    #[serde(default)]
    pub length_ms: i32,
}

/// Full local playback snapshot served by `GET /v1/state` and summarized in beacons.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalState {
    /// Now-playing track summary.
    #[serde(default)]
    pub now_playing: NowPlayingSummary,
    /// Volume, `0..=255`.
    #[serde(default)]
    pub volume: i32,
    /// Whether repeat is enabled.
    #[serde(default)]
    pub repeat: bool,
    /// Whether shuffle is enabled.
    #[serde(default)]
    pub shuffle: bool,
    /// Current zero-based index in the playlist.
    #[serde(default)]
    pub track_index: usize,
    /// Number of tracks in the playlist.
    #[serde(default)]
    pub track_count: usize,
}

/// Identity of an Alpaca device on the LAN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Stable unique device identifier (e.g. random 16-byte hex).
    pub id: String,
    /// Human-readable device name shown in the handoff picker.
    pub name: String,
    /// Platform tag: `"macos"`, `"windows"`, `"linux"`, `"android"`, or `"ios"`.
    pub platform: String,
    /// TCP port where this device's HTTP control/stream server listens.
    pub port: u16,
    /// Protocol version (`1`).
    #[serde(default = "default_protocol_version")]
    pub version: u32,
}

fn default_protocol_version() -> u32 {
    PROTOCOL_VERSION
}

/// UDP discovery beacon broadcast by every active Alpaca instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Beacon {
    /// Magic marker `"alpaca-connect"` to ignore unrelated UDP traffic.
    pub magic: String,
    /// Sender device identity.
    pub device: DeviceInfo,
    /// Current now-playing summary.
    pub now_playing: NowPlayingSummary,
    /// `true` when sent as a direct unicast reply to a peer's multicast beacon
    /// (prevents reply loops while enabling discovery even when a VPN captures multicast).
    #[serde(default)]
    pub reply: bool,
}

/// A discovered remote Alpaca device on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    /// Device identity.
    pub device: DeviceInfo,
    /// Reachable HTTP `ip:port` socket address of the peer.
    pub addr: SocketAddr,
    /// Last reported now-playing summary.
    pub now_playing: NowPlayingSummary,
    /// Monotonic timestamp when the last beacon arrived.
    pub last_seen: Instant,
}

/// Response returned by `GET /v1/state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceState {
    /// Device identity.
    pub device: DeviceInfo,
    /// Current playback state.
    pub state: LocalState,
}

/// One track entry transferred during playback handoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffTrack {
    /// Original location on the sender:
    /// - `<source>:<id>` for music sources (Subsonic, Jellyfin, Plex, etc.)
    /// - `http://...` or `https://...` for radio streams or LAN-streamed local files
    /// - local filesystem path (only when no `stream_url` was generated)
    pub location: String,
    /// Optional LAN HTTP Range stream URL (`http://<sender-ip>:<port>/v1/stream/<token>/<file>`)
    /// for local files that only exist on the sender device.
    #[serde(default)]
    pub stream_url: Option<String>,
    /// Display title.
    #[serde(default)]
    pub title: String,
    /// Artist name, if known.
    #[serde(default)]
    pub artist: String,
    /// Duration in milliseconds (0 if unknown).
    #[serde(default)]
    pub length_ms: i32,
    /// Optional metadata tags (`artist`, `album`, `title`, etc.).
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    /// Sender's signed-in source account label (`Account::In(who)`, e.g. `"Alice@media.example.com"`
    /// or `"alice · Home Plex"`), so receivers on a different server or user fall back to `stream_url`.
    #[serde(default)]
    pub source_account: Option<String>,
}

impl HandoffTrack {
    /// Effective playable location for the receiving device: prefers `stream_url` for
    /// sender-local files, otherwise `location` (source URI or radio URL).
    pub fn playable_location(&self) -> &str {
        self.stream_url.as_deref().unwrap_or(&self.location)
    }

    /// Resolves the best playable location for the receiving device:
    /// - If `location` is a music-source URI (`<scheme>:<id>`) and
    ///   `has_source(scheme, self.source_account.as_deref())` is `true`, returns `location` so the
    ///   receiver streams natively from the server.
    /// - Otherwise falls back to `stream_url` (sender-hosted LAN proxy or local-file stream),
    ///   or `location` if no `stream_url` was attached.
    pub fn resolve_location(&self, has_source: impl FnOnce(&str, Option<&str>) -> bool) -> &str {
        if let Some(scheme) = source_scheme(&self.location) {
            if has_source(scheme, self.source_account.as_deref()) {
                return &self.location;
            }
        }
        self.stream_url.as_deref().unwrap_or(&self.location)
    }
}

/// Extracts the `<scheme>` from a music-source URI (`<scheme>:<id>`), returning `None` for
/// HTTP(S) URLs and local filesystem paths (including Windows drive letters like `C:\...`).
pub fn source_scheme(location: &str) -> Option<&str> {
    let lower = location.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return None;
    }
    if let Some(rest) = location.strip_prefix("source:") {
        let (source, item) = rest.split_once('/')?;
        return (!source.is_empty() && !item.is_empty()).then_some(source);
    }
    let (prefix, rest) = location.split_once(':')?;
    if prefix.len() > 1
        && prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !rest.is_empty()
    {
        Some(prefix)
    } else {
        None
    }
}

/// Equalizer snapshot transferred during handoff.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffEq {
    /// Whether the 10-band equalizer is enabled.
    #[serde(default)]
    pub enabled: bool,
    /// Preamp value (`0..=255`, Winamp scale).
    #[serde(default)]
    pub preamp: i32,
    /// 10-band levels (`0..=255`, Winamp scale).
    #[serde(default)]
    pub bands: Vec<i32>,
}

/// Complete playback handoff payload sent via `POST /v1/handoff`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffPayload {
    /// Sender device ID.
    pub from_device_id: String,
    /// Sender human-readable device name.
    pub from_device_name: String,
    /// Playlist queue to load on the receiver.
    pub tracks: Vec<HandoffTrack>,
    /// Zero-based index of the active track in `tracks`.
    #[serde(default)]
    pub current_index: usize,
    /// Exact playback position in milliseconds to seek to.
    #[serde(default)]
    pub position_ms: i32,
    /// Whether playback should immediately resume (`true`) or stay paused (`false`).
    #[serde(default)]
    pub playing: bool,
    /// Optional volume (`0..=255`) to apply; `None` keeps the receiver's own volume.
    #[serde(default)]
    pub volume: Option<i32>,
    /// Repeat toggle.
    #[serde(default)]
    pub repeat: bool,
    /// Shuffle toggle.
    #[serde(default)]
    pub shuffle: bool,
    /// Optional equalizer settings to carry over.
    #[serde(default)]
    pub eq: Option<HandoffEq>,
}

/// Remote control command sent via `POST /v1/command`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum RemoteCommand {
    /// Start or resume playback.
    Play,
    /// Pause playback.
    Pause,
    /// Toggle play/pause.
    TogglePlayPause,
    /// Stop playback.
    Stop,
    /// Skip to next track.
    Next,
    /// Go to previous track.
    Previous,
    /// Seek to an absolute position in milliseconds.
    SeekTo {
        /// Position in milliseconds.
        position_ms: i32,
    },
    /// Set volume (`0..=255`).
    SetVolume {
        /// Volume level `0..=255`.
        volume: i32,
    },
    /// Jump to playlist index.
    PlayIndex {
        /// Zero-based playlist index.
        index: usize,
    },
    /// Toggle repeat.
    SetRepeat {
        /// New repeat state.
        enabled: bool,
    },
    /// Toggle shuffle.
    SetShuffle {
        /// New shuffle state.
        enabled: bool,
    },
}

/// Inbound event delivered to the local Alpaca host via [`crate::ConnectNode::poll_events`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectEvent {
    /// Another device handed off its queue and playback state to this device.
    IncomingHandoff(HandoffPayload),
    /// Another device sent a remote transport/volume command.
    RemoteCommand(RemoteCommand),
}
