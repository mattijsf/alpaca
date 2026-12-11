// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-asset procedural synthesizer music source for Alpaca development and testing.
//!
//! Exposes a rich, multi-genre catalog (Synthwave, Lo-Fi, Chiptune, Electronic, Ambient)
//! synthesized in real time to 44.1 kHz 16-bit stereo PCM via [`alpaca_sources::MusicSource`],
//! with procedurally generated 128×128 PNG album covers and zero bundled audio or image assets.
//! Gated behind the `dev-music` Cargo feature so production builds exclude it completely.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod cover;
mod detail;
mod songs;
mod synth;

use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use alpaca_sources::{
    Account, Answer, ArtworkData, Group, Kind, MusicSource, Question, Setting, TrackDetail,
    TrackEdit, Value,
};

use crate::songs::{cover_for, find_song, CoverTheme, ALBUMS, SONGS};
use crate::synth::SynthStream;

/// Source id used in playlist addresses (`synth:<track>` / `source:synth/<track>`).
pub const ID: &str = "synth";

/// Display name shown in Preferences -> Music Sources and the Media Library source switcher.
pub const NAME: &str = "Synth Studio (Dev)";

const CATALOG_STAMP: &str = "dev-synth-v1";
const SETTING_STEREO_FX: &str = "stereo_fx";

/// Built-in development synthesizer implementing [`MusicSource`].
pub struct DevSynthSource {
    stereo_fx: AtomicBool,
    covers: Mutex<HashMap<u8, Vec<u8>>>,
}

impl DevSynthSource {
    /// Creates a new [`DevSynthSource`] instance with stereo effects enabled.
    pub fn new() -> Self {
        Self {
            stereo_fx: AtomicBool::new(true),
            covers: Mutex::new(HashMap::new()),
        }
    }

    /// Creates a shared handle suitable for registering with `alpaca-player` and mobile/desktop cores.
    pub fn open() -> Arc<dyn MusicSource> {
        Arc::new(Self::new())
    }

    fn cover_png(&self, theme: CoverTheme) -> Vec<u8> {
        let key = theme as u8;
        if let Ok(guard) = self.covers.lock() {
            if let Some(cached) = guard.get(&key) {
                return cached.clone();
            }
        }
        let rendered = cover::render_cover_png(theme);
        if let Ok(mut guard) = self.covers.lock() {
            guard.insert(key, rendered.clone());
        }
        rendered
    }
}

impl Default for DevSynthSource {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicSource for DevSynthSource {
    fn id(&self) -> &str {
        ID
    }

    fn name(&self) -> &str {
        NAME
    }

    fn account(&self) -> Account {
        Account::None
    }

    fn ask(&self, question: &Question, page: u32) -> Result<Answer, String> {
        if page > 0 {
            return Ok(Answer::default());
        }
        Ok(match question {
            Question::Stamp => Answer {
                stamp: CATALOG_STAMP.to_string(),
                ..Answer::default()
            },
            Question::Tracks(group) => Answer {
                tracks: tracks_for_group(group),
                ..Answer::default()
            },
            Question::Albums(artist) => Answer {
                groups: albums_for_artist(artist),
                ..Answer::default()
            },
            Question::Artists => Answer {
                groups: all_artists(),
                ..Answer::default()
            },
            Question::Genres => Answer {
                groups: all_genres(),
                ..Answer::default()
            },
            Question::Track(id) => Answer {
                tracks: find_song(id)
                    .into_iter()
                    .map(|s| detail::apply_track_overrides(s.to_track()))
                    .collect(),
                ..Answer::default()
            },
            Question::Search(query) => search_catalog(query),
            Question::Playlists | Question::Folders => Answer::default(),
        })
    }

    fn audio(&self, track: &str, from_ms: i32) -> Result<Box<dyn Read + Send>, String> {
        let spec = find_song(track).ok_or_else(|| format!("unknown synth track: {track}"))?;
        let stereo_fx = self.stereo_fx.load(Ordering::Relaxed);
        Ok(Box::new(SynthStream::new(spec, from_ms, stereo_fx)))
    }

    fn picture(&self, id: &str) -> Result<Vec<u8>, String> {
        let theme = cover_for(id).ok_or_else(|| format!("unknown synth cover: {id}"))?;
        Ok(self.cover_png(theme))
    }

    fn settings(&self) -> Result<Vec<Setting>, String> {
        Ok(vec![Setting {
            id: SETTING_STEREO_FX.to_string(),
            label: "Stereo ping-pong delay".to_string(),
            value: Value::Toggle(self.stereo_fx.load(Ordering::Relaxed)),
        }])
    }

    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        if id != SETTING_STEREO_FX {
            return Err(format!("unknown synth setting: {id}"));
        }
        let on = matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        );
        self.stereo_fx.store(on, Ordering::Relaxed);
        Ok(())
    }

    fn track_detail(&self, track: &str) -> Result<TrackDetail, String> {
        detail::build_detail(track, |theme| self.cover_png(theme).len() as u64)
    }

    fn artwork(&self, track: &str, art_id: &str) -> Result<ArtworkData, String> {
        detail::fetch_artwork(track, art_id, |theme| self.cover_png(theme))
    }

    fn update_track(&self, track: &str, edit: &TrackEdit) -> Result<TrackDetail, String> {
        detail::apply_edit(track, edit, |theme| self.cover_png(theme).len() as u64)
    }
}

fn tracks_for_group(group: &str) -> Vec<alpaca_sources::Track> {
    if group.is_empty() {
        return SONGS
            .iter()
            .map(|s| detail::apply_track_overrides(s.to_track()))
            .collect();
    }
    SONGS
        .iter()
        .filter(|s| {
            s.album_id == group
                || s.artist.eq_ignore_ascii_case(group)
                || s.genre.eq_ignore_ascii_case(group)
                || group.strip_prefix("artist:").is_some_and(|a| s.artist == a)
                || group.strip_prefix("genre:").is_some_and(|g| s.genre == g)
        })
        .map(|s| detail::apply_track_overrides(s.to_track()))
        .collect()
}

fn albums_for_artist(artist: &str) -> Vec<Group> {
    let wanted = artist.strip_prefix("artist:").unwrap_or(artist);
    ALBUMS
        .iter()
        .filter(|a| wanted.is_empty() || a.artist.eq_ignore_ascii_case(wanted))
        .map(|a| Group {
            id: a.id.to_string(),
            name: a.title.to_string(),
            detail: a.artist.to_string(),
            kind: Kind::Album,
        })
        .collect()
}

fn all_artists() -> Vec<Group> {
    ALBUMS
        .iter()
        .map(|a| Group {
            id: format!("artist:{}", a.artist),
            name: a.artist.to_string(),
            detail: a.genre.to_string(),
            kind: Kind::Artist,
        })
        .collect()
}

fn all_genres() -> Vec<Group> {
    ALBUMS
        .iter()
        .map(|a| {
            let count = SONGS.iter().filter(|s| s.genre == a.genre).count();
            Group {
                id: format!("genre:{}", a.genre),
                name: a.genre.to_string(),
                detail: format!("{count} tracks"),
                kind: Kind::Genre,
            }
        })
        .collect()
}

fn search_catalog(query: &str) -> Answer {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Answer::default();
    }
    let tracks = SONGS
        .iter()
        .filter(|s| {
            s.title.to_ascii_lowercase().contains(&needle)
                || s.artist.to_ascii_lowercase().contains(&needle)
                || s.album.to_ascii_lowercase().contains(&needle)
                || s.genre.to_ascii_lowercase().contains(&needle)
        })
        .map(|s| s.to_track())
        .collect();
    let groups = ALBUMS
        .iter()
        .filter(|a| {
            a.title.to_ascii_lowercase().contains(&needle)
                || a.artist.to_ascii_lowercase().contains(&needle)
                || a.genre.to_ascii_lowercase().contains(&needle)
        })
        .map(|a| Group {
            id: a.id.to_string(),
            name: a.title.to_string(),
            detail: a.artist.to_string(),
            kind: Kind::Album,
        })
        .collect();
    Answer {
        tracks,
        groups,
        ..Answer::default()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use alpaca_sources::{Account, MusicSource, Question, SAMPLE_RATE};

    use super::*;

    #[test]
    fn catalog_exposes_five_diverse_albums_and_fourteen_tracks() {
        let src = DevSynthSource::new();
        assert_eq!(src.id(), ID);
        assert_eq!(src.account(), Account::None);

        let all = src
            .ask(&Question::Tracks(String::new()), 0)
            .expect("tracks");
        assert_eq!(all.tracks.len(), 14);
        assert!(!all.more);

        let albums = src
            .ask(&Question::Albums(String::new()), 0)
            .expect("albums");
        assert_eq!(albums.groups.len(), 5);

        let genres = src.ask(&Question::Genres, 0).expect("genres");
        assert_eq!(genres.groups.len(), 5);

        let stamp = src.ask(&Question::Stamp, 0).expect("stamp");
        assert!(!stamp.stamp.is_empty());

        let page1 = src
            .ask(&Question::Tracks(String::new()), 1)
            .expect("page 1");
        assert!(page1.tracks.is_empty());
    }

    #[test]
    fn every_track_and_album_generates_valid_png_cover() {
        let src = DevSynthSource::new();
        let all = src
            .ask(&Question::Tracks(String::new()), 0)
            .expect("tracks");
        for track in &all.tracks {
            let png = src.picture(&track.id).expect("track cover");
            assert!(png.len() > 1_000);
            assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        }
        let albums = src
            .ask(&Question::Albums(String::new()), 0)
            .expect("albums");
        for album in &albums.groups {
            let png = src.picture(&album.id).expect("album cover");
            assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        }
    }

    #[test]
    fn audio_renders_non_silent_stereo_pcm_and_seeks_cleanly() {
        let src = DevSynthSource::new();
        // Test one track from every genre
        for track_id in [
            "sw-midnight-freeway",
            "lf-coffee-at-2am",
            "ch-starlight-boss",
            "el-warehouse-4am",
            "am-morning-dew",
        ] {
            let mut stream = src.audio(track_id, 25_000).expect("open audio");
            // Read 1.0 second of stereo 16-bit PCM = 44100 * 4 bytes
            let mut buf = vec![0u8; SAMPLE_RATE as usize * 4];
            stream.read_exact(&mut buf).expect("read 1s pcm");

            let mut peak = 0i32;
            let mut diff_lr = 0i64;
            for chunk in buf.chunks_exact(4) {
                let l = i16::from_le_bytes([chunk[0], chunk[1]]);
                let r = i16::from_le_bytes([chunk[2], chunk[3]]);
                peak = peak.max(i32::from(l).abs()).max(i32::from(r).abs());
                diff_lr += (i64::from(l) - i64::from(r)).abs();
            }
            assert!(peak > 2_000, "{track_id} was too quiet: peak={peak}");
            assert!(peak < 32_767, "{track_id} clipped: peak={peak}");
            assert!(diff_lr > 0, "{track_id} was pure mono");
        }
    }

    #[test]
    fn seeking_near_end_reaches_clean_eof() {
        let src = DevSynthSource::new();
        let track = src
            .ask(&Question::Track("sw-midnight-freeway".into()), 0)
            .expect("track")
            .tracks
            .remove(0);
        let mut stream = src
            .audio(&track.id, track.length_ms - 500)
            .expect("seek near end");
        let mut rest = Vec::new();
        let n = stream.read_to_end(&mut rest).expect("read to eof");
        // 500ms of 44.1kHz stereo 16-bit PCM ~= 88,200 bytes
        assert!((80_000..=96_000).contains(&n), "unexpected tail bytes: {n}");
        assert_eq!(n % 4, 0);
    }

    #[test]
    fn settings_toggle_stereo_fx() {
        let src = DevSynthSource::new();
        let before = src.settings().expect("settings");
        assert_eq!(before.len(), 1);
        src.set(SETTING_STEREO_FX, "false").expect("disable fx");
        let after = src.settings().expect("settings");
        assert_eq!(after[0].value, Value::Toggle(false));
    }

    #[test]
    fn track_detail_multi_slot_artwork_and_live_edits() {
        let src = DevSynthSource::new();
        let detail = src
            .track_detail("sw-midnight-freeway")
            .expect("detail for dev synth track");
        assert_eq!(detail.artworks.len(), 2);
        assert!(detail.lyrics.is_some());
        assert!(detail.capabilities.can_edit_lyrics);
        assert!(detail.capabilities.can_rate);
        assert!(detail.capabilities.can_favorite);

        let front = src
            .artwork("sw-midnight-freeway", &detail.artworks[0].id)
            .expect("front art");
        let back = src
            .artwork("sw-midnight-freeway", &detail.artworks[1].id)
            .expect("back art");
        assert_eq!(&front.bytes[..4], b"\x89PNG");
        assert_eq!(&back.bytes[..4], b"\x89PNG");
        assert_ne!(front.bytes, back.bytes);

        let mut fields = std::collections::BTreeMap::new();
        fields.insert("comment".into(), Some("Edited in dev test".into()));
        let edit = TrackEdit {
            fields,
            lyrics: Some(Some("[00:01.00]Custom synth verse".into())),
            rating: Some(100),
            favorite: Some(true),
        };
        let updated = src
            .update_track("sw-midnight-freeway", &edit)
            .expect("update track");
        assert_eq!(
            updated.tags.get("comment").map(String::as_str),
            Some("Edited in dev test")
        );
        assert_eq!(updated.stats.rating, 100);
        assert_eq!(updated.stats.favorite, Some(true));
        let lyrics = updated.lyrics.expect("updated lyrics");
        assert_eq!(lyrics.synced.len(), 1);
        assert_eq!(lyrics.synced[0].text, "Custom synth verse");
    }
}
