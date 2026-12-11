// SPDX-License-Identifier: GPL-3.0-or-later

//! Conversion between [`alpaca_tags::FileInfo`], [`alpaca_sources::TrackDetail`], radio
//! streams, and [`alpaca_ui::info::InfoDoc`].

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use alpaca_player::Entry;
use alpaca_sources::{ArtworkRole as SrcArtRole, TrackDetail};
use alpaca_tags::{
    channel_layout_label, format_bytes, format_duration, format_khz, ArtOrigin, ArtworkInfo,
    ArtworkRole, EditCapabilities, FileInfo, LyricsInfo, SourceOrigin, SyncedLine, TechnicalInfo,
    TrackStats,
};
use alpaca_ui::info::{InfoArt, InfoDoc, InfoField, InfoLyricLine, InfoLyrics};
use alpaca_ui::paint::Picture;

/// Core tag definitions in canonical order: `(key, label, compact_half_width)`.
const CORE_FIELDS: &[(&str, &str, bool)] = &[
    ("title", "Title", false),
    ("artist", "Artist", false),
    ("album", "Album", false),
    ("albumartist", "Album Artist", false),
    ("track", "Track", true),
    ("tracktotal", "Track Total", true),
    ("disc", "Disc", true),
    ("disctotal", "Disc Total", true),
    ("year", "Year", true),
    ("genre", "Genre", true),
    ("composer", "Composer", false),
    ("comment", "Comment", false),
];

/// Extended tag definitions shown when populated or offered via `"+ Add field"`.
const EXTENDED_FIELDS: &[(&str, &str, bool)] = &[
    ("bpm", "BPM", true),
    ("key", "Key", true),
    ("mood", "Mood", false),
    ("grouping", "Grouping", false),
    ("label", "Label", false),
    ("isrc", "ISRC", false),
    ("copyright", "Copyright", false),
    ("conductor", "Conductor", false),
    ("remixer", "Remixer", false),
    ("lyricist", "Lyricist", false),
    ("subtitle", "Subtitle", false),
    ("catalognumber", "Catalog #", false),
    ("barcode", "Barcode", false),
    ("originalyear", "Original Year", true),
    ("producer", "Producer", false),
    ("engineer", "Engineer", false),
    ("musicbrainz_trackid", "MusicBrainz Track", false),
    ("musicbrainz_albumid", "MusicBrainz Album", false),
    ("musicbrainz_artistid", "MusicBrainz Artist", false),
];

/// Converts a [`TrackDetail`] from a music source into the unified [`FileInfo`] model.
pub(crate) fn file_info_from_source(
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
            role: map_source_role(a.role),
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
    let capabilities = EditCapabilities {
        editable_fields: caps.editable_fields,
        can_edit_custom_tags: false,
        can_edit_lyrics: caps.can_edit_lyrics,
        can_edit_artwork: caps.can_edit_artwork,
        can_rate: caps.can_rate,
        can_favorite: caps.can_favorite,
        read_only_reason,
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
        capabilities,
    }
}

/// Builds a read-only [`FileInfo`] for a radio stream or unread playlist fallback entry.
pub(crate) fn file_info_from_entry(entry: &Entry, is_radio: bool) -> FileInfo {
    let info = &entry.info;
    let location = entry.path.to_string_lossy().into_owned();
    let mut tags = info.tags.clone();
    if !tags.contains_key("title") && !entry.title.is_empty() {
        tags.insert("title".into(), entry.title.clone());
    }
    let raw_tags = tags.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let source = if is_radio {
        SourceOrigin::RadioStream {
            url: location.clone(),
        }
    } else {
        SourceOrigin::LocalFile
    };
    FileInfo {
        location,
        display_name: entry.title.clone(),
        source,
        tags,
        raw_tags,
        lyrics: None,
        artworks: Vec::new(),
        technical: TechnicalInfo {
            codec: info.codec.to_uppercase(),
            bitrate_kbps: info.bitrate_kbps.max(0) as u32,
            sample_rate: info.sample_rate,
            channels: info.channels,
            channel_layout: channel_layout_label(info.channels),
            length_ms: info.length_ms,
            ..TechnicalInfo::default()
        },
        stats: TrackStats::default(),
        capabilities: EditCapabilities::read_only(if is_radio {
            "Radio streams are read-only"
        } else {
            "Loading file details…"
        }),
    }
}

/// Converts a unified [`FileInfo`] into an [`InfoDoc`] for `alpaca-ui`, decoding embedded
/// and sidecar artwork bytes into `Picture` previews.
pub(crate) fn to_info_doc(
    info: &FileInfo,
    window_title: &str,
    nav: Option<(usize, usize)>,
    loading: bool,
) -> InfoDoc {
    let title = info.title_or_name().to_string();
    let subtitle = build_subtitle(&info.tags);
    let source_badge = match &info.source {
        SourceOrigin::LocalFile => "Local File".to_string(),
        SourceOrigin::MusicSource { name, .. } => name.clone(),
        SourceOrigin::RadioStream { .. } => "Radio Stream".to_string(),
    };

    let editable_set = &info.capabilities.editable_fields;
    let can_edit_key = |k: &str| editable_set.iter().any(|e| e == k);

    let mut fields = Vec::new();
    let mut seen_keys = Vec::new();
    for &(key, label, compact) in CORE_FIELDS {
        seen_keys.push(key);
        fields.push(InfoField {
            key: key.into(),
            label: label.into(),
            value: info.tags.get(key).cloned().unwrap_or_default(),
            extended: false,
            editable: can_edit_key(key),
            compact,
        });
    }
    for &(key, label, compact) in EXTENDED_FIELDS {
        seen_keys.push(key);
        let val = info.tags.get(key).cloned().unwrap_or_default();
        if !val.is_empty() {
            fields.push(InfoField {
                key: key.into(),
                label: label.into(),
                value: val,
                extended: true,
                editable: can_edit_key(key) || info.capabilities.can_edit_custom_tags,
                compact,
            });
        }
    }
    // Any extra custom tags present in the file
    for (key, val) in &info.tags {
        if seen_keys.contains(&key.as_str()) || val.is_empty() {
            continue;
        }
        fields.push(InfoField {
            key: key.clone(),
            label: title_case_key(key),
            value: val.clone(),
            extended: true,
            editable: info.capabilities.can_edit_custom_tags,
            compact: false,
        });
    }

    let addable_fields: Vec<(String, String)> = EXTENDED_FIELDS
        .iter()
        .filter(|&&(k, _, _)| {
            (can_edit_key(k) || info.capabilities.can_edit_custom_tags)
                && info.tags.get(k).is_none_or(String::is_empty)
        })
        .take(10)
        .map(|&(k, lbl, _)| (k.into(), lbl.into()))
        .collect();

    let artworks = info.artworks.iter().map(to_info_art).collect();
    let lyrics = info.lyrics.as_ref().map(to_info_lyrics);
    let (tech_specs, loudness_specs) = build_tech_specs(&info.technical);

    let location = if info.technical.server_path.is_empty() {
        info.location.clone()
    } else {
        info.technical.server_path.clone()
    };
    let can_reveal =
        matches!(info.source, SourceOrigin::LocalFile) && Path::new(&info.location).exists();

    let (nav_label, can_prev, can_next) = match nav {
        Some((idx, total)) if total > 1 => {
            (format!("{} / {total}", idx + 1), idx > 0, idx + 1 < total)
        }
        _ => (String::new(), false, false),
    };

    InfoDoc {
        window_title: window_title.to_string(),
        title,
        subtitle,
        quality_pills: info.quality_pills(),
        source_badge,
        nav_label,
        can_prev,
        can_next,
        loading,
        fields,
        addable_fields,
        artworks,
        lyrics,
        tech_specs,
        loudness_specs,
        tag_formats: info.technical.tag_formats.clone(),
        location,
        can_reveal,
        raw_tags: info.raw_tags.clone(),
        play_count: info.stats.play_count,
        rating: info.stats.rating,
        favorite: info.stats.favorite,
        can_edit_tags: !info.capabilities.editable_fields.is_empty(),
        can_edit_lyrics: info.capabilities.can_edit_lyrics,
        can_edit_artwork: info.capabilities.can_edit_artwork,
        can_guess_filename: matches!(info.source, SourceOrigin::LocalFile)
            && !info.capabilities.editable_fields.is_empty(),
        can_rate: info.capabilities.can_rate,
        can_favorite: info.capabilities.can_favorite,
        read_only_reason: info.capabilities.read_only_reason.clone(),
    }
}

/// Decodes raw image bytes into a square `Picture` preview (up to `max_side` px).
pub(crate) fn decode_preview(bytes: &[u8], max_side: i32) -> Option<Arc<Picture>> {
    if bytes.is_empty() {
        return None;
    }
    let read = alpaca_skin::host::read_picture(bytes)?;
    let pic = Picture {
        w: read.w,
        h: read.h,
        pixels: read.argb,
    };
    let scaled = if read.w.max(read.h) > max_side {
        pic.square(max_side)?
    } else {
        pic
    };
    Some(Arc::new(scaled))
}

/// Builds a concise artwork metadata string (e.g. `"1200 × 1200 · JPEG · 412 KB"`).
pub(crate) fn art_details_string(
    mime: &str,
    w: u32,
    h: u32,
    size_bytes: u64,
    desc: &str,
) -> String {
    let mut parts = Vec::new();
    if w > 0 && h > 0 {
        parts.push(format!("{w} × {h}"));
    }
    if !mime.is_empty() {
        let short = mime
            .strip_prefix("image/")
            .unwrap_or(mime)
            .to_ascii_uppercase();
        parts.push(short);
    }
    if size_bytes > 0 {
        parts.push(format_bytes(size_bytes));
    }
    if !desc.is_empty() {
        parts.push(desc.to_string());
    }
    parts.join(" · ")
}

/// Maps a UI role key (`"front"`, `"back"`, `"disc"`, …) to [`ArtworkRole`].
pub(crate) fn role_from_key(key: &str) -> ArtworkRole {
    match key {
        "front" => ArtworkRole::FrontCover,
        "back" => ArtworkRole::BackCover,
        "disc" => ArtworkRole::Disc,
        "leaflet" => ArtworkRole::Leaflet,
        "artist" => ArtworkRole::Artist,
        "backdrop" => ArtworkRole::Backdrop,
        "banner" => ArtworkRole::Banner,
        "logo" => ArtworkRole::Logo,
        "illustration" => ArtworkRole::Illustration,
        _ => ArtworkRole::Other,
    }
}

fn role_to_key(role: ArtworkRole) -> &'static str {
    match role {
        ArtworkRole::FrontCover => "front",
        ArtworkRole::BackCover => "back",
        ArtworkRole::Disc => "disc",
        ArtworkRole::Leaflet => "leaflet",
        ArtworkRole::Artist => "artist",
        ArtworkRole::Backdrop => "backdrop",
        ArtworkRole::Banner => "banner",
        ArtworkRole::Logo => "logo",
        ArtworkRole::Illustration => "illustration",
        ArtworkRole::Other => "other",
    }
}

fn map_source_role(role: SrcArtRole) -> ArtworkRole {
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

fn to_info_art(art: &ArtworkInfo) -> InfoArt {
    let origin_label = match art.origin {
        ArtOrigin::Embedded => "Embedded",
        ArtOrigin::Sidecar => "Folder",
        ArtOrigin::Source => "Source",
    };
    let picture = decode_preview(&art.bytes, 432);
    InfoArt {
        id: art.id.clone(),
        role_key: role_to_key(art.role).into(),
        role_label: art.role.label().into(),
        origin_label: origin_label.into(),
        embedded: art.origin == ArtOrigin::Embedded,
        embedded_index: art.embedded_index,
        details: art_details_string(
            &art.mime,
            art.width,
            art.height,
            art.size_bytes,
            &art.description,
        ),
        description: art.description.clone(),
        picture,
    }
}

fn to_info_lyrics(lyrics: &LyricsInfo) -> InfoLyrics {
    let synced_lines = lyrics
        .synced
        .iter()
        .map(|l| {
            let mins = l.time_ms / 60_000;
            let secs = (l.time_ms / 1000) % 60;
            InfoLyricLine {
                stamp: format!("[{mins:02}:{secs:02}]"),
                text: l.text.clone(),
            }
        })
        .collect();
    let plain_lines = lyrics.text.lines().map(str::to_string).collect();
    InfoLyrics {
        editable_text: lyrics.to_editable_text(),
        plain_lines,
        synced_lines,
        origin: lyrics.origin.clone(),
        language: lyrics.language.clone(),
    }
}

fn build_subtitle(tags: &BTreeMap<String, String>) -> String {
    let mut parts = Vec::new();
    if let Some(artist) = tags.get("artist").filter(|s| !s.is_empty()) {
        parts.push(artist.clone());
    }
    if let Some(album) = tags.get("album").filter(|s| !s.is_empty()) {
        if let Some(year) = tags.get("year").filter(|s| !s.is_empty()) {
            parts.push(format!("{album} ({year})"));
        } else {
            parts.push(album.clone());
        }
    } else if let Some(year) = tags.get("year").filter(|s| !s.is_empty()) {
        parts.push(year.clone());
    }
    parts.join(" · ")
}

type SpecList = Vec<(String, String)>;

fn build_tech_specs(t: &TechnicalInfo) -> (SpecList, SpecList) {
    let mut tech = Vec::new();
    push_spec(&mut tech, "Codec", &t.codec);
    push_spec(&mut tech, "Container", &t.container);
    push_spec(&mut tech, "Profile", &t.profile);
    let kbps = if t.bitrate_kbps > 0 {
        t.bitrate_kbps
    } else {
        t.overall_bitrate_kbps
    };
    if kbps > 0 {
        tech.push(("Bitrate".into(), format!("{kbps} kbps")));
    }
    if t.sample_rate > 0 {
        tech.push((
            "Sample Rate".into(),
            format!("{} ({} Hz)", format_khz(t.sample_rate), t.sample_rate),
        ));
    }
    if t.bit_depth > 0 {
        tech.push(("Bit Depth".into(), format!("{}-bit", t.bit_depth)));
    }
    if t.channels > 0 {
        let layout = if t.channel_layout.is_empty() {
            channel_layout_label(t.channels)
        } else {
            t.channel_layout.clone()
        };
        tech.push(("Channels".into(), format!("{} ({layout})", t.channels)));
    }
    if t.length_ms > 0 {
        tech.push(("Duration".into(), format_duration(t.length_ms)));
    }
    if t.file_size > 0 {
        tech.push(("File Size".into(), format_bytes(t.file_size)));
    }
    push_spec(&mut tech, "Encoder", &t.encoder);

    let mut loud = Vec::new();
    push_spec(&mut loud, "Track Gain", &t.replay_gain_track);
    push_spec(&mut loud, "Track Peak", &t.replay_gain_track_peak);
    push_spec(&mut loud, "Album Gain", &t.replay_gain_album);
    push_spec(&mut loud, "Album Peak", &t.replay_gain_album_peak);

    (tech, loud)
}

fn push_spec(out: &mut Vec<(String, String)>, label: &str, val: &str) {
    if !val.is_empty() {
        out.push((label.into(), val.to_string()));
    }
}

fn set_if_non_empty(map: &mut BTreeMap<String, String>, key: &str, val: &str) {
    let trimmed = val.trim();
    if !trimmed.is_empty() {
        map.entry(key.to_string())
            .or_insert_with(|| trimmed.to_string());
    }
}

fn title_case_key(key: &str) -> String {
    key.split(['_', '-', ' '])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
