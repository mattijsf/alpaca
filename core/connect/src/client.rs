// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal HTTP/1.1 client over `std::net::TcpStream` for LAN peer requests.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::protocol::ConnectError;

/// TCP connect and read/write timeout for LAN control requests.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);
/// Maximum response body size read from a peer (4 MiB).
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Sends a `GET` request to `addr` at `path` and deserializes the JSON response.
pub(crate) fn get_json<R: DeserializeOwned>(
    addr: SocketAddr,
    path: &str,
) -> Result<R, ConnectError> {
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    let body = send_raw(addr, req.as_bytes())?;
    Ok(serde_json::from_slice(&body)?)
}

/// Sends a `POST` request with a JSON body to `addr` at `path`.
pub(crate) fn post_json<T: Serialize>(
    addr: SocketAddr,
    path: &str,
    payload: &T,
) -> Result<(), ConnectError> {
    let json = serde_json::to_vec(payload)?;
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json.len()
    )
    .into_bytes();
    req.extend_from_slice(&json);
    let _ = send_raw(addr, &req)?;
    Ok(())
}

/// Determines the local IP address that routes to `peer`, so a sender can build a reachable
/// LAN `http://<local-ip>:<port>/v1/stream/...` URL for local files.
pub(crate) fn local_ip_for(peer: SocketAddr) -> Option<IpAddr> {
    let bind_addr = if peer.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = UdpSocket::bind(bind_addr).ok()?;
    sock.connect(peer).ok()?;
    Some(sock.local_addr().ok()?.ip())
}

fn send_raw(addr: SocketAddr, request: &[u8]) -> Result<Vec<u8>, ConnectError> {
    let mut stream = TcpStream::connect_timeout(&addr, REQUEST_TIMEOUT)?;
    stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
    stream.set_write_timeout(Some(REQUEST_TIMEOUT))?;
    stream.write_all(request)?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream
        .take((MAX_RESPONSE_BYTES + 16 * 1024) as u64)
        .read_to_end(&mut raw)?;

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| ConnectError::Protocol("missing HTTP header terminator".into()))?;
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|e| ConnectError::Protocol(format!("non-UTF-8 headers: {e}")))?;
    let status_line = head
        .lines()
        .next()
        .ok_or_else(|| ConnectError::Protocol("empty status line".into()))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| ConnectError::Protocol(format!("bad status line: {status_line}")))?;
    let body = raw[split + 4..].to_vec();
    if !(200..300).contains(&status) {
        return Err(ConnectError::RemoteStatus {
            status,
            body: String::from_utf8_lossy(&body).into_owned(),
        });
    }
    Ok(body)
}
