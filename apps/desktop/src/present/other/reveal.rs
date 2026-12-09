// SPDX-License-Identifier: GPL-3.0-or-later

//! Shows a file or folder in the desktop's file manager (`org.freedesktop.FileManager1`),
//! falling back to `xdg-open` on the parent directory (or directory itself).

use std::path::{Component, Path, PathBuf};

/// Shows `file` in its folder. Uses `org.freedesktop.FileManager1.ShowItems` on a worker
/// thread so D-Bus activation never stalls the UI, falling back to `xdg-open` on failure.
pub(crate) fn reveal(file: &Path) {
    let owned = file.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("reveal".into())
        .spawn(move || reveal_sync(&owned));
    if spawned.is_err() {
        reveal_sync(file);
    }
}

fn reveal_sync(file: &Path) {
    if let Some(uri) = path_to_uri(file) {
        if show_items(&uri).is_ok() {
            return;
        }
    }
    let fallback = fallback_target(file);
    super::super::run(super::super::OPEN, &fallback);
}

fn show_items(uri: &str) -> zbus::Result<()> {
    zbus::block_on(async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(&[uri][..], ""),
        )
        .await?;
        Ok(())
    })
}

/// What `xdg-open` opens when `org.freedesktop.FileManager1` is unavailable: `file` itself
/// when it is a directory, else its parent directory (or `file` when no non-empty parent exists).
fn fallback_target(file: &Path) -> PathBuf {
    if file.is_dir() {
        return file.to_path_buf();
    }
    file.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| {
            std::path::absolute(file)
                .ok()
                .and_then(|abs| abs.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| file.to_path_buf())
        })
}

/// Converts `path` into a `file://` URI, resolving relative paths and `.` / `..` segments
/// lexically without dereferencing symlinks.
fn path_to_uri(path: &Path) -> Option<String> {
    let abs = std::path::absolute(path).ok()?;
    let clean = normalize_lexical(&abs);
    let bytes = clean.as_os_str().as_encoded_bytes();
    if bytes.is_empty() || bytes[0] != b'/' {
        return None;
    }
    Some(encode_file_uri(bytes))
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = out.pop();
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from("/")
    } else {
        out
    }
}

fn encode_file_uri(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut uri = String::from("file://");
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(char::from(b));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[(b >> 4) as usize]));
            uri.push(char::from(HEX[(b & 0x0F) as usize]));
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{fallback_target, path_to_uri};

    #[test]
    fn paths_become_percent_encoded_file_uris() {
        assert_eq!(
            path_to_uri(Path::new("/home/user/Music/01 - Café #1 (100%) [FLAC]?.mp3")).as_deref(),
            Some("file:///home/user/Music/01%20-%20Caf%C3%A9%20%231%20%28100%25%29%20%5BFLAC%5D%3F.mp3")
        );
        assert_eq!(
            path_to_uri(Path::new("/home/user/./Music/../Music/a.flac")).as_deref(),
            Some("file:///home/user/Music/a.flac")
        );
        assert_eq!(path_to_uri(Path::new("/")), Some("file:///".to_string()));
    }

    #[test]
    fn fallback_targets_parent_for_files_and_self_for_dirs() {
        assert_eq!(
            fallback_target(Path::new("/tmp/alpaca-nonexistent-file.mp3")),
            Path::new("/tmp")
        );
        let dir = std::env::temp_dir();
        assert_eq!(fallback_target(&dir), dir);
        let bare = fallback_target(Path::new("alpaca-bare-name.mp3"));
        assert!(bare.is_absolute());
    }
}
