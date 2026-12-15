// SPDX-License-Identifier: GPL-3.0-or-later

//! Desktop File Info Viewer & Editor integration tests: opening on local files, stepping between
//! playlist tracks, editing tags and persisting them to disk with live playlist title refresh, and
//! inspecting & updating tracks backed by a rich `MusicSource`.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use alpaca_app::{command, App, Ask, Options, INFO_WINDOW};
use alpaca_player::{Entry, Player};
use alpaca_sources::{
    Account, Answer, ArtworkData, ArtworkRef, ArtworkRole, EditCapabilities, LyricsInfo,
    MusicSource, Question, Sound, SyncedLine, TechnicalInfo, Track, TrackDetail, TrackEdit,
    TrackStats,
};

use common::*;

/// Clicks `(x, y)` in window-local points on `INFO_WINDOW`.
fn info_click(app: &mut App, at: (i32, i32)) {
    let frame = app
        .windows()
        .into_iter()
        .find(|v| v.id == INFO_WINDOW)
        .expect("INFO_WINDOW open")
        .frame;
    let zoom = app.zoom();
    let point = (frame.x + at.0, frame.y + at.1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_down(point.0 / zoom, point.1 / zoom, 1);
    app.set_pointer_point(point.0, point.1);
    app.pointer_up(point.0 / zoom, point.1 / zoom);
    app.step();
}

#[test]
fn desktop_file_info_opens_steps_tracks_and_edits_tags_live() {
    let dir = scratch("desktop-info-local");
    let first = dir.join("01-opening.wav");
    let second = dir.join("02-closing.wav");
    // Real RIFF WAV files that lofty can both inspect and write cleanly
    std::fs::copy(song(&dir, "seed1.wav"), &first).unwrap();
    std::fs::copy(song(&dir, "seed2.wav"), &second).unwrap();
    let mut seed_edit = alpaca_tags::TagEdit::default();
    seed_edit
        .fields
        .insert("title".into(), Some("Opening".into()));
    seed_edit
        .fields
        .insert("artist".into(), Some("Initial Band".into()));
    seed_edit
        .fields
        .insert("album".into(), Some("First Album".into()));
    alpaca_tags::write(&first, &seed_edit).expect("seed tags on wav");

    let mut app = start("", &dir);
    app.picked(
        Ask::AddSongs,
        &[
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ],
    );
    wait_read(&mut app);
    assert_eq!(titles(&app)[0], "Initial Band - Opening");

    // Open File Info via Alt+3 / FILE_INFO command
    app.command(command::FILE_INFO);
    app.step();
    assert!(app.info_shown());
    assert_eq!(app.info_row(), Some(0));

    let view = app
        .windows()
        .into_iter()
        .find(|v| v.id == INFO_WINDOW)
        .expect("INFO_WINDOW view");
    assert!(view.w >= 500 && view.h >= 340);
    assert_eq!(view.pixels.len(), (view.w * view.h) as usize);

    // Navigate to next track and back via Alt+Right / Alt+Left
    assert!(app.key_in(INFO_WINDOW, "alt+right"));
    app.step();
    assert_eq!(app.info_row(), Some(1));
    assert!(app.key_in(INFO_WINDOW, "alt+left"));
    app.step();
    assert_eq!(app.info_row(), Some(0));

    // Click the "Edit" button in the tab bar (right side of tab bar at y = TOP_H + HERO_H + 18)
    let frame = app
        .windows()
        .into_iter()
        .find(|v| v.id == INFO_WINDOW)
        .unwrap()
        .frame;
    info_click(&mut app, (frame.w - 44, 40 + 96 + 18));
    assert!(app.takes_text(INFO_WINDOW), "Edit mode should accept text");

    // Title field is focused first: select all, replace with new title, save via Ctrl+S
    assert!(app.key_in(INFO_WINDOW, "ctrl+a"));
    assert!(app.type_text(INFO_WINDOW, "Renamed Opening"));
    assert!(app.key_in(INFO_WINDOW, "ctrl+s"));
    app.step();

    // Verify tag persisted to disk and playlist title refreshed live
    let reloaded = alpaca_tags::inspect(&first).expect("re-inspect saved wav");
    assert_eq!(
        reloaded.tags.get("title").map(String::as_str),
        Some("Renamed Opening")
    );
    assert_eq!(titles(&app)[0], "Initial Band - Renamed Opening");

    // Escape closes the File Info window
    assert!(app.key_in(INFO_WINDOW, "escape"));
    app.step();
    assert!(!app.info_shown());
}

struct RichFakeSource {
    edits: Mutex<Vec<TrackEdit>>,
    art_fetches: Mutex<Vec<String>>,
}

impl RichFakeSource {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            edits: Mutex::new(Vec::new()),
            art_fetches: Mutex::new(Vec::new()),
        })
    }

    fn detail() -> TrackDetail {
        let mut tags = BTreeMap::new();
        tags.insert("title".into(), "Cloud Song".into());
        tags.insert("artist".into(), "Sky Ensemble".into());
        tags.insert("album".into(), "Horizon".into());
        tags.insert("bpm".into(), "118".into());
        TrackDetail {
            track: Track {
                id: "t:42".into(),
                title: "Cloud Song".into(),
                artist: "Sky Ensemble".into(),
                album: "Horizon".into(),
                length_ms: 215_000,
                year: 2025,
                number: 3,
                disc: 1,
                genre: "Ambient".into(),
                ..Track::default()
            },
            tags,
            technical: TechnicalInfo {
                codec: "FLAC".into(),
                container: "FLAC".into(),
                sample_rate: 48_000,
                bit_depth: 24,
                channels: 2,
                bitrate_kbps: 1411,
                ..TechnicalInfo::default()
            },
            lyrics: Some(LyricsInfo {
                text: "Drifting above the ridge".into(),
                synced: vec![SyncedLine {
                    time_ms: 2500,
                    text: "Drifting above the ridge".into(),
                }],
                language: "eng".into(),
                origin: "FakeCloud".into(),
            }),
            artworks: vec![ArtworkRef {
                id: "front-42".into(),
                role: ArtworkRole::FrontCover,
                description: "Cover".into(),
                mime: "image/png".into(),
                width: 1,
                height: 1,
                size_bytes: 67,
            }],
            stats: TrackStats {
                play_count: 9,
                rating: 60,
                favorite: Some(false),
            },
            capabilities: EditCapabilities {
                editable_fields: vec!["title".into(), "artist".into()],
                can_edit_lyrics: false,
                can_edit_artwork: false,
                can_rate: true,
                can_favorite: true,
            },
        }
    }
}

impl MusicSource for RichFakeSource {
    fn id(&self) -> &'static str {
        "fakecloud"
    }

    fn name(&self) -> &'static str {
        "FakeCloud"
    }

    fn account(&self) -> Account {
        Account::In("alice".into())
    }

    fn ask(&self, _question: &Question, _page: u32) -> Result<Answer, String> {
        Ok(Answer::default())
    }

    fn sound(&self, _track: &str, _from_ms: i32) -> Result<Sound, String> {
        Err("unused in info test".into())
    }

    fn track_detail(&self, _track: &str) -> Result<TrackDetail, String> {
        Ok(Self::detail())
    }

    fn artwork(&self, _track: &str, art_id: &str) -> Result<ArtworkData, String> {
        self.art_fetches.lock().unwrap().push(art_id.to_string());
        // Minimal valid 1x1 PNG
        Ok(ArtworkData {
            mime: "image/png".into(),
            bytes: vec![
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
                0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
                0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
                0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
                0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
            ],
        })
    }

    fn update_track(&self, _track: &str, edit: &TrackEdit) -> Result<TrackDetail, String> {
        self.edits.lock().unwrap().push(edit.clone());
        Ok(Self::detail())
    }
}

#[test]
fn desktop_file_info_fetches_rich_music_source_detail_and_artwork() {
    let dir = scratch("desktop-info-source");
    let source = RichFakeSource::new();
    let mut player = Player::silent();
    player.set_sources(vec![source.clone()]);
    player.add_entry(Entry::unread(
        Path::new("source:fakecloud/t:42"),
        "Sky Ensemble - Cloud Song",
        215_000,
    ));

    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(dir),
        player,
    );
    app.start();
    app.step();

    app.show_file_info(0);
    assert!(app.info_shown());

    // Wait for background thread to deliver track_detail + front artwork
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while source.art_fetches.lock().unwrap().is_empty() {
        assert!(
            std::time::Instant::now() < until,
            "timed out waiting for source track_detail/artwork fetch"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.step();
    }
    app.step();
    assert_eq!(source.art_fetches.lock().unwrap().as_slice(), ["front-42"]);

    // Window renders cleanly with loaded artwork & metadata
    let view = app
        .windows()
        .into_iter()
        .find(|v| v.id == INFO_WINDOW)
        .expect("INFO_WINDOW open");
    assert_eq!(view.pixels.len(), (view.w * view.h) as usize);
}

#[test]
fn write_ratings_preference_defaults_off_and_toggles() {
    let dir = scratch("desktop-rating-pref");
    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(dir),
        Player::silent(),
    );
    app.start();
    assert!(!app.write_ratings_to_files());

    app.set_preference("library.write_ratings", "1");
    assert!(app.write_ratings_to_files());

    app.set_preference("library.write_ratings", "0");
    assert!(!app.write_ratings_to_files());
}

#[test]
fn skin_rating_request_updates_entry_and_persists_to_source_async() {
    use walkit::player::Player as WalkitPlayer;

    let dir = scratch("desktop-skin-rating");
    let source = RichFakeSource::new();
    let mut player = Player::silent();
    player.set_sources(vec![source.clone()]);
    player.add_entry(Entry::unread(
        Path::new("source:fakecloud/t:42"),
        "Sky Ensemble - Cloud Song",
        215_000,
    ));

    let mut app = App::with(
        Options::default(),
        &resources(),
        (1728, 1000),
        Some(dir),
        player,
    );
    app.start();
    app.step();

    // Simulate a modern skin (e.g. Bento) calling System.setCurrentTrackRating(4)
    let mut skin_player = alpaca_app::SkinPlayer(
        app.player.clone(),
        std::rc::Rc::new(std::cell::Cell::new(false)),
    );
    assert_eq!(skin_player.rating(), 0);
    skin_player.set_rating(4);
    assert_eq!(skin_player.rating(), 4);

    // App::step drains pending rating requests and persists to the source asynchronously
    app.step();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while source.edits.lock().unwrap().is_empty() {
        assert!(
            std::time::Instant::now() < until,
            "timed out waiting for background skin rating edit"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let edits = source.edits.lock().unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].rating, Some(80));
}
