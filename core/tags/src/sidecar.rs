// SPDX-License-Identifier: GPL-3.0-or-later

//! Sidecar lyrics (`.lrc`, `.txt`) and folder artwork (`cover`, `front`, `back`, `disc`,
//! `booklet`, `folder`, `artist`, etc.) discovery beside a local audio file.

use std::fs;
use std::path::Path;

use crate::image_meta;
use crate::info::{lyrics_from_text, ArtOrigin, ArtworkInfo, ArtworkRole, LyricsInfo};

/// Maximum sidecar lyrics file size read (512 KB).
const MAX_LYRICS_BYTES: u64 = 512 * 1024;
/// Maximum sidecar artwork image size read (24 MB).
const MAX_ART_BYTES: u64 = 24 * 1024 * 1024;

/// Looks for a sidecar `.lrc` or `.txt` lyrics file matching `audio_path`'s stem.
pub(crate) fn find_lyrics(audio_path: &Path) -> Option<LyricsInfo> {
    for (ext, origin) in [("lrc", "Sidecar .lrc"), ("txt", "Sidecar .txt")] {
        let candidate = audio_path.with_extension(ext);
        let Ok(meta) = fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_LYRICS_BYTES {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&candidate) {
            if let Some(info) = lyrics_from_text(&raw, String::new(), origin.into()) {
                return Some(info);
            }
        }
    }
    None
}

/// Discovers folder artwork files beside `audio_path` (front, back, disc, booklet, artist, etc.)
/// ordered by role priority.
pub(crate) fn find_folder_artwork(audio_path: &Path) -> Vec<ArtworkInfo> {
    let Some(dir) = audio_path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(u8, String, ArtworkInfo)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let ext_lower = ext.to_ascii_lowercase();
        if !matches!(ext_lower.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some((priority, role)) = classify_art_name(&stem.to_ascii_lowercase()) else {
            continue;
        };
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() == 0 || meta.len() > MAX_ART_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let mime = image_meta::sniff_mime(&bytes);
        if mime.is_empty() {
            continue;
        }
        let (width, height) = image_meta::dimensions(&bytes).unwrap_or((0, 0));
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
            .to_string();
        found.push((
            priority,
            file_name.to_ascii_lowercase(),
            ArtworkInfo {
                id: format!("sidecar:{file_name}"),
                role,
                origin: ArtOrigin::Sidecar,
                mime: mime.to_string(),
                width,
                height,
                size_bytes: bytes.len() as u64,
                description: file_name.clone(),
                path: Some(path.to_string_lossy().into_owned()),
                embedded_index: None,
                bytes,
            },
        ));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    found
        .into_iter()
        .take(12)
        .map(|(_, _, info)| info)
        .collect()
}

fn classify_art_name(stem: &str) -> Option<(u8, ArtworkRole)> {
    match stem {
        "cover" | "front" | "folder" | "album" | "albumart" | "albumartsmall" => {
            Some((0, ArtworkRole::FrontCover))
        }
        "back" | "backcover" | "inlay" | "tray" => Some((1, ArtworkRole::BackCover)),
        "disc" | "cd" | "media" | "vinyl" | "label" => Some((2, ArtworkRole::Disc)),
        "booklet" | "leaflet" | "insert" | "inside" => Some((3, ArtworkRole::Leaflet)),
        "artist" | "band" => Some((4, ArtworkRole::Artist)),
        "backdrop" | "fanart" | "background" => Some((5, ArtworkRole::Backdrop)),
        "banner" => Some((6, ArtworkRole::Banner)),
        "logo" => Some((7, ArtworkRole::Logo)),
        _ if stem.starts_with("front") || stem.starts_with("cover") => {
            Some((0, ArtworkRole::FrontCover))
        }
        _ if stem.starts_with("back") => Some((1, ArtworkRole::BackCover)),
        _ if stem.starts_with("disc") || stem.starts_with("cd") => Some((2, ArtworkRole::Disc)),
        _ if stem.starts_with("booklet")
            || stem.starts_with("leaflet")
            || stem.starts_with("page") =>
        {
            Some((3, ArtworkRole::Leaflet))
        }
        _ => None,
    }
}
