// SPDX-License-Identifier: GPL-3.0-or-later

//! UDP multicast LAN discovery for Alpaca devices.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{Beacon, DeviceInfo, LocalState, Peer, PROTOCOL_VERSION};

/// Multicast group address for Alpaca LAN discovery.
pub const DISCOVERY_MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 77);
/// Default UDP port for Alpaca LAN discovery beacons.
pub const DISCOVERY_PORT: u16 = 41901;
/// Magic marker included in every beacon packet.
const BEACON_MAGIC: &str = "alpaca-connect";
/// Interval between periodic UDP beacons.
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(3);
/// Peers silent longer than this are pruned.
const PEER_TTL: Duration = Duration::from_secs(12);

/// Shared discovery state between background UDP threads and [`crate::ConnectNode`].
pub(crate) struct DiscoveryShared {
    pub device: DeviceInfo,
    pub local_state: Arc<Mutex<LocalState>>,
    pub peers: Mutex<HashMap<String, Peer>>,
    pub running: Arc<AtomicBool>,
    pub port: u16,
}

impl DiscoveryShared {
    /// Returns currently live peers, pruning expired ones.
    pub(crate) fn live_peers(&self) -> Vec<Peer> {
        let now = Instant::now();
        let Ok(mut map) = self.peers.lock() else {
            return Vec::new();
        };
        map.retain(|_, peer| now.duration_since(peer.last_seen) <= PEER_TTL);
        let mut out: Vec<Peer> = map.values().cloned().collect();
        out.sort_by(|a, b| a.device.name.cmp(&b.device.name));
        out
    }

    /// Inserts or updates a peer manually (useful for direct IP / Tailscale peers or tests).
    pub(crate) fn upsert_peer(&self, peer: Peer) {
        if peer.device.id == self.device.id {
            return;
        }
        if let Ok(mut map) = self.peers.lock() {
            map.insert(peer.device.id.clone(), peer);
        }
    }
}

/// Spawns UDP multicast listener and announcer threads. Failures to join multicast (e.g. offline
/// sandbox) degrade gracefully without crashing the node.
pub(crate) fn spawn_discovery(shared: Arc<DiscoveryShared>) {
    let listen_shared = Arc::clone(&shared);
    let _ = thread::Builder::new()
        .name("alpaca-connect-disc-rx".into())
        .stack_size(256 * 1024)
        .spawn(move || run_listener(&listen_shared));

    let _ = thread::Builder::new()
        .name("alpaca-connect-disc-tx".into())
        .stack_size(256 * 1024)
        .spawn(move || run_announcer(&shared));
}

fn run_listener(shared: &DiscoveryShared) {
    let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, shared.port)) else {
        return;
    };
    let _ = sock.join_multicast_v4(&DISCOVERY_MULTICAST_V4, &Ipv4Addr::UNSPECIFIED);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));

    let mut buf = [0u8; 4096];
    while shared.running.load(Ordering::Acquire) {
        match sock.recv_from(&mut buf) {
            Ok((n, src)) => handle_packet(&buf[..n], src, shared),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => {
                if !shared.running.load(Ordering::Acquire) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn handle_packet(bytes: &[u8], src: SocketAddr, shared: &DiscoveryShared) {
    let Ok(beacon) = serde_json::from_slice::<Beacon>(bytes) else {
        return;
    };
    if beacon.magic != BEACON_MAGIC
        || beacon.device.version != PROTOCOL_VERSION
        || beacon.device.id == shared.device.id
        || beacon.device.port == 0
    {
        return;
    }
    let addr = SocketAddr::new(src.ip(), beacon.device.port);
    shared.upsert_peer(Peer {
        device: beacon.device,
        addr,
        now_playing: beacon.now_playing,
        last_seen: Instant::now(),
    });
}

fn run_announcer(shared: &DiscoveryShared) {
    let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
        return;
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_multicast_loop_v4(true);
    let multicast_dest = SocketAddrV4::new(DISCOVERY_MULTICAST_V4, shared.port);
    let broadcast_dest = SocketAddrV4::new(Ipv4Addr::BROADCAST, shared.port);

    while shared.running.load(Ordering::Acquire) {
        let now_playing = shared
            .local_state
            .lock()
            .map(|s| s.now_playing.clone())
            .unwrap_or_default();
        let beacon = Beacon {
            magic: BEACON_MAGIC.to_string(),
            device: shared.device.clone(),
            now_playing,
        };
        if let Ok(bytes) = serde_json::to_vec(&beacon) {
            let _ = sock.send_to(&bytes, multicast_dest);
            let _ = sock.send_to(&bytes, broadcast_dest);
        }
        // Sleep in small increments so shutdown is responsive.
        let mut waited = Duration::ZERO;
        while waited < ANNOUNCE_INTERVAL && shared.running.load(Ordering::Acquire) {
            let step = Duration::from_millis(100);
            thread::sleep(step);
            waited += step;
        }
    }
}
