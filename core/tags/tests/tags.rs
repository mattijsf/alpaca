// SPDX-License-Identifier: GPL-3.0-or-later

//! Tags, length and picture of files made here: a second of silence as a WAV file, bare,
//! with an ID3 tag before it, or with the names a WAV file carries itself.

use std::path::{Path, PathBuf};

use alpaca_tags::{picture, read, Picture};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alpaca-tags-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A second of silence as a WAV file, with `chunks` between its format and its sound.
fn wav(chunks: &[u8]) -> Vec<u8> {
    let frames = 44_100u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + chunks.len() as u32 + frames * 4).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(44_100u32.to_le_bytes());
    bytes.extend((44_100u32 * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(chunks);
    bytes.extend(b"data");
    bytes.extend((frames * 4).to_le_bytes());
    bytes.resize(bytes.len() + (frames * 4) as usize, 0);
    bytes
}

/// A frame of an ID3v2.3 tag.
fn frame(id: &str, data: &[u8]) -> Vec<u8> {
    let mut bytes = id.as_bytes().to_vec();
    bytes.extend((data.len() as u32).to_be_bytes());
    bytes.extend([0, 0]);
    bytes.extend(data);
    bytes
}

/// A text frame, in the one-byte letters ID3 starts with.
fn text(id: &str, value: &str) -> Vec<u8> {
    let mut data = vec![0];
    data.extend(value.as_bytes());
    frame(id, &data)
}

/// An ID3v2.3 tag of `frames`.
fn id3(frames: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = frames.concat();
    let size = body.len() as u32;
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    // the size in four bytes of seven bits
    bytes.extend([21, 14, 7, 0].map(|shift| ((size >> shift) & 0x7f) as u8));
    bytes.extend(body);
    bytes
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_file_says_how_long_it_is_and_what_it_is_made_of() {
    let dir = scratch("bare");
    let tags = read(&file(&dir, "bare.wav", &wav(&[]))).unwrap();
    assert_eq!(tags.length_ms, 1000);
    assert_eq!((tags.sample_rate, tags.channels), (44_100, 2));
    assert_eq!(tags.codec, "pcm_s16le");
    assert!(tags.named.is_empty(), "{:?}", tags.named);
    assert_eq!(tags.get("title"), None);
    assert_eq!(tags.number("track"), None);
}

#[test]
fn tags_are_read_by_the_names_a_skin_asks_for() {
    let dir = scratch("id3");
    // a title in two-byte letters, as a tag has them for what one byte cannot say
    let mut title = vec![1, 0xff, 0xfe];
    title.extend("Café".encode_utf16().flat_map(u16::to_le_bytes));
    let tag = id3(&[
        frame("TIT2", &title),
        text("TPE1", "The Players"),
        text("TALB", "An Album"),
        text("TPE2", "Various Artists"),
        text("TCON", "Jazz"),
        text("TYER", "2004"),
        text("TRCK", "3/12"),
        text("TPOS", "1/2"),
        text("TCOM", "Somebody"),
    ]);
    let tags = read(&file(&dir, "tagged.wav", &[tag, wav(&[])].concat())).unwrap();
    let named = |name: &str| {
        tags.get(name)
            .unwrap_or_else(|| panic!("{name}: {:?}", tags.named))
    };
    assert_eq!(named("title"), "Café");
    assert_eq!(named("artist"), "The Players");
    assert_eq!(named("album"), "An Album");
    assert_eq!(named("albumartist"), "Various Artists");
    assert_eq!(named("genre"), "Jazz");
    assert_eq!(named("composer"), "Somebody");
    assert_eq!(tags.number("year"), Some(2004));
    assert_eq!(tags.number("track"), Some(3));
    assert_eq!(tags.number("disc"), Some(1));
    // the sound behind the tag is still what it was
    assert_eq!(tags.length_ms, 1000);
}

#[test]
fn a_wav_files_own_names_are_tags_too() {
    let dir = scratch("info");
    let mut info = b"INFO".to_vec();
    for (id, value) in [
        (b"INAM", "A Title\0"),
        (b"IART", "An Artist"),
        (b"IPRD", "A Record\0"),
    ] {
        info.extend(id);
        info.extend((value.len() as u32).to_le_bytes());
        info.extend(value.as_bytes());
        // a chunk of odd length is followed by a byte of nothing
        info.resize(info.len() + value.len() % 2, 0);
    }
    let mut list = b"LIST".to_vec();
    list.extend((info.len() as u32).to_le_bytes());
    list.extend(info);
    let tags = read(&file(&dir, "named.wav", &wav(&list))).unwrap();
    assert_eq!(tags.get("title"), Some("A Title"));
    assert_eq!(tags.get("artist"), Some("An Artist"));
    assert_eq!(tags.get("album"), Some("A Record"));
}

#[test]
fn a_number_is_what_a_tag_starts_with() {
    let dir = scratch("numbers");
    let tag = id3(&[
        text("TYER", "2004-05-01"),
        text("TRCK", " 07"),
        text("TPOS", "one"),
    ]);
    let tags = read(&file(&dir, "numbers.wav", &[tag, wav(&[])].concat())).unwrap();
    assert_eq!(tags.number("year"), Some(2004));
    assert_eq!(tags.number("track"), Some(7));
    assert_eq!(tags.number("disc"), None);
}

#[test]
fn the_front_cover_is_the_files_picture() {
    let dir = scratch("picture");
    let apic = |kind: u8, bytes: &[u8]| {
        let mut data = vec![0];
        data.extend(b"image/png\0");
        data.push(kind);
        data.push(0);
        data.extend(bytes);
        frame("APIC", &data)
    };
    // the back of the sleeve first, then its front
    let tag = id3(&[
        text("TIT2", "Song"),
        apic(4, b"the back"),
        apic(3, b"the front"),
    ]);
    let with = file(&dir, "with.wav", &[tag, wav(&[])].concat());
    let front = Picture {
        kind: "image/png".into(),
        bytes: b"the front".to_vec(),
    };
    assert_eq!(picture(&with), Some(front));
    // a file with one picture of another kind gives that one
    let tag = id3(&[apic(4, b"the back")]);
    let only = file(&dir, "only.wav", &[tag, wav(&[])].concat());
    assert_eq!(picture(&only).map(|p| p.bytes), Some(b"the back".to_vec()));
    assert_eq!(picture(&file(&dir, "none.wav", &wav(&[]))), None);
    assert_eq!(picture(&dir.join("missing.wav")), None);
}

#[test]
fn what_is_not_audio_is_refused() {
    let dir = scratch("refused");
    assert!(read(&file(&dir, "words.mp3", b"these are words, not sound")).is_err());
    assert!(read(&dir.join("missing.flac")).is_err());
}
