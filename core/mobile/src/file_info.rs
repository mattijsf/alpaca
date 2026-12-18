// SPDX-License-Identifier: GPL-3.0-or-later

//! Unified mobile File Info inspection, multi-slot artwork retrieval, and metadata editing
//! across local files, built-in/plugin music sources, and internet radio streams.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use alpaca_sources::{
    ArtworkRole as SrcArtRole, MusicSource, TrackDetail, TrackEdit as SourceEdit,
};
use alpaca_tags::{
    channel_layout_label, ArtOrigin, ArtworkInfo, ArtworkRole, EditCapabilities, FileInfo,
    FormatInfo, LyricsInfo, SourceOrigin, SyncedLine, TagEdit, TechnicalInfo, TrackStats,
};

/// Inspects any track location (local path, `source:<id>/<track>`, `<id>:<track>`, or radio URL).
///
/// # Errors
/// Returns a human-readable error if the file or source track cannot be inspected.
pub fn inspect_location(
    location: &str,
    sources: &[Arc<dyn MusicSource>],
) -> Result<FileInfo, String> {
    if let Some((src_id, track_id)) = split_source_location(location) {
        let source = sources
            .iter()
            .find(|s| s.id() == src_id)
            .ok_or_else(|| format!("Music source '{src_id}' is not configured"))?;
        let detail = source.track_detail(&track_id)?;
        return Ok(from_source_detail(
            location,
            &src_id,
            source.name(),
            &track_id,
            detail,
        ));
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(FileInfo {
            location: location.to_string(),
            display_name: location.to_string(),
            source: SourceOrigin::RadioStream {
                url: location.to_string(),
            },
            capabilities: EditCapabilities::read_only("Radio streams are read-only"),
            ..FileInfo::default()
        });
    }
    alpaca_tags::inspect(Path::new(location))
}

/// Fetches raw image bytes for artwork slot `art_id` of `location`.
///
/// # Errors
/// Returns a human-readable error if no matching artwork exists or cannot be loaded.
pub fn artwork_bytes(
    location: &str,
    art_id: &str,
    sources: &[Arc<dyn MusicSource>],
) -> Result<Vec<u8>, String> {
    if let Some((src_id, track_id)) = split_source_location(location) {
        let source = sources
            .iter()
            .find(|s| s.id() == src_id)
            .ok_or_else(|| format!("Music source '{src_id}' is not configured"))?;
        let data = source.artwork(&track_id, art_id)?;
        return Ok(data.bytes);
    }
    let info = alpaca_tags::inspect(Path::new(location))?;
    let slot = if art_id.is_empty() {
        info.artworks.first()
    } else {
        info.artworks.iter().find(|a| a.id == art_id)
    }
    .ok_or_else(|| "Artwork slot not found".to_string())?;
    if slot.bytes.is_empty() {
        return Err("Artwork slot has no image data".into());
    }
    Ok(slot.bytes.clone())
}

/// Applies `edit` to `location` (local audio file or editable music source track) and returns
/// the refreshed [`FileInfo`].
///
/// # Errors
/// Returns a human-readable error if editing is unsupported or saving fails.
pub fn save_edit(
    location: &str,
    edit: &TagEdit,
    sources: &[Arc<dyn MusicSource>],
) -> Result<FileInfo, String> {
    if let Some((src_id, track_id)) = split_source_location(location) {
        let source = sources
            .iter()
            .find(|s| s.id() == src_id)
            .ok_or_else(|| format!("Music source '{src_id}' is not configured"))?;
        let src_edit = SourceEdit {
            fields: edit.fields.clone(),
            lyrics: edit.lyrics.clone(),
            rating: edit.rating,
            favorite: edit.favorite,
        };
        let detail = source.update_track(&track_id, &src_edit)?;
        return Ok(from_source_detail(
            location,
            &src_id,
            source.name(),
            &track_id,
            detail,
        ));
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Err("Radio streams are read-only".into());
    }
    alpaca_tags::write(Path::new(location), edit)
}

/// Guesses tags from a local file's filename and parent folders.
pub fn guess_filename_tags(location: &str) -> BTreeMap<String, String> {
    alpaca_tags::guess_from_filename(Path::new(location))
}

/// Lists all audio formats supported by `alpaca-tags`.
pub fn supported_formats() -> Vec<FormatInfo> {
    alpaca_tags::supported_formats()
}

fn split_source_location(location: &str) -> Option<(String, String)> {
    if let Some((src, track)) = alpaca_sources::parts(Path::new(location)) {
        return Some((src, track));
    }
    // Mobile library also uses `<scheme>:<track_id>` (e.g. `jellyfin:t:123`, `subsonic:t:42`)
    let (scheme, rest) = location.split_once(':')?;
    if matches!(scheme, "http" | "https" | "file" | "content")
        || scheme.len() <= 1
        || rest.is_empty()
    {
        return None;
    }
    Some((scheme.to_string(), rest.to_string()))
}

fn from_source_detail(
    location: &str,
    source_id: &str,
    source_name: &str,
    track_id: &str,
    detail: TrackDetail,
) -> FileInfo {
    let mut tags = detail.tags;
    let t = &detail.track;
    set_if_non_empty(&mut tags, "title", &t.title);
    set_if_non_empty(&mut tags, "artist", &t.artist);
    set_if_non_empty(&mut tags, "album", &t.album);
    set_if_non_empty(&mut tags, "albumartist", &t.album_artist);
    set_if_non_empty(&mut tags, "genre", &t.genre);
    if t.number > 0 {
        tags.entry("track".into())
            .or_insert_with(|| t.number.to_string());
    }
    if t.disc > 0 {
        tags.entry("disc".into())
            .or_insert_with(|| t.disc.to_string());
    }
    if t.year > 0 {
        tags.entry("year".into())
            .or_insert_with(|| t.year.to_string());
    }

    let raw_tags = tags.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let lyrics = detail.lyrics.filter(|l| !l.is_empty()).map(|l| {
        let synced: Vec<SyncedLine> = l
            .synced
            .into_iter()
            .map(|s| SyncedLine {
                time_ms: s.time_ms,
                text: s.text,
            })
            .collect();
        let is_synced = !synced.is_empty();
        LyricsInfo {
            text: l.text,
            synced,
            language: l.language,
            origin: l.origin,
            is_synced,
        }
    });

    let artworks = detail
        .artworks
        .into_iter()
        .map(|a| ArtworkInfo {
            id: a.id,
            role: map_role(a.role),
            origin: ArtOrigin::Source,
            mime: a.mime,
            width: a.width,
            height: a.height,
            size_bytes: a.size_bytes,
            description: a.description,
            path: None,
            embedded_index: None,
            bytes: Vec::new(),
        })
        .collect();

    let tech = detail.technical;
    let technical = TechnicalInfo {
        codec: tech.codec.to_uppercase(),
        container: tech.container.to_uppercase(),
        bitrate_kbps: tech.bitrate_kbps,
        sample_rate: tech.sample_rate,
        bit_depth: tech.bit_depth,
        channels: tech.channels,
        channel_layout: channel_layout_label(tech.channels),
        length_ms: if tech.length_ms > 0 {
            tech.length_ms
        } else {
            t.length_ms
        },
        file_size: tech.file_size,
        encoder: tech.encoder,
        replay_gain_track: tech.replay_gain_track,
        replay_gain_album: tech.replay_gain_album,
        replay_gain_track_peak: tech.replay_gain_track_peak,
        replay_gain_album_peak: tech.replay_gain_album_peak,
        server_path: tech.server_path,
        ..TechnicalInfo::default()
    };

    let caps = detail.capabilities;
    let read_only_reason = if caps.can_edit_anything() {
        String::new()
    } else {
        format!("{source_name} tracks are read-only")
    };

    FileInfo {
        location: location.to_string(),
        display_name: t.title.clone(),
        source: SourceOrigin::MusicSource {
            id: source_id.to_string(),
            name: source_name.to_string(),
            track_id: track_id.to_string(),
        },
        tags,
        raw_tags,
        lyrics,
        artworks,
        technical,
        stats: TrackStats {
            play_count: detail.stats.play_count,
            rating: detail.stats.rating,
            favorite: detail.stats.favorite,
        },
        capabilities: EditCapabilities {
            editable_fields: caps.editable_fields,
            can_edit_custom_tags: false,
            can_edit_lyrics: caps.can_edit_lyrics,
            can_edit_artwork: caps.can_edit_artwork,
            can_rate: caps.can_rate,
            can_favorite: caps.can_favorite,
            read_only_reason,
        },
    }
}

fn map_role(role: SrcArtRole) -> ArtworkRole {
    match role {
        SrcArtRole::FrontCover => ArtworkRole::FrontCover,
        SrcArtRole::BackCover => ArtworkRole::BackCover,
        SrcArtRole::Disc => ArtworkRole::Disc,
        SrcArtRole::Leaflet => ArtworkRole::Leaflet,
        SrcArtRole::Artist => ArtworkRole::Artist,
        SrcArtRole::Backdrop => ArtworkRole::Backdrop,
        SrcArtRole::Banner => ArtworkRole::Banner,
        SrcArtRole::Logo => ArtworkRole::Logo,
        SrcArtRole::Illustration => ArtworkRole::Illustration,
        SrcArtRole::Other => ArtworkRole::Other,
    }
}

fn set_if_non_empty(map: &mut BTreeMap<String, String>, key: &str, val: &str) {
    let trimmed = val.trim();
    if !trimmed.is_empty() {
        map.entry(key.to_string())
            .or_insert_with(|| trimmed.to_string());
    }
}

impl alpaca_tags::FileInfoPort for crate::AlpacaMobile {
    fn inspect_file(&self, location: &str) -> Result<FileInfo, String> {
        inspect_location(location, &self.sources.handles())
    }

    fn artwork(&self, location: &str, id: &str) -> Result<Vec<u8>, String> {
        artwork_bytes(location, id, &self.sources.handles())
    }

    fn save(&self, location: &str, edit: &TagEdit) -> Result<FileInfo, String> {
        save_edit(location, edit, &self.sources.handles())
    }
}
