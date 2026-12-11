// SPDX-License-Identifier: GPL-3.0-or-later

//! Rich track detail, multi-slot procedural artwork, synced lyrics, and live in-memory metadata
//! editing for [`crate::DevSynthSource`] so desktop and mobile dev builds can exercise the full
//! `alpaca-sources` v1.3 File Info viewer & editor contract without an external server.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use alpaca_sources::{
    ArtworkData, ArtworkRef, ArtworkRole, EditCapabilities, LyricsInfo, SyncedLine, TechnicalInfo,
    Track, TrackDetail, TrackEdit, TrackStats, SAMPLE_RATE,
};

use crate::songs::{find_song, CoverTheme, SongSpec};

const EDITABLE_FIELDS: &[&str] = &[
    "title", "artist", "album", "genre", "year", "comment", "bpm", "composer",
];

#[derive(Debug, Clone, Default)]
pub(crate) enum LyricsOverride {
    #[default]
    Default,
    Cleared,
    Custom(String),
}

/// In-memory edits for a single dev synth track, shared across dev sessions in the same process.
#[derive(Debug, Clone, Default)]
pub(crate) struct TrackOverride {
    pub(crate) fields: BTreeMap<String, Option<String>>,
    pub(crate) lyrics: LyricsOverride,
    pub(crate) rating: Option<u8>,
    pub(crate) favorite: Option<bool>,
}

fn overrides() -> &'static Mutex<HashMap<String, TrackOverride>> {
    static STORE: OnceLock<Mutex<HashMap<String, TrackOverride>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Applies any edited title/artist/album/genre/year overrides to a catalog [`Track`].
pub(crate) fn apply_track_overrides(mut track: Track) -> Track {
    let Ok(guard) = overrides().lock() else {
        return track;
    };
    let Some(ov) = guard.get(&track.id) else {
        return track;
    };
    if let Some(Some(v)) = ov.fields.get("title") {
        track.title.clone_from(v);
    }
    if let Some(Some(v)) = ov.fields.get("artist") {
        track.artist.clone_from(v);
    }
    if let Some(Some(v)) = ov.fields.get("album") {
        track.album.clone_from(v);
    }
    if let Some(Some(v)) = ov.fields.get("genre") {
        track.genre.clone_from(v);
    }
    if let Some(Some(v)) = ov.fields.get("year") {
        if let Ok(year) = v.trim().parse::<i32>() {
            track.year = year;
        }
    }
    track
}

/// Alternate procedural cover theme used as the Back Cover slot.
pub(crate) fn alternate_theme(theme: CoverTheme) -> CoverTheme {
    match theme {
        CoverTheme::Synthwave => CoverTheme::Electronic,
        CoverTheme::LoFi => CoverTheme::Ambient,
        CoverTheme::Chiptune => CoverTheme::Synthwave,
        CoverTheme::Electronic => CoverTheme::Chiptune,
        CoverTheme::Ambient => CoverTheme::LoFi,
    }
}

/// Builds a rich [`TrackDetail`] for `track_id`, incorporating any in-memory edits.
pub(crate) fn build_detail(
    track_id: &str,
    cover_size: impl Fn(CoverTheme) -> u64,
) -> Result<TrackDetail, String> {
    let spec = find_song(track_id).ok_or_else(|| format!("unknown synth track: {track_id}"))?;
    let ov = overrides()
        .lock()
        .ok()
        .and_then(|g| g.get(spec.id).cloned())
        .unwrap_or_default();

    let track = apply_track_overrides(spec.to_track());
    let mut tags = default_tags(spec, &track);
    for (k, v) in &ov.fields {
        match v {
            Some(val) if !val.trim().is_empty() => {
                tags.insert(k.clone(), val.trim().to_string());
            }
            _ => {
                tags.remove(k);
            }
        }
    }

    let lyrics = match &ov.lyrics {
        LyricsOverride::Cleared => None,
        LyricsOverride::Custom(raw) => parse_lyrics(raw, "Synth Studio (Edited)"),
        LyricsOverride::Default => Some(default_lyrics(spec)),
    };

    let front_bytes = cover_size(spec.cover);
    let back_theme = alternate_theme(spec.cover);
    let back_bytes = cover_size(back_theme);

    let artworks = vec![
        ArtworkRef {
            id: format!("front:{}", spec.id),
            role: ArtworkRole::FrontCover,
            description: format!("{} Front Cover", spec.album),
            mime: "image/png".into(),
            width: 128,
            height: 128,
            size_bytes: front_bytes,
        },
        ArtworkRef {
            id: format!("back:{}", spec.id),
            role: ArtworkRole::BackCover,
            description: format!("{} Liner Variant", spec.album),
            mime: "image/png".into(),
            width: 128,
            height: 128,
            size_bytes: back_bytes,
        },
    ];

    let technical = TechnicalInfo {
        codec: "PCM".into(),
        container: "Procedural Synth Stream".into(),
        bitrate_kbps: 1411,
        sample_rate: SAMPLE_RATE,
        bit_depth: 16,
        channels: 2,
        length_ms: track.length_ms,
        file_size: 0,
        encoder: "Alpaca DevSynth v1".into(),
        server_path: format!("synth://{}/{}", spec.album_id, spec.id),
        replay_gain_track: "-3.50 dB".into(),
        replay_gain_album: "-3.20 dB".into(),
        replay_gain_track_peak: "0.8912".into(),
        replay_gain_album_peak: "0.9140".into(),
    };

    let stats = TrackStats {
        play_count: 3,
        rating: ov.rating.unwrap_or(80),
        favorite: Some(ov.favorite.unwrap_or(false)),
    };

    let capabilities = EditCapabilities {
        editable_fields: EDITABLE_FIELDS.iter().map(|s| (*s).to_string()).collect(),
        can_edit_lyrics: true,
        can_edit_artwork: false,
        can_rate: true,
        can_favorite: true,
    };

    Ok(TrackDetail {
        track,
        tags,
        technical,
        lyrics,
        artworks,
        stats,
        capabilities,
    })
}

/// Fetches the PNG artwork bytes for a `front:<id>` or `back:<id>` slot.
pub(crate) fn fetch_artwork(
    track_id: &str,
    art_id: &str,
    render: impl Fn(CoverTheme) -> Vec<u8>,
) -> Result<ArtworkData, String> {
    let spec = find_song(track_id).ok_or_else(|| format!("unknown synth track: {track_id}"))?;
    let theme = if art_id.starts_with("back:") {
        alternate_theme(spec.cover)
    } else {
        spec.cover
    };
    Ok(ArtworkData {
        mime: "image/png".into(),
        bytes: render(theme),
    })
}

/// Applies `edit` in-memory to `track_id` and returns the refreshed [`TrackDetail`].
pub(crate) fn apply_edit(
    track_id: &str,
    edit: &TrackEdit,
    cover_size: impl Fn(CoverTheme) -> u64,
) -> Result<TrackDetail, String> {
    let spec = find_song(track_id).ok_or_else(|| format!("unknown synth track: {track_id}"))?;
    {
        let mut guard = overrides()
            .lock()
            .map_err(|_| "synth metadata lock poisoned".to_string())?;
        let entry = guard.entry(spec.id.to_string()).or_default();
        for (k, v) in &edit.fields {
            if EDITABLE_FIELDS.contains(&k.as_str()) {
                entry.fields.insert(k.clone(), v.clone());
            }
        }
        if let Some(lyrics_opt) = &edit.lyrics {
            entry.lyrics = match lyrics_opt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(text) => LyricsOverride::Custom(text.to_string()),
                None => LyricsOverride::Cleared,
            };
        }
        if let Some(rating) = edit.rating {
            entry.rating = Some(rating.min(100));
        }
        if let Some(fav) = edit.favorite {
            entry.favorite = Some(fav);
        }
    }
    build_detail(track_id, cover_size)
}

fn default_tags(spec: &SongSpec, track: &Track) -> BTreeMap<String, String> {
    let mut tags = BTreeMap::new();
    tags.insert("title".into(), track.title.clone());
    tags.insert("artist".into(), track.artist.clone());
    tags.insert("album".into(), track.album.clone());
    tags.insert("albumartist".into(), track.album_artist.clone());
    tags.insert("genre".into(), track.genre.clone());
    tags.insert("year".into(), track.year.to_string());
    tags.insert("track".into(), track.number.to_string());
    tags.insert("disc".into(), track.disc.to_string());
    tags.insert("bpm".into(), format!("{:.0}", spec.bpm));
    tags.insert("composer".into(), "Alpaca Synth Engine".into());
    tags.insert(
        "comment".into(),
        format!(
            "Procedural {} track ({:.0} BPM) — editable in dev builds",
            spec.genre, spec.bpm
        ),
    );
    tags
}

fn default_lyrics(spec: &SongSpec) -> LyricsInfo {
    let synced = vec![
        SyncedLine {
            time_ms: 2_000,
            text: format!("{} — {}", spec.title, spec.artist),
        },
        SyncedLine {
            time_ms: 8_000,
            text: format!("Analog oscillators warming up at {:.0} BPM", spec.bpm),
        },
        SyncedLine {
            time_ms: 16_000,
            text: format!("Drifting through {} harmonies", spec.album),
        },
        SyncedLine {
            time_ms: 24_000,
            text: "Edit these lyrics or tags to test source sync".into(),
        },
    ];
    let text = synced
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    LyricsInfo {
        text,
        synced,
        language: "eng".into(),
        origin: "Synth Studio (Dev)".into(),
    }
}

fn parse_lyrics(raw: &str, origin: &str) -> Option<LyricsInfo> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut synced = Vec::new();
    for line in trimmed.lines() {
        if let Some(rest) = line.trim().strip_prefix('[') {
            if let Some((stamp, text)) = rest.split_once(']') {
                if let Some(ms) = parse_lrc_stamp(stamp) {
                    synced.push(SyncedLine {
                        time_ms: ms,
                        text: text.trim().to_string(),
                    });
                }
            }
        }
    }
    let text = if synced.is_empty() {
        trimmed.to_string()
    } else {
        synced
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    Some(LyricsInfo {
        text,
        synced,
        language: "eng".into(),
        origin: origin.into(),
    })
}

fn parse_lrc_stamp(stamp: &str) -> Option<u32> {
    let (m_str, s_part) = stamp.split_once(':')?;
    let mins: u32 = m_str.trim().parse().ok()?;
    let (secs, ms) = if let Some((s, frac)) = s_part.split_once('.') {
        let s: u32 = s.trim().parse().ok()?;
        let frac = frac.trim();
        let ms = match frac.len() {
            1 => frac.parse::<u32>().ok()? * 100,
            2 => frac.parse::<u32>().ok()? * 10,
            3 => frac.parse::<u32>().ok()?,
            _ => frac.get(..3)?.parse::<u32>().ok()?,
        };
        (s, ms)
    } else {
        (s_part.trim().parse::<u32>().ok()?, 0)
    };
    Some(mins * 60_000 + secs * 1000 + ms)
}
