// SPDX-License-Identifier: GPL-3.0-or-later

//! Lightweight HTTP/1.1 server for remote control, playback handoff, and LAN range-streaming
//! of sender-local audio files.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::protocol::{
    ConnectEvent, DeviceInfo, DeviceState, HandoffPayload, LocalState, RemoteCommand,
};

/// Maximum JSON request body accepted by `/v1/command` and `/v1/handoff` (4 MiB).
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Socket read/write timeout for control requests.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(5);
/// Socket write timeout for file streaming chunks.
const STREAM_TIMEOUT: Duration = Duration::from_secs(30);
/// Chunk size when streaming a local file over HTTP.
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

/// Stream response produced by a host's lazy source-proxy callback for `/v1/stream/<token>`.
pub struct ProxyStream {
    /// HTTP status code to send (`200` or `206`).
    pub status: u16,
    /// MIME type (e.g. `"audio/flac"`, `"audio/mpeg"`, `"audio/wav"`).
    pub content_type: String,
    /// Optional `Content-Length` in bytes.
    pub content_length: Option<u64>,
    /// Optional `Content-Range` header value (e.g. `"bytes 0-1023/4096"`).
    pub content_range: Option<String>,
    /// Whether the upstream supports byte range requests.
    pub accept_ranges: bool,
    /// Stream body reader.
    pub reader: Box<dyn Read + Send>,
}

/// Host callback that lazily opens a proxied source track (`<scheme>:<id>`) with an optional
/// HTTP `Range` header value (e.g. `"bytes=1024-"`).
pub type SourceProxyFn = Arc<dyn Fn(&str, Option<&str>) -> Option<ProxyStream> + Send + Sync>;

/// One token-gated entry registered on the LAN streaming server.
pub(crate) enum SharedEntry {
    /// Local filesystem audio file served directly with HTTP Range support.
    File(PathBuf),
    /// Sender-owned music-source track (`<scheme>:<id>`) resolved lazily via `source_proxy`.
    Source(String),
}

/// Shared state accessed by HTTP handler threads.
pub(crate) struct ServerShared {
    pub device: DeviceInfo,
    pub local_state: Mutex<LocalState>,
    pub shared_files: Mutex<HashMap<String, SharedEntry>>,
    pub source_proxy: Mutex<Option<SourceProxyFn>>,
    pub events_tx: Sender<ConnectEvent>,
    pub running: Arc<AtomicBool>,
}

/// Runs the HTTP accept loop until `shared.running` becomes `false`.
pub(crate) fn run_accept_loop(listener: &TcpListener, shared: &Arc<ServerShared>) {
    let _ = listener.set_nonblocking(true);
    while shared.running.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let shared = Arc::clone(shared);
                let _ = thread::Builder::new()
                    .name("alpaca-connect-http".into())
                    .spawn(move || handle_connection(stream, &shared));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                if !shared.running.load(Ordering::Acquire) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn handle_connection(stream: TcpStream, shared: &ServerShared) {
    let _ = stream.set_read_timeout(Some(CONTROL_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CONTROL_TIMEOUT));
    let Ok(mut write_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        write_error(&mut write_stream, 400, "Bad Request", "malformed request");
        return;
    }
    let method = parts[0];
    let raw_path = parts[1];
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    break;
                }
                if let Some((name, value)) = trimmed.split_once(':') {
                    headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                }
            }
        }
    }

    match (method, path) {
        ("GET", "/v1/state") => handle_state(&mut write_stream, shared),
        ("POST", "/v1/command") => {
            handle_command(&mut reader, &mut write_stream, &headers, shared);
        }
        ("POST", "/v1/handoff") => {
            handle_handoff(&mut reader, &mut write_stream, &headers, shared);
        }
        ("GET" | "HEAD", p) if p.starts_with("/v1/stream/") => {
            let head_only = method == "HEAD";
            handle_stream(&mut write_stream, p, &headers, shared, head_only);
        }
        _ => write_error(&mut write_stream, 404, "Not Found", "unknown endpoint"),
    }
}

fn handle_state(out: &mut TcpStream, shared: &ServerShared) {
    let state = shared
        .local_state
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let payload = DeviceState {
        device: shared.device.clone(),
        state,
    };
    match serde_json::to_vec(&payload) {
        Ok(body) => write_json(out, 200, "OK", &body),
        Err(e) => write_error(out, 500, "Internal Server Error", &e.to_string()),
    }
}

fn read_body(
    reader: &mut BufReader<TcpStream>,
    headers: &HashMap<String, String>,
) -> Result<Vec<u8>, (u16, &'static str, &'static str)> {
    let len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .ok_or((411, "Length Required", "missing Content-Length"))?;
    if len > MAX_BODY_BYTES {
        return Err((413, "Payload Too Large", "body exceeds limit"));
    }
    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|_| (400, "Bad Request", "truncated body"))?;
    Ok(body)
}

fn handle_command(
    reader: &mut BufReader<TcpStream>,
    out: &mut TcpStream,
    headers: &HashMap<String, String>,
    shared: &ServerShared,
) {
    let body = match read_body(reader, headers) {
        Ok(b) => b,
        Err((code, status, msg)) => {
            write_error(out, code, status, msg);
            return;
        }
    };
    let cmd: RemoteCommand = match serde_json::from_slice(&body) {
        Ok(c) => c,
        Err(e) => {
            write_error(out, 400, "Bad Request", &e.to_string());
            return;
        }
    };
    let _ = shared.events_tx.send(ConnectEvent::RemoteCommand(cmd));
    write_json(out, 200, "OK", br#"{"ok":true}"#);
}

fn handle_handoff(
    reader: &mut BufReader<TcpStream>,
    out: &mut TcpStream,
    headers: &HashMap<String, String>,
    shared: &ServerShared,
) {
    let body = match read_body(reader, headers) {
        Ok(b) => b,
        Err((code, status, msg)) => {
            write_error(out, code, status, msg);
            return;
        }
    };
    let payload: HandoffPayload = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => {
            write_error(out, 400, "Bad Request", &e.to_string());
            return;
        }
    };
    let _ = shared
        .events_tx
        .send(ConnectEvent::IncomingHandoff(payload));
    write_json(out, 200, "OK", br#"{"ok":true}"#);
}

fn handle_stream(
    out: &mut TcpStream,
    path: &str,
    headers: &HashMap<String, String>,
    shared: &ServerShared,
    head_only: bool,
) {
    let rest = path.trim_start_matches("/v1/stream/");
    let token = rest.split('/').next().unwrap_or("");
    let entry = shared.shared_files.lock().ok().and_then(|map| {
        map.get(token).map(|e| match e {
            SharedEntry::File(p) => SharedEntry::File(p.clone()),
            SharedEntry::Source(loc) => SharedEntry::Source(loc.clone()),
        })
    });
    match entry {
        Some(SharedEntry::File(file_path)) => {
            serve_local_file(out, &file_path, headers, head_only);
        }
        Some(SharedEntry::Source(location)) => {
            serve_proxied_source(out, &location, headers, shared, head_only);
        }
        None => write_error(out, 404, "Not Found", "unknown stream token"),
    }
}

fn serve_proxied_source(
    out: &mut TcpStream,
    location: &str,
    headers: &HashMap<String, String>,
    shared: &ServerShared,
    head_only: bool,
) {
    let proxy = shared.source_proxy.lock().ok().and_then(|g| g.clone());
    let Some(proxy) = proxy else {
        write_error(out, 503, "Service Unavailable", "source proxy unavailable");
        return;
    };
    let range = headers.get("range").map(String::as_str);
    let Some(mut stream) = proxy(location, range) else {
        write_error(out, 502, "Bad Gateway", "source track unavailable");
        return;
    };
    let status_text = match stream.status {
        206 => "Partial Content",
        200 => "OK",
        _ => "OK",
    };
    let mut header = format!(
        "HTTP/1.1 {} {status_text}\r\nContent-Type: {}\r\n",
        stream.status, stream.content_type
    );
    if stream.accept_ranges {
        header.push_str("Accept-Ranges: bytes\r\n");
    }
    if let Some(cr) = &stream.content_range {
        header.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    if let Some(len) = stream.content_length {
        header.push_str(&format!("Content-Length: {len}\r\n"));
    }
    header.push_str("Connection: close\r\n\r\n");
    let _ = out.set_write_timeout(Some(STREAM_TIMEOUT));
    if out.write_all(header.as_bytes()).is_err() || head_only {
        return;
    }
    let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
    loop {
        match stream.reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
}

fn serve_local_file(
    out: &mut TcpStream,
    file_path: &Path,
    headers: &HashMap<String, String>,
    head_only: bool,
) {
    let Ok(mut file) = File::open(file_path) else {
        write_error(out, 404, "Not Found", "file unavailable");
        return;
    };
    let Ok(meta) = file.metadata() else {
        write_error(out, 500, "Internal Server Error", "metadata error");
        return;
    };
    let total = meta.len();
    let mime = content_type_for(file_path);

    let range = headers.get("range").and_then(|h| parse_range(h, total));
    if headers.contains_key("range") && range.is_none() {
        let resp = format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = out.write_all(resp.as_bytes());
        return;
    }

    let (start, end, partial) = match range {
        Some((s, e)) => (s, e, true),
        None => (0, total.saturating_sub(1), false),
    };
    let len = if total == 0 { 0 } else { end - start + 1 };

    let header = if partial {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
        )
    };
    let _ = out.set_write_timeout(Some(STREAM_TIMEOUT));
    if out.write_all(header.as_bytes()).is_err() || head_only || len == 0 {
        return;
    }
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut remaining = len;
    let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
    while remaining > 0 {
        let want = (remaining as usize).min(buf.len());
        match file.read(&mut buf[..want]) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.write_all(&buf[..n]).is_err() {
                    break;
                }
                remaining -= n as u64;
            }
        }
    }
}

/// Parses a single `Range: bytes=start-[end]` header against a file of `total` bytes.
pub(crate) fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mp3") => "audio/mpeg",
        Some("flac") => "audio/flac",
        Some("ogg" | "oga") => "audio/ogg",
        Some("m4a" | "m4b" | "mp4") => "audio/mp4",
        Some("aac") => "audio/aac",
        Some("wav" | "wave") => "audio/wav",
        Some("aif" | "aiff") => "audio/aiff",
        Some("opus") => "audio/opus",
        _ => "application/octet-stream",
    }
}

fn write_json(out: &mut TcpStream, code: u16, status: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {code} {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = out.write_all(header.as_bytes());
    let _ = out.write_all(body);
}

fn write_error(out: &mut TcpStream, code: u16, status: &str, msg: &str) {
    let body = serde_json::json!({ "error": msg }).to_string();
    write_json(out, code, status, body.as_bytes());
}
