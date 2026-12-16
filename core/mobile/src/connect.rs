// SPDX-License-Identifier: GPL-3.0-or-later

//! Mobile integration for Alpaca Connect: LAN peer discovery, remote playback control,
//! and seamless handoff between mobile (`core/mobile`) and desktop Alpaca instances.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alpaca_connect::{
    ConnectEvent, ConnectNode, HandoffPayload, HandoffTrack, LocalState, NodeConfig,
    NowPlayingSummary, Peer, ProxyStream, RemoteCommand, TransportState,
};
use alpaca_player::{Entry, Player, Status as PlayerStatus};
use alpaca_skin::Skin;
use alpaca_sources::{Account, MusicSource, Sound};
use serde::{Deserialize, Serialize};

/// Interval between periodic Connect state syncs on the mobile worker thread.
const SYNC_INTERVAL: Duration = Duration::from_secs(1);

/// Serializable view-model of a discovered LAN peer for mobile UI (Android & iOS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectPeerVm {
    /// Stable peer device identifier.
    pub id: String,
    /// Human-readable peer device name.
    pub name: String,
    /// Platform tag (`"macos"`, `"windows"`, `"linux"`, `"android"`, `"ios"`).
    pub platform: String,
    /// Reachable `ip:port` socket address.
    pub addr: String,
    /// Current track title playing on the peer (empty if idle).
    pub title: String,
    /// Current artist playing on the peer.
    pub artist: String,
    /// Transport status (`"stopped"`, `"playing"`, or `"paused"`).
    pub status: String,
    /// Current position in milliseconds.
    pub position_ms: i32,
    /// Current track duration in milliseconds.
    pub length_ms: i32,
}

impl From<Peer> for ConnectPeerVm {
    fn from(peer: Peer) -> Self {
        let status = match peer.now_playing.status {
            TransportState::Stopped => "stopped",
            TransportState::Playing => "playing",
            TransportState::Paused => "paused",
        };
        Self {
            id: peer.device.id,
            name: peer.device.name,
            platform: peer.device.platform,
            addr: peer.addr.to_string(),
            title: peer.now_playing.title,
            artist: peer.now_playing.artist,
            status: status.to_string(),
            position_ms: peer.now_playing.position_ms,
            length_ms: peer.now_playing.length_ms,
        }
    }
}

/// Serializable inbound Connect event delivered to Kotlin/Swift shells via `AlpacaMobileSession`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConnectEventVm {
    /// Another device handed off its queue and playback state to this device.
    IncomingHandoff {
        /// Complete handoff payload (tracks with playable LAN/source/radio URLs, index, position, EQ).
        payload: HandoffPayload,
    },
    /// Another device sent a remote transport or volume command.
    RemoteCommand {
        /// Remote command to apply to the local player.
        command: RemoteCommand,
    },
}

impl From<ConnectEvent> for ConnectEventVm {
    fn from(ev: ConnectEvent) -> Self {
        match ev {
            ConnectEvent::IncomingHandoff(payload) => Self::IncomingHandoff { payload },
            ConnectEvent::RemoteCommand(command) => Self::RemoteCommand { command },
        }
    }
}

/// Thread-safe Connect hub owned by `AlpacaMobileSession` so Android (Media3) and iOS share
/// the exact same `UniFFI` Connect API and `AlpacaConnectDialog`.
pub struct MobileConnectHub {
    data_dir: PathBuf,
    node: Mutex<Option<ConnectNode>>,
}

impl MobileConnectHub {
    /// Creates a dormant Connect hub backed by `data_dir` (call [`Self::start`] to begin LAN discovery).
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            node: Mutex::new(None),
        }
    }

    /// Starts the LAN Connect node (no-op if already running) using `device_name` when non-empty.
    pub fn start(&self, device_name: &str) {
        let Ok(mut slot) = self.node.lock() else {
            return;
        };
        if slot.is_some() {
            return;
        }
        let id_file = self.data_dir.join("connect_device_id");
        let device_id = std::fs::read_to_string(&id_file)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let id = alpaca_connect::generate_device_id();
                let _ = std::fs::write(&id_file, &id);
                id
            });
        let name = if device_name.trim().is_empty() {
            alpaca_connect::default_device_name()
        } else {
            device_name.trim().to_string()
        };
        let config = NodeConfig {
            device_id,
            device_name: name,
            ..NodeConfig::default()
        };
        *slot = ConnectNode::start(config).ok();
    }

    /// Returns currently discovered LAN peers.
    pub fn peers(&self) -> Vec<ConnectPeerVm> {
        let Ok(slot) = self.node.lock() else {
            return Vec::new();
        };
        slot.as_ref()
            .map(|n| n.peers().into_iter().map(ConnectPeerVm::from).collect())
            .unwrap_or_default()
    }

    /// Updates the local playback snapshot advertised in beacons and `GET /v1/state`.
    pub fn update_state_json(&self, state_json: &str) {
        let Ok(state) = serde_json::from_str::<LocalState>(state_json) else {
            return;
        };
        if let Ok(slot) = self.node.lock() {
            if let Some(node) = slot.as_ref() {
                node.update_local_state(state);
            }
        }
    }

    /// Drains all inbound handoff and remote command events since the last poll.
    pub fn poll_events(&self) -> Vec<ConnectEventVm> {
        let Ok(slot) = self.node.lock() else {
            return Vec::new();
        };
        slot.as_ref()
            .map(|n| {
                n.poll_events()
                    .into_iter()
                    .map(ConnectEventVm::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Installs a lazy source-proxy backed by `sources` so peers without a source can stream
    /// source tracks over LAN without leaking credentials.
    pub fn set_sources(&self, sources: Vec<Arc<dyn MusicSource>>) {
        if let Ok(slot) = self.node.lock() {
            if let Some(node) = slot.as_ref() {
                if sources.is_empty() {
                    node.set_source_proxy(None);
                } else {
                    node.set_source_proxy(Some(Arc::new(move |loc, range| {
                        proxy_source_stream(&sources, loc, range)
                    })));
                }
            }
        }
    }

    /// Sends a JSON-encoded [`HandoffPayload`] to `peer_id`, registering any local file paths
    /// for LAN HTTP Range streaming. Returns `Ok(())` or an error string.
    ///
    /// # Errors
    /// Returns an error message if Connect is not started, the JSON is invalid, or sending fails.
    pub fn handoff_json(&self, peer_id: &str, payload_json: &str) -> Result<(), String> {
        let mut payload: HandoffPayload =
            serde_json::from_str(payload_json).map_err(|e| e.to_string())?;
        let slot = self.node.lock().map_err(|_| "connect lock poisoned")?;
        let node = slot
            .as_ref()
            .ok_or_else(|| "connect node not started".to_string())?;
        if payload.from_device_id.is_empty() {
            payload.from_device_id.clone_from(&node.device().id);
        }
        if payload.from_device_name.is_empty() {
            payload.from_device_name.clone_from(&node.device().name);
        }
        node.handoff_to(peer_id, payload).map_err(|e| e.to_string())
    }

    /// Sends a remote transport or volume command to `peer_id`.
    ///
    /// # Errors
    /// Returns an error message if Connect is not started, the command is unknown, or sending fails.
    pub fn send_command(&self, peer_id: &str, command: &str, value: i32) -> Result<(), String> {
        let cmd = parse_remote_command(command, value)?;
        let slot = self.node.lock().map_err(|_| "connect lock poisoned")?;
        let node = slot
            .as_ref()
            .ok_or_else(|| "connect node not started".to_string())?;
        node.send_command(peer_id, &cmd).map_err(|e| e.to_string())
    }
}

/// Starts a [`ConnectNode`] persisting its stable device ID under `data_dir`.
pub(crate) fn start_node(data_dir: &Path) -> Option<ConnectNode> {
    let id_file = data_dir.join("connect_device_id");
    let device_id = std::fs::read_to_string(&id_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let id = alpaca_connect::generate_device_id();
            let _ = std::fs::write(&id_file, &id);
            id
        });
    let config = NodeConfig {
        device_id,
        ..NodeConfig::default()
    };
    ConnectNode::start(config).ok()
}

/// Polls inbound Connect events (handoffs & remote commands) and syncs local state.
pub(crate) fn step_node(
    node: &ConnectNode,
    player: &Rc<RefCell<Player>>,
    skin: Option<&mut Skin>,
    last_sync: &mut Instant,
) {
    let events = node.poll_events();
    let mut dirty = false;
    for event in events {
        match event {
            ConnectEvent::IncomingHandoff(payload) => {
                apply_handoff(&mut player.borrow_mut(), &payload);
                dirty = true;
            }
            ConnectEvent::RemoteCommand(cmd) => {
                apply_remote_command(&mut player.borrow_mut(), &cmd);
                dirty = true;
            }
        }
    }
    if dirty {
        if let Some(s) = skin {
            s.refresh();
        }
    }
    if dirty || last_sync.elapsed() >= SYNC_INTERVAL {
        sync_state(node, &player.borrow());
        *last_sync = Instant::now();
    }
}

/// Pushes the current `alpaca_player::Player` snapshot to `node`.
pub(crate) fn sync_state(node: &ConnectNode, player: &Player) {
    let status = match player.status() {
        PlayerStatus::Stopped => TransportState::Stopped,
        PlayerStatus::Playing => TransportState::Playing,
        PlayerStatus::Paused => TransportState::Paused,
    };
    let entry = player.entry();
    let title = entry.map(|e| e.title.clone()).unwrap_or_default();
    let artist = entry
        .and_then(|e| e.info.tags.get("artist").cloned())
        .unwrap_or_default();
    node.update_local_state(LocalState {
        now_playing: NowPlayingSummary {
            title,
            artist,
            status,
            position_ms: player.position_ms(),
            length_ms: player.length_ms(),
        },
        volume: player.volume(),
        repeat: player.repeat(),
        shuffle: player.shuffle(),
        track_index: player.index(),
        track_count: player.entries().len(),
    });
}

/// Builds a [`HandoffPayload`] from the current mobile player queue, position, and EQ.
pub(crate) fn build_handoff(node: &ConnectNode, player: &Player) -> HandoffPayload {
    let sources = player.sources();
    let tracks: Vec<HandoffTrack> = player
        .entries()
        .iter()
        .map(|e| {
            let location = e.path.to_string_lossy().into_owned();
            let source_account = source_account_for(sources, &location);
            HandoffTrack {
                location,
                stream_url: None,
                title: e.title.clone(),
                artist: e.info.tags.get("artist").cloned().unwrap_or_default(),
                length_ms: e.info.length_ms,
                tags: e.info.tags.clone(),
                source_account,
            }
        })
        .collect();
    let device = node.device();
    HandoffPayload {
        from_device_id: device.id.clone(),
        from_device_name: device.name.clone(),
        tracks,
        current_index: player.index(),
        position_ms: player.position_ms(),
        playing: true,
        volume: None,
        repeat: player.repeat(),
        shuffle: player.shuffle(),
        eq: None,
    }
}

/// Parses a string command + integer argument from FFI into a [`RemoteCommand`].
pub(crate) fn parse_remote_command(command: &str, value: i32) -> Result<RemoteCommand, String> {
    match command {
        "play" => Ok(RemoteCommand::Play),
        "pause" => Ok(RemoteCommand::Pause),
        "toggle_play_pause" => Ok(RemoteCommand::TogglePlayPause),
        "stop" => Ok(RemoteCommand::Stop),
        "next" => Ok(RemoteCommand::Next),
        "previous" => Ok(RemoteCommand::Previous),
        "seek_to" => Ok(RemoteCommand::SeekTo {
            position_ms: value.max(0),
        }),
        "set_volume" => Ok(RemoteCommand::SetVolume {
            volume: value.clamp(0, 255),
        }),
        "play_index" => Ok(RemoteCommand::PlayIndex {
            index: value.max(0) as usize,
        }),
        "set_repeat" => Ok(RemoteCommand::SetRepeat {
            enabled: value != 0,
        }),
        "set_shuffle" => Ok(RemoteCommand::SetShuffle {
            enabled: value != 0,
        }),
        other => Err(format!("unknown remote command: {other}")),
    }
}

fn apply_handoff(player: &mut Player, payload: &HandoffPayload) {
    if payload.tracks.is_empty() {
        return;
    }
    player.clear();
    for track in &payload.tracks {
        let loc = track.resolve_location(|scheme, expected_account| {
            source_matches(player.sources(), scheme, expected_account)
        });
        let path = Path::new(loc);
        if alpaca_sources::parts(path).is_some() {
            player.add_entry(Entry::of_source(
                path,
                &track.title,
                &track.artist,
                track.length_ms,
            ));
        } else if let Some((scheme, item_id)) =
            alpaca_connect::source_scheme(loc).and_then(|s| Some((s, loc.split_once(':')?.1)))
        {
            let addr = alpaca_sources::address(scheme, item_id);
            player.add_entry(Entry::of_source(
                &addr,
                &track.title,
                &track.artist,
                track.length_ms,
            ));
        } else {
            let mut entry = Entry::unread(path, &track.title, track.length_ms);
            entry.info.tags.clone_from(&track.tags);
            player.add_entry(entry);
        }
    }
    player.set_repeat(payload.repeat);
    player.set_shuffle(payload.shuffle);
    if let Some(vol) = payload.volume {
        player.set_volume(vol.clamp(0, 255));
    }
    let target = payload
        .current_index
        .min(payload.tracks.len().saturating_sub(1));
    player.play_index_at(target, payload.position_ms);
    if !payload.playing {
        player.pause();
    }
}

fn apply_remote_command(player: &mut Player, cmd: &RemoteCommand) {
    match *cmd {
        RemoteCommand::Play => player.play(),
        RemoteCommand::Pause => player.pause(),
        RemoteCommand::TogglePlayPause => {
            if player.status() == PlayerStatus::Playing {
                player.pause();
            } else {
                player.play();
            }
        }
        RemoteCommand::Stop => player.stop(),
        RemoteCommand::Next => player.next(),
        RemoteCommand::Previous => player.previous(),
        RemoteCommand::SeekTo { position_ms } => player.seek_to(position_ms.max(0)),
        RemoteCommand::SetVolume { volume } => player.set_volume(volume.clamp(0, 255)),
        RemoteCommand::PlayIndex { index } => player.play_index(index),
        RemoteCommand::SetRepeat { enabled } => player.set_repeat(enabled),
        RemoteCommand::SetShuffle { enabled } => player.set_shuffle(enabled),
    }
}

fn source_account_for(sources: &[Arc<dyn MusicSource>], location: &str) -> Option<String> {
    let (scheme, _) = alpaca_sources::parts(Path::new(location))?;
    let source = sources
        .iter()
        .find(|s| s.id().eq_ignore_ascii_case(&scheme))?;
    match source.account() {
        Account::In(who) if !who.is_empty() => Some(who),
        _ => None,
    }
}

fn source_matches(
    sources: &[Arc<dyn MusicSource>],
    scheme: &str,
    expected_account: Option<&str>,
) -> bool {
    let Some(source) = sources.iter().find(|s| s.id().eq_ignore_ascii_case(scheme)) else {
        return false;
    };
    match source.account() {
        Account::None => expected_account.is_none(),
        Account::Out => false,
        Account::In(local_who) => {
            expected_account.is_none_or(|expected| local_who.eq_ignore_ascii_case(expected))
        }
    }
}

/// Builds a 44-byte streaming WAV header for 16-bit signed little-endian stereo PCM at
/// [`alpaca_sources::SAMPLE_RATE`] (44,100 Hz) with unknown length (`0xFFFF_FFFF`).
fn pcm_wav_header() -> [u8; 44] {
    let sample_rate = alpaca_sources::SAMPLE_RATE;
    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    h
}

/// Lazily opens a sender-owned music-source track and pipes its upstream HTTP response
/// (forwarding `Range` and keeping auth headers local to the sender), or wraps raw PCM
/// plugin audio in a streaming WAV container.
pub(crate) fn proxy_source_stream(
    sources: &[Arc<dyn MusicSource>],
    location: &str,
    range: Option<&str>,
) -> Option<ProxyStream> {
    let (scheme, item_id) = alpaca_sources::parts(Path::new(location))?;
    let source = sources
        .iter()
        .find(|s| s.id().eq_ignore_ascii_case(&scheme))?;
    match source.sound(&item_id, 0).ok()? {
        Sound::Pcm(reader) => {
            let header = std::io::Cursor::new(pcm_wav_header());
            Some(ProxyStream {
                status: 200,
                content_type: "audio/wav".to_string(),
                content_length: None,
                content_range: None,
                accept_ranges: false,
                reader: Box::new(std::io::Read::chain(header, reader)),
            })
        }
        Sound::Stream(addr) => {
            let mut req = ureq::get(&addr.url).header("User-Agent", "Alpaca");
            for (k, v) in &addr.headers {
                req = req.header(k.as_str(), v.as_str());
            }
            if let Some(r) = range {
                req = req.header("Range", r);
            }
            let resp = req.call().ok()?;
            let status = resp.status().as_u16();
            let content_type = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_string();
            let content_length = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let content_range = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let accept_ranges = resp
                .headers()
                .get("accept-ranges")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.eq_ignore_ascii_case("bytes"))
                || status == 206;
            Some(ProxyStream {
                status,
                content_type,
                content_length,
                content_range,
                accept_ranges,
                reader: Box::new(resp.into_body().into_reader()),
            })
        }
    }
}
