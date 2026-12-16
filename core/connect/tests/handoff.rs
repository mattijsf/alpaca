// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end tests for Alpaca Connect: state fetch, remote commands, playback handoff,
//! and HTTP Range streaming of sender-local audio files.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};

use alpaca_connect::{
    ConnectEvent, ConnectNode, HandoffEq, HandoffPayload, HandoffTrack, LocalState, NodeConfig,
    NowPlayingSummary, RemoteCommand, TransportState,
};

fn loopback_config(id: &str, name: &str, platform: &str) -> NodeConfig {
    NodeConfig {
        device_id: id.to_string(),
        device_name: name.to_string(),
        platform: platform.to_string(),
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        enable_discovery: false,
        discovery_port: 0,
    }
}

fn http_get(url: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
    let rest = url.strip_prefix("http://").expect("http url");
    let (host_port, path) = rest.split_once('/').expect("host/path");
    let mut stream = TcpStream::connect(host_port).expect("connect");
    let mut req = format!("GET /{path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n");
    if let Some(r) = range {
        req.push_str(&format!("Range: {r}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write req");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read resp");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header terminator");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, head, raw[split + 4..].to_vec())
}

#[test]
fn state_and_remote_commands_roundtrip() {
    let desktop = ConnectNode::start(loopback_config("desk-1", "Studio Mac", "macos"))
        .expect("start desktop node");
    let mobile = ConnectNode::start(loopback_config("mob-1", "Pixel 9", "android"))
        .expect("start mobile node");

    desktop.add_peer(mobile.device().clone(), mobile.listen_addr());
    mobile.add_peer(desktop.device().clone(), desktop.listen_addr());

    desktop.update_local_state(LocalState {
        now_playing: NowPlayingSummary {
            title: "Kraftwerk - Autobahn".into(),
            artist: "Kraftwerk".into(),
            status: TransportState::Playing,
            position_ms: 42_000,
            length_ms: 180_000,
        },
        volume: 200,
        repeat: true,
        shuffle: false,
        track_index: 1,
        track_count: 3,
    });

    let fetched = mobile.fetch_state("desk-1").expect("fetch desktop state");
    assert_eq!(fetched.device.name, "Studio Mac");
    assert_eq!(fetched.state.now_playing.title, "Kraftwerk - Autobahn");
    assert_eq!(fetched.state.now_playing.status, TransportState::Playing);
    assert_eq!(fetched.state.volume, 200);

    mobile
        .send_command(
            "desk-1",
            &RemoteCommand::SeekTo {
                position_ms: 90_000,
            },
        )
        .expect("send seek");
    mobile
        .send_command("desk-1", &RemoteCommand::SetVolume { volume: 180 })
        .expect("send volume");
    let events = desktop.poll_events();
    assert_eq!(
        events,
        vec![
            ConnectEvent::RemoteCommand(RemoteCommand::SeekTo {
                position_ms: 90_000
            }),
            ConnectEvent::RemoteCommand(RemoteCommand::SetVolume { volume: 180 }),
        ]
    );
}

#[test]
fn handoff_with_lan_range_streaming() {
    let dir = alpaca_scratch::folder("connect_handoff_e2e");
    let local_wav = dir.join("my song.wav");
    let file_bytes: Vec<u8> = (0u8..=255).cycle().take(4096).collect();
    std::fs::write(&local_wav, &file_bytes).expect("write test audio");

    let desktop = ConnectNode::start(loopback_config("desk-1", "Studio Mac", "macos"))
        .expect("start desktop node");
    let mobile = ConnectNode::start(loopback_config("mob-1", "Pixel 9", "android"))
        .expect("start mobile node");
    desktop.add_peer(mobile.device().clone(), mobile.listen_addr());

    let payload = HandoffPayload {
        from_device_id: desktop.device().id.clone(),
        from_device_name: desktop.device().name.clone(),
        tracks: vec![
            HandoffTrack {
                location: "jellyfin:track-42".into(),
                stream_url: None,
                title: "Source Track".into(),
                artist: "Artist A".into(),
                length_ms: 210_000,
                tags: BTreeMap::new(),
                source_account: None,
            },
            HandoffTrack {
                location: "https://radio.example/stream.mp3".into(),
                stream_url: None,
                title: "Live Radio".into(),
                artist: String::new(),
                length_ms: 0,
                tags: BTreeMap::new(),
                source_account: None,
            },
            HandoffTrack {
                location: local_wav.to_string_lossy().into_owned(),
                stream_url: None,
                title: "Local Track".into(),
                artist: "Artist B".into(),
                length_ms: 120_000,
                tags: BTreeMap::new(),
                source_account: None,
            },
        ],
        current_index: 2,
        position_ms: 33_500,
        playing: true,
        volume: Some(190),
        repeat: true,
        shuffle: false,
        eq: Some(HandoffEq {
            enabled: true,
            preamp: 140,
            bands: vec![128; 10],
        }),
    };
    desktop.handoff_to("mob-1", payload).expect("handoff");

    let received = mobile.poll_events();
    assert_eq!(received.len(), 1);
    let ConnectEvent::IncomingHandoff(handoff) = &received[0] else {
        panic!("expected IncomingHandoff");
    };
    assert_eq!(handoff.tracks.len(), 3);
    assert_eq!(handoff.tracks[0].stream_url, None);
    assert_eq!(handoff.tracks[0].playable_location(), "jellyfin:track-42");
    assert_eq!(handoff.tracks[1].stream_url, None);
    assert_eq!(
        handoff.tracks[1].playable_location(),
        "https://radio.example/stream.mp3"
    );
    let stream_url = handoff.tracks[2]
        .stream_url
        .as_deref()
        .expect("local file gets LAN stream_url");
    assert!(stream_url.ends_with("/my%20song.wav"), "url={stream_url}");

    let (status, head, body) = http_get(stream_url, None);
    assert_eq!(status, 200);
    assert!(head.contains("audio/wav"));
    assert!(head.contains("Accept-Ranges: bytes"));
    assert_eq!(body, file_bytes);

    let (status, head, slice) = http_get(stream_url, Some("bytes=100-199"));
    assert_eq!(status, 206);
    assert!(head.contains("Content-Range: bytes 100-199/4096"));
    assert_eq!(slice, &file_bytes[100..=199]);

    let (status, _, _) = http_get(stream_url, Some("bytes=99999-"));
    assert_eq!(status, 416);

    let bad_url = format!(
        "http://{}/v1/stream/does-not-exist/a.wav",
        desktop.listen_addr()
    );
    let (status, _, _) = http_get(&bad_url, None);
    assert_eq!(status, 404);
}

#[test]
fn source_track_uses_native_when_available_and_proxies_when_missing() {
    use std::io::Cursor;
    use std::sync::Arc;

    use alpaca_connect::ProxyStream;

    let sender =
        ConnectNode::start(loopback_config("desk-1", "Studio Mac", "macos")).expect("start sender");
    let receiver =
        ConnectNode::start(loopback_config("mob-1", "Pixel 9", "android")).expect("start receiver");
    sender.add_peer(receiver.device().clone(), receiver.listen_addr());

    let audio_bytes: Vec<u8> = b"FAKE-FLAC-STREAM-0123456789".to_vec();
    let served = audio_bytes.clone();
    sender.set_source_proxy(Some(Arc::new(move |location, range| {
        if location != "jellyfin:track-99" {
            return None;
        }
        if range == Some("bytes=5-15") {
            let slice = served[5..=15].to_vec();
            Some(ProxyStream {
                status: 206,
                content_type: "audio/flac".into(),
                content_length: Some(slice.len() as u64),
                content_range: Some(format!("bytes 5-15/{}", served.len())),
                accept_ranges: true,
                reader: Box::new(Cursor::new(slice)),
            })
        } else {
            Some(ProxyStream {
                status: 200,
                content_type: "audio/flac".into(),
                content_length: Some(served.len() as u64),
                content_range: None,
                accept_ranges: true,
                reader: Box::new(Cursor::new(served.clone())),
            })
        }
    })));

    let payload = HandoffPayload {
        from_device_id: sender.device().id.clone(),
        from_device_name: sender.device().name.clone(),
        tracks: vec![HandoffTrack {
            location: "jellyfin:track-99".into(),
            stream_url: None,
            title: "Server Track".into(),
            artist: "Artist".into(),
            length_ms: 180_000,
            tags: BTreeMap::new(),
            source_account: Some("Alice@media.example.com".into()),
        }],
        current_index: 0,
        position_ms: 10_000,
        playing: true,
        volume: None,
        repeat: false,
        shuffle: false,
        eq: None,
    };
    sender.handoff_to("mob-1", payload).expect("handoff");

    let received = receiver.poll_events();
    let ConnectEvent::IncomingHandoff(handoff) = &received[0] else {
        panic!("expected IncomingHandoff");
    };
    let track = &handoff.tracks[0];
    // Receiver WITH jellyfin signed into the SAME user & server plays natively:
    assert_eq!(
        track.resolve_location(|scheme, acct| {
            scheme == "jellyfin" && acct == Some("Alice@media.example.com")
        }),
        "jellyfin:track-99"
    );
    // Receiver WITH jellyfin signed into a DIFFERENT user/server falls back to LAN proxy:
    let diff_user_url = track.resolve_location(|scheme, acct| {
        scheme == "jellyfin" && acct == Some("Bob@media.example.com")
    });
    assert!(diff_user_url.starts_with("http://127.0.0.1:"));
    // Receiver WITHOUT jellyfin falls back to the sender's LAN proxy stream:
    let fallback_url = track.resolve_location(|_, _| false);
    assert_eq!(fallback_url, diff_user_url);

    let (status, head, body) = http_get(fallback_url, None);
    assert_eq!(status, 200);
    assert!(head.contains("audio/flac"));
    assert_eq!(body, audio_bytes);

    let (status, head, slice) = http_get(fallback_url, Some("bytes=5-15"));
    assert_eq!(status, 206);
    assert!(head.contains("Content-Range: bytes 5-15/"));
    assert_eq!(slice, &audio_bytes[5..=15]);

    assert_eq!(
        alpaca_connect::source_scheme("source:moose/track-99"),
        Some("moose")
    );
}
