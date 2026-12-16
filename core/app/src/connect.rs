// SPDX-License-Identifier: GPL-3.0-or-later

//! Desktop integration for Alpaca Connect: LAN discovery, remote playback control, and
//! seamless queue/position/EQ handoff between Desktop and Mobile devices.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_connect::{
    ConnectError, ConnectEvent, ConnectNode, HandoffPayload, HandoffTrack, LocalState, NodeConfig,
    NowPlayingSummary, Peer, ProxyStream, RemoteCommand, TransportState,
};
use alpaca_player::{Entry, Status};
use alpaca_sources::{Account, MusicSource, Sound};

use super::{App, Request};

/// How often the local playback snapshot is pushed to the LAN Connect node.
const SYNC_INTERVAL: Duration = Duration::from_secs(1);

/// Settings key for the persistent device ID.
const DEVICE_ID_KEY: &str = "connect.device_id";
/// Settings key for the customizable device display name.
const DEVICE_NAME_KEY: &str = "connect.device_name";

/// Connect state owned by [`App`].
pub(super) struct Connect {
    node: Option<ConnectNode>,
    last_sync: Instant,
    last_peer_count: usize,
}

impl Default for Connect {
    fn default() -> Self {
        Self {
            node: None,
            last_sync: Instant::now()
                .checked_sub(SYNC_INTERVAL)
                .unwrap_or_else(Instant::now),
            last_peer_count: 0,
        }
    }
}

impl App {
    /// Starts the LAN Connect node with persisted device identity (no-op if already running).
    pub fn start_connect(&mut self) {
        if self.connect.node.is_some() {
            return;
        }
        let device_id = match self.settings.get(DEVICE_ID_KEY) {
            Some(id) if !id.is_empty() => id.to_string(),
            _ => {
                let id = alpaca_connect::generate_device_id();
                self.settings.set(DEVICE_ID_KEY, Some(&id));
                id
            }
        };
        let device_name = self
            .settings
            .get(DEVICE_NAME_KEY)
            .filter(|s| !s.trim().is_empty())
            .map_or_else(alpaca_connect::default_device_name, str::to_string);
        let config = NodeConfig {
            device_id,
            device_name,
            ..NodeConfig::default()
        };
        let _ = self.start_connect_with(config);
    }

    /// Starts the LAN Connect node with an explicit [`NodeConfig`] (used by tests or custom binds).
    ///
    /// # Errors
    /// Returns [`ConnectError`] if the HTTP listener fails to bind.
    pub fn start_connect_with(&mut self, config: NodeConfig) -> Result<(), ConnectError> {
        let node = ConnectNode::start(config)?;
        self.connect.node = Some(node);
        self.sync_connect_state();
        Ok(())
    }

    /// Active Connect node, if started.
    pub fn connect_node(&self) -> Option<&ConnectNode> {
        self.connect.node.as_ref()
    }

    /// Discovered Alpaca peers on the LAN.
    pub fn connect_peers(&self) -> Vec<Peer> {
        self.connect
            .node
            .as_ref()
            .map_or_else(Vec::new, ConnectNode::peers)
    }

    /// Hands off the current playlist, track index, playback position, repeat/shuffle, and
    /// 10-band EQ to peer `peer_id`. Local playback pauses once the peer accepts the handoff.
    ///
    /// # Errors
    /// Returns [`ConnectError`] if Connect is not started, the peer is unknown, or the transfer fails.
    pub fn handoff_to_peer(&mut self, peer_id: &str) -> Result<(), ConnectError> {
        let Some(node) = self.connect.node.as_ref() else {
            return Err(ConnectError::PeerNotFound(peer_id.to_string()));
        };
        let sources: Vec<Arc<dyn MusicSource>> = self.player.borrow().sources().to_vec();
        if !sources.is_empty() {
            node.set_source_proxy(Some(Arc::new(move |loc, range| {
                proxy_source_stream(&sources, loc, range)
            })));
        }
        let payload = self.build_handoff_payload(node);
        node.handoff_to(peer_id, payload)?;
        // Pause locally so audio doesn't play on both devices simultaneously.
        if self.player.borrow().status() == Status::Playing {
            self.player.borrow_mut().pause();
            self.refresh_skin();
        }
        self.sync_connect_state();
        Ok(())
    }

    /// Sends a [`RemoteCommand`] to a discovered peer.
    ///
    /// # Errors
    /// Returns [`ConnectError`] if Connect is not started or the peer request fails.
    pub fn send_remote_command(
        &self,
        peer_id: &str,
        cmd: &RemoteCommand,
    ) -> Result<(), ConnectError> {
        let Some(node) = self.connect.node.as_ref() else {
            return Err(ConnectError::PeerNotFound(peer_id.to_string()));
        };
        node.send_command(peer_id, cmd)
    }

    /// How soon `App::step` should wake up to poll inbound LAN Connect events while idle/paused.
    pub(super) fn connect_due_ms(&self) -> Option<i64> {
        self.connect.node.is_some().then_some(100)
    }

    /// Polls inbound Connect events (handoffs & remote commands) and refreshes local state.
    pub(super) fn step_connect(&mut self) {
        let events = match self.connect.node.as_ref() {
            Some(node) => node.poll_events(),
            None => return,
        };
        for event in events {
            match event {
                ConnectEvent::IncomingHandoff(payload) => self.apply_incoming_handoff(&payload),
                ConnectEvent::RemoteCommand(cmd) => self.apply_remote_command(&cmd),
            }
        }
        if self.connect.last_sync.elapsed() >= SYNC_INTERVAL {
            self.sync_connect_state();
            let peer_count = self.connect_peers().len();
            if peer_count != self.connect.last_peer_count {
                self.connect.last_peer_count = peer_count;
                self.request(Request::Menu);
            }
        }
    }

    fn sync_connect_state(&mut self) {
        let Some(node) = self.connect.node.as_ref() else {
            return;
        };
        let state = {
            let p = self.player.borrow();
            let status = match p.status() {
                Status::Stopped => TransportState::Stopped,
                Status::Playing => TransportState::Playing,
                Status::Paused => TransportState::Paused,
            };
            let entry = p.entry();
            let title = entry.map(|e| e.title.clone()).unwrap_or_default();
            let artist = entry
                .and_then(|e| e.info.tags.get("artist").cloned())
                .unwrap_or_default();
            LocalState {
                now_playing: NowPlayingSummary {
                    title,
                    artist,
                    status,
                    position_ms: p.position_ms(),
                    length_ms: p.length_ms(),
                },
                volume: p.volume(),
                repeat: p.repeat(),
                shuffle: p.shuffle(),
                track_index: p.index(),
                track_count: p.entries().len(),
            }
        };
        node.update_local_state(state);
        self.connect.last_sync = Instant::now();
    }

    fn build_handoff_payload(&self, node: &ConnectNode) -> HandoffPayload {
        let p = self.player.borrow();
        let sources = p.sources();
        let tracks: Vec<HandoffTrack> = p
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
            current_index: p.index(),
            position_ms: p.position_ms(),
            playing: true,
            volume: None,
            repeat: p.repeat(),
            shuffle: p.shuffle(),
            eq: None,
        }
    }

    fn apply_incoming_handoff(&mut self, payload: &HandoffPayload) {
        if payload.tracks.is_empty() {
            return;
        }
        {
            let mut p = self.player.borrow_mut();
            p.clear();
            for track in &payload.tracks {
                let loc = track.resolve_location(|scheme, expected_account| {
                    source_matches(p.sources(), scheme, expected_account)
                });
                let path = Path::new(loc);
                if alpaca_sources::parts(path).is_some() {
                    p.add_entry(Entry::of_source(
                        path,
                        &track.title,
                        &track.artist,
                        track.length_ms,
                    ));
                } else if let Some((scheme, item_id)) = alpaca_connect::source_scheme(loc)
                    .and_then(|s| Some((s, loc.split_once(':')?.1)))
                {
                    let addr = alpaca_sources::address(scheme, item_id);
                    p.add_entry(Entry::of_source(
                        &addr,
                        &track.title,
                        &track.artist,
                        track.length_ms,
                    ));
                } else {
                    let display = if !track.artist.is_empty()
                        && !track.title.is_empty()
                        && !track.title.contains(" - ")
                    {
                        format!("{} - {}", track.artist, track.title)
                    } else if !track.title.is_empty() {
                        track.title.clone()
                    } else {
                        Entry::name_of(path)
                    };
                    let mut entry = Entry::unread(path, &display, track.length_ms);
                    entry.info.tags.clone_from(&track.tags);
                    p.add_entry(entry);
                }
            }
            p.set_repeat(payload.repeat);
            p.set_shuffle(payload.shuffle);
            if let Some(vol) = payload.volume {
                p.set_volume(vol.clamp(0, 255));
            }
            let target = payload
                .current_index
                .min(payload.tracks.len().saturating_sub(1));
            p.play_index_at(target, payload.position_ms);
            if !payload.playing {
                p.pause();
            }
        }
        self.followed = None;
        self.follow_the_song();
        self.refresh_skin();
        self.sync_connect_state();
        self.request(Request::Menu);
    }

    fn apply_remote_command(&mut self, cmd: &RemoteCommand) {
        {
            let mut p = self.player.borrow_mut();
            match *cmd {
                RemoteCommand::Play => p.play(),
                RemoteCommand::Pause => p.pause(),
                RemoteCommand::TogglePlayPause => {
                    if p.status() == Status::Playing {
                        p.pause();
                    } else {
                        p.play();
                    }
                }
                RemoteCommand::Stop => p.stop(),
                RemoteCommand::Next => p.next(),
                RemoteCommand::Previous => p.previous(),
                RemoteCommand::SeekTo { position_ms } => p.seek_to(position_ms.max(0)),
                RemoteCommand::SetVolume { volume } => p.set_volume(volume.clamp(0, 255)),
                RemoteCommand::PlayIndex { index } => p.play_index(index),
                RemoteCommand::SetRepeat { enabled } => p.set_repeat(enabled),
                RemoteCommand::SetShuffle { enabled } => p.set_shuffle(enabled),
            }
        }
        self.follow_the_song();
        self.refresh_skin();
        self.sync_connect_state();
        self.request(Request::Menu);
    }

    /// Hands off playback to the `index`-th discovered peer (called from menu commands).
    pub(super) fn handoff_to_peer_index(&mut self, index: usize) {
        let peer_id = self.connect_peers().get(index).map(|p| p.device.id.clone());
        if let Some(id) = peer_id {
            if let Err(err) = self.handoff_to_peer(&id) {
                self.request(Request::Error(format!("Handoff failed: {err}")));
            }
        }
    }
}

/// Returns the sender's signed-in account label (`Account::In(who)`) for a source track.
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

/// Returns whether the receiver has `scheme` ready and signed into the same server & user
/// (`expected_account`), so it can safely stream natively instead of proxying over LAN.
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
fn proxy_source_stream(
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
