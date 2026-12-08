// SPDX-License-Identifier: GPL-3.0-or-later

//! Single-instance file forwarding on Linux over a per-user Unix domain socket.
//!
//! When a file manager launches a second `alpaca <file>...` (opening an associated track,
//! playlist, skin, Milkdrop preset, or Lua plug-in), [`handoff`] writes the resolved paths to the
//! running instance's socket and returns `true` so the new process exits immediately. Launches
//! carrying `--` flags (such as `--dump` or `--bench`) bypass handoff so automated runs stay
//! isolated.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_millis(500);

static OPENED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<String>> {
    OPENED.get_or_init(|| Mutex::new(Vec::new()))
}

fn socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let dir = PathBuf::from(runtime.trim());
        if dir.is_dir() {
            return dir.join("alpaca-open-v1.sock");
        }
    }
    let raw = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    let suffix = if clean.is_empty() { "user" } else { &clean };
    PathBuf::from(format!("/tmp/alpaca-open-v1-{suffix}.sock"))
}

fn resolve_arg(arg: &str) -> String {
    if arg.contains("://") {
        return arg.to_string();
    }
    let path = Path::new(arg);
    if path.is_absolute() {
        return arg.to_string();
    }
    std::fs::canonicalize(path)
        .or_else(|_| std::env::current_dir().map(|cwd| cwd.join(path)))
        .map_or_else(|_| arg.to_string(), |p| p.to_string_lossy().into_owned())
}

fn send_to(path: &Path, args: &[String]) -> bool {
    if args.iter().any(|a| a.starts_with("--")) {
        return false;
    }
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let payload = if args.is_empty() {
        "\n".to_string()
    } else {
        let mut out = String::new();
        for arg in args {
            out.push_str(&resolve_arg(arg));
            out.push('\n');
        }
        out
    };
    stream.write_all(payload.as_bytes()).is_ok() && stream.flush().is_ok()
}

/// If another Alpaca instance is already listening for this user, forwards `args` to it and
/// returns `true`. Launches with `--` flags bypass handoff.
pub(crate) fn handoff(args: &[String]) -> bool {
    send_to(&socket_path(), args)
}

/// Starts a background listener on the per-user Unix socket and invokes `opened` whenever another
/// Alpaca process forwards files (or asks to bring the window to front).
pub(crate) fn accept_files(opened: Box<dyn Fn() + Send>) {
    let path = socket_path();
    // Only unlink a stale socket left by a crashed process; never clobber a live listener.
    if path.exists() && UnixStream::connect(&path).is_err() {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(listener) = UnixListener::bind(&path) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("alpaca-ipc".to_string())
        .spawn(move || serve(&listener, &opened));
}

/// Returns files forwarded by other Alpaca instances since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    let mut guard = queue()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::take(&mut *guard)
}

fn serve(listener: &UnixListener, opened: &(dyn Fn() + Send)) {
    for stream in listener.incoming().flatten() {
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let mut data = Vec::new();
        let _ = stream.take(MAX_MESSAGE_BYTES as u64).read_to_end(&mut data);
        let text = String::from_utf8_lossy(&data);
        let files: Vec<String> = text
            .lines()
            .map(|line| line.trim_end_matches('\r'))
            .filter(|line| !line.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !files.is_empty() {
            let mut guard = queue()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.extend(files);
        }
        opened();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn forwards_files_over_unix_socket_and_bypasses_flags() {
        let dir = std::env::temp_dir().join(format!("alpaca-ipc-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("open.sock");
        let _ = std::fs::remove_file(&sock);

        let listener = UnixListener::bind(&sock).expect("bind test socket");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        std::thread::spawn(move || {
            serve(&listener, &move || {
                hits_bg.fetch_add(1, Ordering::SeqCst);
            });
        });

        assert!(
            !send_to(&sock, &["--dump".to_string(), "/tmp/out".to_string()]),
            "CLI flags must bypass single-instance handoff"
        );
        assert!(send_to(
            &sock,
            &["https://stream.example.org/radio.mp3".to_string()]
        ));

        for _ in 0..50 {
            if hits.load(Ordering::SeqCst) > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let got = take_opened();
        assert!(got
            .iter()
            .any(|p| p == "https://stream.example.org/radio.mp3"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
