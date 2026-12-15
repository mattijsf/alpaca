// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end tests for rich inspection, tag/lyrics/artwork editing, sidecar discovery,
//! filename tag guessing, and custom `TagBackend` extensibility.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use alpaca_tags::{
    guess_from_filename, image_dimensions, inspect, parse_lrc, supported_formats, write, ArtOrigin,
    ArtworkAction, ArtworkRole, EditCapabilities, FileInfo, FormatInfo, SourceOrigin, TagBackend,
    TagEdit, TagRegistry, TechnicalInfo,
};

fn scratch(name: &str) -> PathBuf {
    alpaca_scratch::folder(name)
}

/// Minimal valid 1-second stereo 16-bit 44.1 kHz WAV file.
fn minimal_wav() -> Vec<u8> {
    let frames = 44_100u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + frames * 4).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(44_100u32.to_le_bytes());
    bytes.extend((44_100u32 * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((frames * 4).to_le_bytes());
    bytes.resize(bytes.len() + (frames * 4) as usize, 0);
    bytes
}

/// Valid minimal PNG with explicit `(width, height)` in IHDR for dimension & artwork tests.
fn tiny_png(width: u32, height: u32) -> Vec<u8> {
    let mut png = Vec::new();
    png.extend(b"\x89PNG\r\n\x1a\n");
    png.extend(13u32.to_be_bytes());
    png.extend(b"IHDR");
    png.extend(width.to_be_bytes());
    png.extend(height.to_be_bytes());
    png.extend([8, 2, 0, 0, 0]); // 8-bit RGB
    png.extend([0, 0, 0, 0]); // dummy CRC (header sniffer & tag embedder don't decode pixels)
    png.extend(0u32.to_be_bytes());
    png.extend(b"IEND");
    png.extend([0xae, 0x42, 0x60, 0x82]);
    png
}

#[test]
fn inspect_and_write_tags_lyrics_and_multi_slot_artwork_on_wav() {
    let dir = scratch("tags_inspect_write_wav");
    let wav_path = dir.join("01 - Kraftwerk - Autobahn.wav");
    std::fs::write(&wav_path, minimal_wav()).unwrap();

    let before = inspect(&wav_path).unwrap();
    assert_eq!(before.technical.sample_rate, 44_100);
    assert_eq!(before.technical.channels, 2);
    assert_eq!(before.technical.bit_depth, 16);
    assert_eq!(before.technical.length_ms, 1000);
    assert!(before.capabilities.can_edit_anything());
    assert!(before.artworks.is_empty());
    assert!(before.lyrics.is_none());

    let front_png = tiny_png(600, 600);
    let back_png = tiny_png(800, 780);

    let mut fields = BTreeMap::new();
    fields.insert("title".into(), Some("Autobahn".into()));
    fields.insert("artist".into(), Some("Kraftwerk".into()));
    fields.insert("album".into(), Some("Autobahn".into()));
    fields.insert("year".into(), Some("1974".into()));
    fields.insert("genre".into(), Some("Electronic".into()));
    fields.insert("track".into(), Some("1".into()));
    fields.insert("composer".into(), Some("Ralf Hütter".into()));
    fields.insert("bpm".into(), Some("118".into()));

    let edit = TagEdit {
        fields,
        lyrics: Some(Some(
            "[00:12.50] Driving along the open highway\n[00:18.00] Across the wide green valley"
                .into(),
        )),
        artwork_ops: vec![
            ArtworkAction::Add {
                role: ArtworkRole::FrontCover,
                mime: "image/png".into(),
                description: "Front sleeve".into(),
                bytes: front_png.clone(),
            },
            ArtworkAction::Add {
                role: ArtworkRole::BackCover,
                mime: "image/png".into(),
                description: "Back sleeve".into(),
                bytes: back_png.clone(),
            },
        ],
        ..TagEdit::default()
    };

    let after = write(&wav_path, &edit).unwrap();
    assert_eq!(after.tag("title"), Some("Autobahn"));
    assert_eq!(after.tag("artist"), Some("Kraftwerk"));
    assert_eq!(after.tag("album"), Some("Autobahn"));
    assert_eq!(after.tag("year"), Some("1974"));
    assert_eq!(after.tag("genre"), Some("Electronic"));
    assert_eq!(after.tag("track"), Some("1"));
    assert_eq!(after.tag("composer"), Some("Ralf Hütter"));
    assert_eq!(after.tag("bpm"), Some("118"));

    let lyrics = after.lyrics.as_ref().expect("lyrics saved");
    assert!(lyrics.is_synced);
    assert_eq!(lyrics.synced.len(), 2);
    assert_eq!(lyrics.synced[0].time_ms, 12_500);
    assert_eq!(lyrics.synced[0].text, "Driving along the open highway");

    assert_eq!(after.artworks.len(), 2);
    assert_eq!(after.artworks[0].role, ArtworkRole::FrontCover);
    assert_eq!(
        (after.artworks[0].width, after.artworks[0].height),
        (600, 600)
    );
    assert_eq!(after.artworks[0].origin, ArtOrigin::Embedded);
    assert_eq!(after.artworks[1].role, ArtworkRole::BackCover);
    assert_eq!(
        (after.artworks[1].width, after.artworks[1].height),
        (800, 780)
    );
}

#[test]
fn partial_write_preserves_untouched_tags_and_removes_artwork() {
    let dir = scratch("tags_partial_write_wav");
    let wav_path = dir.join("partial.wav");
    std::fs::write(&wav_path, minimal_wav()).unwrap();
    let mut fields = BTreeMap::new();
    fields.insert("title".into(), Some("Autobahn".into()));
    fields.insert("genre".into(), Some("Electronic".into()));
    write(
        &wav_path,
        &TagEdit {
            fields,
            lyrics: Some(Some("Wir fahren".into())),
            artwork_ops: vec![
                ArtworkAction::Add {
                    role: ArtworkRole::FrontCover,
                    mime: "image/png".into(),
                    description: String::new(),
                    bytes: tiny_png(600, 600),
                },
                ArtworkAction::Add {
                    role: ArtworkRole::BackCover,
                    mime: "image/png".into(),
                    description: String::new(),
                    bytes: tiny_png(800, 780),
                },
            ],
            ..TagEdit::default()
        },
    )
    .unwrap();

    let mut partial_fields = BTreeMap::new();
    partial_fields.insert("genre".into(), Some("Krautrock".into()));
    let after2 = write(
        &wav_path,
        &TagEdit {
            fields: partial_fields,
            artwork_ops: vec![ArtworkAction::Remove { index: 1 }],
            ..TagEdit::default()
        },
    )
    .unwrap();
    assert_eq!(after2.tag("title"), Some("Autobahn"));
    assert_eq!(after2.tag("genre"), Some("Krautrock"));
    assert_eq!(after2.artworks.len(), 1);
    assert_eq!(after2.artworks[0].role, ArtworkRole::FrontCover);
    assert!(after2.lyrics.is_some());
}

#[test]
fn sidecar_lyrics_and_folder_art_are_discovered() {
    let dir = scratch("tags_sidecars");
    let wav_path = dir.join("track.wav");
    std::fs::write(&wav_path, minimal_wav()).unwrap();
    std::fs::write(
        dir.join("track.lrc"),
        "[00:01.00] Hello sidecar\n[00:05.25] Second line\n",
    )
    .unwrap();
    std::fs::write(dir.join("cover.png"), tiny_png(500, 500)).unwrap();
    std::fs::write(dir.join("back.png"), tiny_png(500, 490)).unwrap();
    std::fs::write(dir.join("disc.png"), tiny_png(480, 480)).unwrap();

    let info = inspect(&wav_path).unwrap();
    let lyrics = info.lyrics.expect("sidecar .lrc discovered");
    assert!(lyrics.is_synced);
    assert_eq!(lyrics.origin, "Sidecar .lrc");
    assert_eq!(lyrics.synced.len(), 2);

    assert_eq!(info.artworks.len(), 3);
    assert_eq!(info.artworks[0].role, ArtworkRole::FrontCover);
    assert_eq!(info.artworks[1].role, ArtworkRole::BackCover);
    assert_eq!(info.artworks[2].role, ArtworkRole::Disc);
    assert!(info.artworks.iter().all(|a| a.origin == ArtOrigin::Sidecar));
}

#[test]
fn guesses_tags_from_common_filename_and_folder_patterns() {
    let p1 = Path::new("/library/Boards of Canada/Geogaddi (2002)/03 - Music Is Math.flac");
    let g1 = guess_from_filename(p1);
    assert_eq!(g1.get("track").map(String::as_str), Some("3"));
    assert_eq!(g1.get("title").map(String::as_str), Some("Music Is Math"));
    assert_eq!(g1.get("album").map(String::as_str), Some("Geogaddi"));
    assert_eq!(g1.get("year").map(String::as_str), Some("2002"));
    assert_eq!(
        g1.get("artist").map(String::as_str),
        Some("Boards of Canada")
    );

    let p2 = Path::new("/music/2-04 - Aphex Twin - Xtal.mp3");
    let g2 = guess_from_filename(p2);
    assert_eq!(g2.get("disc").map(String::as_str), Some("2"));
    assert_eq!(g2.get("track").map(String::as_str), Some("4"));
    assert_eq!(g2.get("artist").map(String::as_str), Some("Aphex Twin"));
    assert_eq!(g2.get("title").map(String::as_str), Some("Xtal"));
}

#[test]
fn registry_is_extensible_with_custom_format_backends() {
    struct TrackerBackend;
    impl TagBackend for TrackerBackend {
        fn name(&self) -> &'static str {
            "tracker-mod"
        }
        fn formats(&self) -> Vec<FormatInfo> {
            vec![FormatInfo {
                id: "mod".into(),
                name: "ProTracker Module".into(),
                extensions: vec!["mod".into(), "xm".into()],
                can_read: true,
                can_write: false,
                supports_artwork: false,
                supports_lyrics: false,
            }]
        }
        fn supports_path(&self, path: &Path) -> bool {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "mod" | "xm"))
        }
        fn inspect(&self, path: &Path) -> Result<FileInfo, String> {
            let mut tags = BTreeMap::new();
            tags.insert("title".into(), "Purple Motion - Unreal".into());
            Ok(FileInfo {
                location: path.to_string_lossy().into_owned(),
                display_name: "unreal".into(),
                source: SourceOrigin::LocalFile,
                tags,
                technical: TechnicalInfo {
                    codec: "MOD".into(),
                    container: "ProTracker".into(),
                    channels: 4,
                    ..TechnicalInfo::default()
                },
                capabilities: EditCapabilities::read_only("Tracker modules are read-only"),
                ..FileInfo::default()
            })
        }
        fn write(&self, _path: &Path, _edit: &TagEdit) -> Result<(), String> {
            Err("read-only".into())
        }
    }

    let mut reg = TagRegistry::default_registry();
    reg.register_priority(Box::new(TrackerBackend));

    let formats = reg.supported_formats();
    assert!(formats.iter().any(|f| f.id == "flac" && f.can_write));
    assert!(formats.iter().any(|f| f.id == "mp3" && f.can_write));
    assert!(formats.iter().any(|f| f.id == "mod" && !f.can_write));

    let dir = scratch("tags_custom_backend");
    let mod_file = dir.join("unreal.mod");
    std::fs::write(&mod_file, b"M.K.").unwrap();
    let inspected = reg.inspect(&mod_file).unwrap();
    assert_eq!(inspected.tag("title"), Some("Purple Motion - Unreal"));
    assert_eq!(inspected.technical.codec, "MOD");
    assert!(!supported_formats().is_empty());
    assert_eq!(image_dimensions(&tiny_png(320, 240)), Some((320, 240)));
    assert_eq!(parse_lrc("[01:02.50] Test").len(), 1);
}

#[test]
fn inspect_write_and_clear_rating_on_wav_id3v2() {
    let dir = scratch("tags_rating_wav");
    let wav_path = dir.join("rated.wav");
    std::fs::write(&wav_path, minimal_wav()).unwrap();

    let before = inspect(&wav_path).unwrap();
    assert!(before.capabilities.can_rate);
    assert_eq!(before.stats.rating, 0);

    let rated = write(
        &wav_path,
        &TagEdit {
            rating: Some(80),
            ..TagEdit::default()
        },
    )
    .unwrap();
    assert_eq!(rated.stats.rating, 80);

    let quick = alpaca_tags::read(&wav_path).unwrap();
    assert_eq!(quick.rating(), 80);

    let cleared = write(
        &wav_path,
        &TagEdit {
            rating: Some(0),
            ..TagEdit::default()
        },
    )
    .unwrap();
    assert_eq!(cleared.stats.rating, 0);
}

#[test]
fn parse_rating_handles_common_tag_scales() {
    assert_eq!(alpaca_tags::parse_rating(""), 0);
    assert_eq!(alpaca_tags::parse_rating("0"), 0);
    assert_eq!(alpaca_tags::parse_rating("4"), 80);
    assert_eq!(alpaca_tags::parse_rating("80"), 80);
    assert_eq!(alpaca_tags::parse_rating("0.8"), 80);
    assert_eq!(alpaca_tags::parse_rating("rating@winamp.com|5|12"), 100);
}
