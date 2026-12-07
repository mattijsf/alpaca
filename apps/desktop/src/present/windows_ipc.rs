// SPDX-License-Identifier: GPL-3.0-or-later

//! Single-instance file forwarding on Windows over a per-user local named pipe.
//!
//! When Explorer launches a second `alpaca.exe <file>...` (double-clicking an associated track,
//! playlist, skin, or plugin), [`handoff`] writes the resolved paths to the running instance's
//! pipe and returns `true` so the new process exits immediately. Command-line flags (`--dump`,
//! `--bench`, etc.) bypass single-instance forwarding so automated runs stay isolated.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const PIPE_BUF_SIZE: u32 = 65536;
const WAIT_TIMEOUT_MS: u32 = 500;

static OPENED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<String>> {
    OPENED.get_or_init(|| Mutex::new(Vec::new()))
}

fn pipe_name() -> String {
    let raw = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    let suffix = if clean.is_empty() { "user" } else { &clean };
    format!(r"\\.\pipe\alpaca-open-v1-{suffix}")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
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

/// If another Alpaca instance is already running for this user, forwards `args` to it and
/// returns `true`. Launches with `--` flags bypass handoff so `--dump` and `--bench` stay
/// independent.
pub(crate) fn handoff(args: &[String]) -> bool {
    if args.iter().any(|a| a.starts_with("--")) {
        return false;
    }
    let name = pipe_name();
    let wide_name = wide(&name);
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
    for attempt in 0..4 {
        match OpenOptions::new().write(true).open(&name) {
            Ok(mut pipe) => {
                let _ = pipe.write_all(payload.as_bytes());
                let _ = pipe.flush();
                return true;
            }
            Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && attempt < 3 => unsafe {
                WaitNamedPipeW(wide_name.as_ptr(), WAIT_TIMEOUT_MS);
            },
            Err(_) => return false,
        }
    }
    false
}

/// Starts a background listener on the per-user named pipe and invokes `opened` whenever another
/// Alpaca process forwards files (or asks to bring the window to front).
pub(crate) fn accept_files(opened: Box<dyn Fn() + Send>) {
    let name = pipe_name();
    let _ = std::thread::Builder::new()
        .name("alpaca-ipc".to_string())
        .spawn(move || serve(&name, &opened));
}

/// Returns files forwarded by other Alpaca instances since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    let mut guard = queue()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::take(&mut *guard)
}

fn serve(name: &str, opened: &(dyn Fn() + Send)) {
    let wide_name = wide(name);
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                wide_name.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                PIPE_BUF_SIZE,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            break;
        }
        let connected = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
        let ok = connected != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        if ok {
            let mut data = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let mut read: u32 = 0;
                let got = unsafe {
                    ReadFile(
                        handle,
                        chunk.as_mut_ptr(),
                        chunk.len() as u32,
                        &raw mut read,
                        std::ptr::null_mut(),
                    )
                };
                if got == 0 || read == 0 {
                    break;
                }
                let take = (read as usize).min(MAX_MESSAGE_BYTES.saturating_sub(data.len()));
                data.extend_from_slice(&chunk[..take]);
                if data.len() >= MAX_MESSAGE_BYTES {
                    break;
                }
            }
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
        unsafe {
            DisconnectNamedPipe(handle);
            CloseHandle(handle);
        }
    }
}
