// SPDX-License-Identifier: GPL-3.0-or-later

//! Alpaca Connect: LAN device discovery, remote control, and seamless playback handoff
//! between Desktop, Android, and iOS instances of Alpaca.
//!
//! Each running Alpaca instance starts a [`ConnectNode`] which:
//! - Broadcasts its presence and now-playing summary over LAN UDP multicast.
//! - Runs a lightweight HTTP/1.1 control & handoff server on an OS-assigned TCP port.
//! - Serves explicitly registered sender-local audio files over HTTP Range (`206 Partial Content`)
//!   so a receiving device can seamlessly stream and seek tracks that only live on the sender.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod client;
mod discovery;
mod protocol;
mod server;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub use discovery::{DISCOVERY_MULTICAST_V4, DISCOVERY_PORT};
pub use protocol::{
    source_scheme, ConnectError, ConnectEvent, DeviceInfo, DeviceState, HandoffEq, HandoffPayload,
    HandoffTrack, LocalState, NowPlayingSummary, Peer, RemoteCommand, TransportState,
    PROTOCOL_VERSION,
};
pub use server::{ProxyStream, SourceProxyFn};

use discovery::DiscoveryShared;
use server::{ServerShared, SharedEntry};

/// Monotonic counter mixed into generated tokens so tokens are unique even within the same ns.
static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Configuration for starting a [`ConnectNode`].
#[derive(Debug, Clone)]
pub struct NodeConfig {
    /// Stable device ID (use [`generate_device_id`] if none is persisted yet).
    pub device_id: String,
    /// Human-readable device name shown to peers.
    pub device_name: String,
    /// Platform tag (`"macos"`, `"windows"`, `"linux"`, `"android"`, `"ios"`).
    pub platform: String,
    /// TCP bind address for the HTTP control/stream server (default: `0.0.0.0:0`).
    pub bind_addr: SocketAddr,
    /// Whether to start LAN UDP multicast discovery (set `false` in unit tests).
    pub enable_discovery: bool,
    /// UDP port used for LAN discovery beacons (default: [`DISCOVERY_PORT`]).
    pub discovery_port: u16,
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            device_id: generate_device_id(),
            device_name: default_device_name(),
            platform: current_platform().to_string(),
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
            enable_discovery: true,
            discovery_port: DISCOVERY_PORT,
        }
    }
}

/// Active LAN Connect node owned by an Alpaca desktop or mobile host.
pub struct ConnectNode {
    device: DeviceInfo,
    listen_addr: SocketAddr,
    running: Arc<AtomicBool>,
    server: Arc<ServerShared>,
    discovery: Arc<DiscoveryShared>,
    events_rx: Mutex<Receiver<ConnectEvent>>,
}

impl ConnectNode {
    /// Starts the HTTP control/stream server and (optionally) UDP LAN discovery.
    ///
    /// # Errors
    /// Returns [`ConnectError::Io`] if the TCP listener cannot bind.
    pub fn start(config: NodeConfig) -> Result<Self, ConnectError> {
        let listener = TcpListener::bind(config.bind_addr)?;
        let listen_addr = listener.local_addr()?;
        let device = DeviceInfo {
            id: config.device_id,
            name: config.device_name,
            platform: config.platform,
            port: listen_addr.port(),
            version: PROTOCOL_VERSION,
        };
        let running = Arc::new(AtomicBool::new(true));
        let (events_tx, events_rx) = mpsc::channel();
        let local_state = Arc::new(Mutex::new(LocalState::default()));

        let server = Arc::new(ServerShared {
            device: device.clone(),
            local_state: Mutex::new(LocalState::default()),
            shared_files: Mutex::new(HashMap::new()),
            source_proxy: Mutex::new(None),
            events_tx,
            running: Arc::clone(&running),
        });
        let discovery = Arc::new(DiscoveryShared {
            device: device.clone(),
            local_state,
            peers: Mutex::new(HashMap::new()),
            running: Arc::clone(&running),
            port: config.discovery_port,
        });

        let server_clone = Arc::clone(&server);
        let _ = thread::Builder::new()
            .name("alpaca-connect-srv".into())
            .stack_size(256 * 1024)
            .spawn(move || server::run_accept_loop(&listener, &server_clone));

        if config.enable_discovery {
            discovery::spawn_discovery(Arc::clone(&discovery));
        }

        Ok(Self {
            device,
            listen_addr,
            running,
            server,
            discovery,
            events_rx: Mutex::new(events_rx),
        })
    }

    /// This node's advertised device identity.
    pub fn device(&self) -> &DeviceInfo {
        &self.device
    }

    /// Actual bound TCP socket address of the HTTP server.
    pub fn listen_addr(&self) -> SocketAddr {
        self.listen_addr
    }

    /// Updates the local playback snapshot served on `/v1/state` and broadcast in beacons.
    pub fn update_local_state(&self, state: LocalState) {
        let mut changed = false;
        if let Ok(mut slot) = self.server.local_state.lock() {
            changed = slot.now_playing.status != state.now_playing.status
                || slot.now_playing.title != state.now_playing.title;
            *slot = state.clone();
        }
        if let Ok(mut slot) = self.discovery.local_state.lock() {
            *slot = state;
        }
        if changed {
            self.discovery.push_state_to_peers();
        }
    }

    /// Returns all currently reachable Alpaca peers discovered on the LAN.
    pub fn peers(&self) -> Vec<Peer> {
        self.discovery.live_peers()
    }

    /// Registers a known peer directly by address (e.g. Tailscale/VPN or unit tests).
    pub fn add_peer(&self, device: DeviceInfo, addr: SocketAddr) {
        self.discovery.upsert_peer(Peer {
            device,
            addr,
            now_playing: NowPlayingSummary::default(),
            last_seen: Instant::now(),
        });
    }

    /// Drains all inbound handoff and remote-control events received since the last call.
    pub fn poll_events(&self) -> Vec<ConnectEvent> {
        let mut out = Vec::new();
        if let Ok(rx) = self.events_rx.lock() {
            while let Ok(ev) = rx.try_recv() {
                out.push(ev);
            }
        }
        out
    }

    /// Installs a lazy source-proxy callback so source tracks (`jellyfin:`, `plex:`,
    /// `subsonic:`, or custom plugins) handed off to peers that lack that source can stream
    /// seamlessly through this device over LAN without leaking credentials.
    pub fn set_source_proxy(&self, proxy: Option<SourceProxyFn>) {
        if let Ok(mut slot) = self.server.source_proxy.lock() {
            *slot = proxy;
        }
    }

    /// Registers a local audio file for LAN HTTP Range streaming to `peer_addr` and returns
    /// its reachable `http://<local-ip>:<port>/v1/stream/<token>/<filename>` URL.
    pub fn register_local_file(&self, path: &Path, peer_addr: SocketAddr) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        let local_ip = client::local_ip_for(peer_addr).unwrap_or(self.listen_addr.ip());
        let token = generate_token();
        if let Ok(mut map) = self.server.shared_files.lock() {
            map.insert(token.clone(), SharedEntry::File(path.to_path_buf()));
        }
        let filename = path
            .file_name()
            .map(|n| percent_encode_segment(&n.to_string_lossy()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "track.bin".to_string());
        Some(self.stream_url_for(local_ip, &token, &filename))
    }

    /// Registers a sender-owned music-source track (`<scheme>:<id>`) for lazy LAN proxy
    /// streaming when a receiving device does not have that source configured.
    pub fn register_source_track(&self, location: &str, peer_addr: SocketAddr) -> Option<String> {
        let has_proxy = self.server.source_proxy.lock().is_ok_and(|g| g.is_some());
        if !has_proxy {
            return None;
        }
        let local_ip = client::local_ip_for(peer_addr).unwrap_or(self.listen_addr.ip());
        let token = generate_token();
        if let Ok(mut map) = self.server.shared_files.lock() {
            map.insert(token.clone(), SharedEntry::Source(location.to_string()));
        }
        Some(self.stream_url_for(local_ip, &token, "track.audio"))
    }

    fn stream_url_for(&self, local_ip: IpAddr, token: &str, filename: &str) -> String {
        let host = match local_ip {
            IpAddr::V4(ip) => format!("{ip}:{}", self.device.port),
            IpAddr::V6(ip) => format!("[{ip}]:{}", self.device.port),
        };
        format!("http://{host}/v1/stream/{token}/{filename}")
    }

    /// Resolves local file paths and (when a source proxy is installed) music-source URIs in
    /// `tracks` into fallback LAN `stream_url`s reachable by `peer_addr`. Receivers with the
    /// source configured still play `location` natively; receivers without it fall back to
    /// `stream_url`. Direct HTTP(S) radio URLs are left untouched.
    pub fn prepare_tracks_for_peer(&self, tracks: &mut [HandoffTrack], peer_addr: SocketAddr) {
        for track in tracks {
            if track.stream_url.is_some() {
                continue;
            }
            if source_scheme(&track.location).is_some() {
                if let Some(url) = self.register_source_track(&track.location, peer_addr) {
                    track.stream_url = Some(url);
                }
                continue;
            }
            if is_http_url(&track.location) {
                continue;
            }
            let path = PathBuf::from(&track.location);
            if let Some(url) = self.register_local_file(&path, peer_addr) {
                track.stream_url = Some(url);
            }
        }
    }

    /// Sends a playback handoff payload to a discovered peer by `peer_id`.
    /// Any sender-local files in `payload.tracks` are automatically registered for LAN
    /// HTTP Range streaming before sending.
    ///
    /// # Errors
    /// Returns [`ConnectError::PeerNotFound`] if `peer_id` is not currently known, or a
    /// network/protocol error if the transfer fails.
    pub fn handoff_to(
        &self,
        peer_id: &str,
        mut payload: HandoffPayload,
    ) -> Result<(), ConnectError> {
        let addr = self.peer_addr(peer_id)?;
        self.prepare_tracks_for_peer(&mut payload.tracks, addr);
        self.handoff_to_addr(addr, &payload)
    }

    /// Sends a prepared [`HandoffPayload`] directly to `addr`.
    ///
    /// # Errors
    /// Returns a network or remote HTTP error on failure.
    pub fn handoff_to_addr(
        &self,
        addr: SocketAddr,
        payload: &HandoffPayload,
    ) -> Result<(), ConnectError> {
        client::post_json(addr, "/v1/handoff", payload)
    }

    /// Sends a [`RemoteCommand`] to a discovered peer by `peer_id`.
    ///
    /// # Errors
    /// Returns [`ConnectError::PeerNotFound`] or a network/HTTP error.
    pub fn send_command(&self, peer_id: &str, cmd: &RemoteCommand) -> Result<(), ConnectError> {
        let addr = self.peer_addr(peer_id)?;
        self.send_command_to_addr(addr, cmd)
    }

    /// Sends a [`RemoteCommand`] directly to `addr`.
    ///
    /// # Errors
    /// Returns a network or HTTP error.
    pub fn send_command_to_addr(
        &self,
        addr: SocketAddr,
        cmd: &RemoteCommand,
    ) -> Result<(), ConnectError> {
        client::post_json(addr, "/v1/command", cmd)
    }

    /// Fetches the latest [`DeviceState`] from a discovered peer by `peer_id`.
    ///
    /// # Errors
    /// Returns [`ConnectError::PeerNotFound`] or a network/HTTP error.
    pub fn fetch_state(&self, peer_id: &str) -> Result<DeviceState, ConnectError> {
        let addr = self.peer_addr(peer_id)?;
        self.fetch_state_from_addr(addr)
    }

    /// Fetches the latest [`DeviceState`] directly from `addr`.
    ///
    /// # Errors
    /// Returns a network or HTTP error.
    pub fn fetch_state_from_addr(&self, addr: SocketAddr) -> Result<DeviceState, ConnectError> {
        client::get_json(addr, "/v1/state")
    }

    /// Stops background discovery and HTTP server threads.
    pub fn shutdown(&self) {
        self.running.store(false, Ordering::Release);
    }

    fn peer_addr(&self, peer_id: &str) -> Result<SocketAddr, ConnectError> {
        self.peers()
            .into_iter()
            .find(|p| p.device.id == peer_id)
            .map(|p| p.addr)
            .ok_or_else(|| ConnectError::PeerNotFound(peer_id.to_string()))
    }
}

impl Drop for ConnectNode {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn is_http_url(location: &str) -> bool {
    let lower = location.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Generates a unique 128-bit hex identifier for a device or stream token.
pub fn generate_device_id() -> String {
    generate_token()
}

fn generate_token() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = u128::from(TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed));
    let pid = u128::from(std::process::id());
    // Mix timestamp, pid, and counter with a SplitMix-style avalanche so tokens are unguessable.
    let mut a = (now as u64)
        ^ (pid as u64).rotate_left(17)
        ^ (seq as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut b = ((now >> 64) as u64) ^ (seq as u64).rotate_left(31) ^ 0xbf58_476d_1ce4_e5b9;
    a = mix64(a);
    b = mix64(b ^ a);
    format!("{a:016x}{b:016x}")
}

fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Best-effort default human-readable device name (`HOSTNAME` / `COMPUTERNAME` / fallback).
pub fn default_device_name() -> String {
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    match current_platform() {
        "macos" => "Alpaca Mac".to_string(),
        "windows" => "Alpaca PC".to_string(),
        "linux" => "Alpaca Linux".to_string(),
        "android" => "Alpaca Android".to_string(),
        "ios" => "Alpaca iOS".to_string(),
        _ => "Alpaca".to_string(),
    }
}

/// Compile-time platform tag advertised in [`DeviceInfo::platform`].
pub const fn current_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else {
        "linux"
    }
}
