// SPDX-License-Identifier: GPL-3.0-or-later

//! Extensible audio format backend registry (`TagBackend` + `TagRegistry`).
//!
//! Ships with `LoftyBackend` (full read/write across MP3, FLAC, MP4/M4A/ALAC, Ogg
//! Vorbis/Opus/Speex, WAV, AIFF, `WavPack`, APE, Musepack, AAC) and a read-only
//! `SymphoniaBackend` fallback, plus automatic sidecar `.lrc` lyrics and folder artwork
//! enrichment. Additional custom formats (e.g. DSD, tracker modules, MIDI, CUE) can be
//! plugged in by implementing [`TagBackend`] and calling [`TagRegistry::register`].

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::image_meta;
use crate::info::{
    channel_layout_label, ArtOrigin, ArtworkInfo, ArtworkRole, EditCapabilities, FileInfo,
    FormatInfo, SourceOrigin, TagEdit, TechnicalInfo,
};
use crate::lofty_backend::LoftyBackend;
use crate::sidecar;

/// A pluggable metadata reader/writer for one or more audio file formats.
pub trait TagBackend: Send + Sync {
    /// Short backend name (e.g. `"lofty"`, `"symphonia"`).
    fn name(&self) -> &'static str;

    /// Formats this backend can handle.
    fn formats(&self) -> Vec<FormatInfo>;

    /// Fast pre-check for whether this backend should attempt `path`.
    fn supports_path(&self, path: &Path) -> bool;

    /// Inspects `path` and returns its embedded metadata, artwork, lyrics, and technical specs.
    ///
    /// # Errors
    /// Returns a human-readable reason if this backend cannot parse `path`.
    fn inspect(&self, path: &Path) -> Result<FileInfo, String>;

    /// Writes `edit` back to `path` while preserving untouched tags and pictures.
    ///
    /// # Errors
    /// Returns a human-readable reason if writing is unsupported or fails.
    fn write(&self, path: &Path, edit: &TagEdit) -> Result<(), String>;
}

/// Read-only fallback backend backed by `symphonia` (handles unusual files or containers
/// not matched by `lofty`, such as WAV files prefixed with raw `ID3v2` headers).
pub struct SymphoniaBackend;

impl TagBackend for SymphoniaBackend {
    fn name(&self) -> &'static str {
        "symphonia"
    }

    fn formats(&self) -> Vec<FormatInfo> {
        vec![FormatInfo {
            id: "symphonia-fallback".into(),
            name: "Additional Symphonia Containers".into(),
            extensions: vec![
                "mp3".into(),
                "flac".into(),
                "wav".into(),
                "ogg".into(),
                "m4a".into(),
                "mp4".into(),
                "aac".into(),
                "aiff".into(),
                "aif".into(),
            ],
            can_read: true,
            can_write: false,
            supports_artwork: true,
            supports_lyrics: false,
        }]
    }

    fn supports_path(&self, _path: &Path) -> bool {
        true
    }

    fn inspect(&self, path: &Path) -> Result<FileInfo, String> {
        let basic = crate::read(path)?;
        let mut artworks = Vec::new();
        if let Some(pic) = crate::picture(path) {
            let (w, h) = image_meta::dimensions(&pic.bytes).unwrap_or((0, 0));
            let mime = if pic.kind.is_empty() {
                image_meta::sniff_mime(&pic.bytes).to_string()
            } else {
                pic.kind
            };
            artworks.push(ArtworkInfo {
                id: "emb:0".into(),
                role: ArtworkRole::FrontCover,
                origin: ArtOrigin::Embedded,
                mime,
                width: w,
                height: h,
                size_bytes: pic.bytes.len() as u64,
                description: String::new(),
                path: None,
                embedded_index: Some(0),
                bytes: pic.bytes,
            });
        }
        let raw_tags: Vec<(String, String)> = basic
            .named
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let display_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let technical = TechnicalInfo {
            codec: basic.codec.to_uppercase(),
            container: path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_uppercase(),
            sample_rate: basic.sample_rate,
            channels: basic.channels,
            channel_layout: channel_layout_label(basic.channels),
            length_ms: basic.length_ms,
            ..TechnicalInfo::default()
        };
        Ok(FileInfo {
            location: path.to_string_lossy().into_owned(),
            display_name,
            source: SourceOrigin::LocalFile,
            tags: basic.named,
            raw_tags,
            lyrics: None,
            artworks,
            technical,
            stats: crate::info::TrackStats::default(),
            capabilities: EditCapabilities::read_only(
                "This file's container is read-only with the fallback reader",
            ),
        })
    }

    fn write(&self, _path: &Path, _edit: &TagEdit) -> Result<(), String> {
        Err("Read-only fallback backend cannot write tags".into())
    }
}

/// Ordered registry of [`TagBackend`] implementations.
pub struct TagRegistry {
    backends: Vec<Box<dyn TagBackend>>,
}

impl Default for TagRegistry {
    fn default() -> Self {
        Self::default_registry()
    }
}

impl TagRegistry {
    /// Creates an empty registry.
    pub fn empty() -> Self {
        Self {
            backends: Vec::new(),
        }
    }

    /// Creates the default registry (`LoftyBackend` first, `SymphoniaBackend` fallback).
    pub fn default_registry() -> Self {
        let mut reg = Self::empty();
        reg.register(Box::new(LoftyBackend));
        reg.register(Box::new(SymphoniaBackend));
        reg
    }

    /// Registers an additional backend at the front (highest priority) or end.
    pub fn register(&mut self, backend: Box<dyn TagBackend>) {
        self.backends.push(backend);
    }

    /// Registers a custom backend ahead of the built-in backends so it can override or extend
    /// format handling.
    pub fn register_priority(&mut self, backend: Box<dyn TagBackend>) {
        self.backends.insert(0, backend);
    }

    /// Lists all formats known to registered backends (deduplicated by format id).
    pub fn supported_formats(&self) -> Vec<FormatInfo> {
        let mut out: Vec<FormatInfo> = Vec::new();
        for backend in &self.backends {
            for fmt in backend.formats() {
                if !out.iter().any(|existing| existing.id == fmt.id) {
                    out.push(fmt);
                }
            }
        }
        out
    }

    /// Inspects a local audio file: probes metadata, merges filesystem stats, discovers sidecar
    /// `.lrc` lyrics and folder artwork (`cover`, `back`, `disc`, `booklet`, etc.), and detects
    /// file writability.
    ///
    /// # Errors
    /// Returns a human-readable reason if no backend could inspect `path`.
    pub fn inspect(&self, path: &Path) -> Result<FileInfo, String> {
        let mut last_err = String::from("No registered backend could read this file");
        let mut info = None;
        for backend in &self.backends {
            if !backend.supports_path(path) {
                continue;
            }
            match backend.inspect(path) {
                Ok(parsed) => {
                    info = Some(parsed);
                    break;
                }
                Err(e) => last_err = e,
            }
        }
        let mut info = info.ok_or(last_err)?;

        // Enrich with exact codec name from symphonia when lofty only knows container (e.g. MP4)
        if info.technical.codec == "AAC / ALAC" || info.technical.sample_rate == 0 {
            if let Ok(sym) = crate::read(path) {
                if !sym.codec.is_empty() {
                    info.technical.codec = sym.codec.to_uppercase();
                }
                if info.technical.sample_rate == 0 {
                    info.technical.sample_rate = sym.sample_rate;
                }
                if info.technical.channels == 0 {
                    info.technical.channels = sym.channels;
                    info.technical.channel_layout = channel_layout_label(sym.channels);
                }
                if info.technical.length_ms == 0 {
                    info.technical.length_ms = sym.length_ms;
                }
            }
        }

        // Filesystem metadata + read-only check
        if let Ok(meta) = fs::metadata(path) {
            info.technical.file_size = meta.len();
            if let Ok(modified) = meta.modified() {
                if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                    info.technical.modified_unix = dur.as_secs();
                }
            }
            if meta.permissions().readonly() && info.capabilities.can_edit_anything() {
                info.capabilities = EditCapabilities::read_only("File is read-only on disk");
            }
        }

        // Fallback bitrate estimate from file_size / duration if container didn't report one
        if info.technical.bitrate_kbps == 0
            && info.technical.overall_bitrate_kbps == 0
            && info.technical.file_size > 0
            && info.technical.length_ms > 0
        {
            info.technical.overall_bitrate_kbps =
                ((info.technical.file_size * 8) / (info.technical.length_ms as u64)) as u32;
        }

        // Sidecar lyrics if none embedded
        if info.lyrics.is_none() {
            info.lyrics = sidecar::find_lyrics(path);
        }

        // Discover sidecar folder artwork (front, back, disc, booklet, etc.)
        let folder_art = sidecar::find_folder_artwork(path);
        info.artworks.extend(folder_art);

        Ok(info)
    }

    /// Writes `edit` to `path` using the first writable matching backend and returns the
    /// refreshed [`FileInfo`].
    ///
    /// # Errors
    /// Returns a human-readable reason if writing fails or no backend can write `path`.
    pub fn write(&self, path: &Path, edit: &TagEdit) -> Result<FileInfo, String> {
        if edit.is_empty() {
            return self.inspect(path);
        }
        let mut last_err = String::from("No registered backend can write this file format");
        for backend in &self.backends {
            if !backend.supports_path(path) {
                continue;
            }
            match backend.write(path, edit) {
                Ok(()) => return self.inspect(path),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }
}
