// SPDX-License-Identifier: GPL-3.0-or-later

//! Full read/write audio metadata backend powered by `lofty`.
//!
//! Handles MP3 (ID3v1/v2/APE), FLAC, Ogg Vorbis/Opus/Speex, MP4/M4A/ALAC, WAV (RIFF INFO +
//! `ID3v2`), AIFF, `WavPack`, Musepack, Monkey's Audio (APE), AAC ADTS, and Matroska/WebM.

use std::collections::BTreeMap;
use std::path::Path;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::{MimeType, Picture as LoftyPicture, PictureType};
use lofty::probe::Probe;
use lofty::tag::items::popularimeter::{Popularimeter, StarRating};
use lofty::tag::{ItemKey, ItemValue, Tag, TagExt, TagItem, TagType};

use crate::image_meta;
use crate::info::{
    channel_layout_label, lyrics_from_text, ArtOrigin, ArtworkAction, ArtworkInfo, ArtworkRole,
    EditCapabilities, FileInfo, FormatInfo, SourceOrigin, TagEdit, TechnicalInfo,
};
use crate::registry::TagBackend;

/// Fast tag-only read via `lofty` (skips audio properties and cover art) used as a fallback
/// by [`crate::read`] for containers whose metadata lives in trailing chunks Symphonia skips
/// (such as WAV ID3v2/RIFF INFO after `data`, AIFF, `WavPack`, APE, and Musepack).
pub(crate) fn read_quick_tags(path: &Path) -> BTreeMap<String, String> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let Ok(probe) = Probe::open(path) else {
        return BTreeMap::new();
    };
    let Ok(tagged) = probe.options(options).read() else {
        return BTreeMap::new();
    };
    let mut tags = BTreeMap::new();
    let mut raw = Vec::new();
    let mut lyrics = None;
    let mut tech = TechnicalInfo::default();
    let mut rating = 0u8;
    if let Some(primary) = tagged.primary_tag() {
        rating = extract_tag_rating(primary);
        extract_tag_items(primary, &mut tags, &mut raw, &mut lyrics, &mut tech);
    }
    for tag in tagged.tags() {
        if Some(tag.tag_type()) != tagged.primary_tag().map(Tag::tag_type) {
            if rating == 0 {
                rating = extract_tag_rating(tag);
            }
            extract_tag_items(tag, &mut tags, &mut raw, &mut lyrics, &mut tech);
        }
    }
    if rating > 0 {
        tags.insert("rating".into(), rating.to_string());
    }
    tags
}

/// Default multi-format backend using `lofty`.
pub struct LoftyBackend;

impl LoftyBackend {
    /// Returns the catalog of formats handled by `lofty`.
    pub fn catalog() -> Vec<FormatInfo> {
        vec![
            fmt("mp3", "MP3 (MPEG Audio)", &["mp3"], true, true, true),
            fmt("flac", "FLAC (Lossless)", &["flac"], true, true, true),
            fmt(
                "mp4",
                "MP4 / M4A / ALAC / AAC",
                &["m4a", "mp4", "m4b", "m4p", "alac"],
                true,
                true,
                true,
            ),
            fmt("ogg", "Ogg Vorbis", &["ogg", "oga"], true, true, true),
            fmt("opus", "Ogg Opus", &["opus"], true, true, true),
            fmt("speex", "Ogg Speex", &["spx"], true, true, true),
            fmt("wav", "WAV (RIFF / ID3v2)", &["wav"], true, true, true),
            fmt("aiff", "AIFF", &["aif", "aiff", "aifc"], true, true, true),
            fmt("wavpack", "WavPack", &["wv"], true, true, true),
            fmt("ape", "Monkey's Audio (APE)", &["ape"], true, true, true),
            fmt("mpc", "Musepack", &["mpc"], true, true, true),
            fmt("aac", "AAC (ADTS)", &["aac"], true, true, true),
            fmt(
                "mka",
                "Matroska / WebM Audio",
                &["mka", "webm"],
                false,
                false,
                false,
            ),
        ]
    }
}

fn fmt(
    id: &str,
    name: &str,
    exts: &[&str],
    can_write: bool,
    supports_artwork: bool,
    supports_lyrics: bool,
) -> FormatInfo {
    FormatInfo {
        id: id.into(),
        name: name.into(),
        extensions: exts.iter().map(|s| (*s).to_string()).collect(),
        can_read: true,
        can_write,
        supports_artwork,
        supports_lyrics,
    }
}

impl TagBackend for LoftyBackend {
    fn name(&self) -> &'static str {
        "lofty"
    }

    fn formats(&self) -> Vec<FormatInfo> {
        Self::catalog()
    }

    fn supports_path(&self, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return true;
        };
        let lower = ext.to_ascii_lowercase();
        Self::catalog()
            .iter()
            .any(|f| f.extensions.iter().any(|e| e == &lower))
    }

    fn inspect(&self, path: &Path) -> Result<FileInfo, String> {
        let tagged = Probe::open(path)
            .map_err(|e| format!("Could not open file: {e}"))?
            .guess_file_type()
            .map_err(|e| format!("Could not identify audio format: {e}"))?
            .read()
            .map_err(|e| format!("Could not read audio tags: {e}"))?;

        let file_type = tagged.file_type();
        let props = tagged.properties();
        let channels = u32::from(props.channels().unwrap_or(0));
        let mut technical = TechnicalInfo {
            codec: codec_name(file_type).to_string(),
            container: container_name(file_type).to_string(),
            profile: if is_lossless(file_type) {
                "Lossless".into()
            } else {
                String::new()
            },
            bitrate_kbps: props.audio_bitrate().unwrap_or(0),
            overall_bitrate_kbps: props.overall_bitrate().unwrap_or(0),
            sample_rate: props.sample_rate().unwrap_or(0),
            bit_depth: u32::from(props.bit_depth().unwrap_or(0)),
            channels,
            channel_layout: channel_layout_label(channels),
            length_ms: props.duration().as_millis().min(i32::MAX as u128) as i32,
            ..TechnicalInfo::default()
        };

        let mut tags = BTreeMap::new();
        let mut raw_tags = Vec::new();
        let mut lyrics = None;
        let mut artworks = Vec::new();
        let mut tag_formats = Vec::new();
        let mut rating: u8 = 0;

        // Walk primary tag first so its canonical values take precedence, then secondary tags.
        let ordered_tags: Vec<&Tag> = {
            let primary = tagged.primary_tag();
            let mut list: Vec<&Tag> = Vec::new();
            if let Some(p) = primary {
                list.push(p);
            }
            for t in tagged.tags() {
                if primary.is_none_or(|p| !std::ptr::eq(p, t)) {
                    list.push(t);
                }
            }
            list
        };

        for tag in &ordered_tags {
            let fmt_name = tag_type_label(tag.tag_type()).to_string();
            if !tag_formats.contains(&fmt_name) {
                tag_formats.push(fmt_name);
            }
            if rating == 0 {
                rating = extract_tag_rating(tag);
            }
            extract_tag_items(tag, &mut tags, &mut raw_tags, &mut lyrics, &mut technical);
        }
        if rating == 0 {
            rating = rating_from_map(&tags);
        }

        // Collect embedded pictures from primary tag first (or first tag carrying pictures)
        if let Some(pic_tag) = ordered_tags.iter().find(|t| !t.pictures().is_empty()) {
            for (idx, pic) in pic_tag.pictures().iter().enumerate() {
                let bytes = pic.data().to_vec();
                let mime = pic
                    .mime_type()
                    .map(|m| m.as_str().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| image_meta::sniff_mime(&bytes).to_string());
                let (width, height) = image_meta::dimensions(&bytes).unwrap_or((0, 0));
                artworks.push(ArtworkInfo {
                    id: format!("emb:{idx}"),
                    role: role_from_lofty(pic.pic_type()),
                    origin: ArtOrigin::Embedded,
                    mime,
                    width,
                    height,
                    size_bytes: bytes.len() as u64,
                    description: pic.description().unwrap_or_default().to_string(),
                    path: None,
                    embedded_index: Some(idx),
                    bytes,
                });
            }
        }

        technical.tag_formats = tag_formats;

        let display_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();

        let capabilities = if is_writable_file_type(file_type) {
            EditCapabilities::full_local()
        } else {
            EditCapabilities::read_only(format!(
                "{} files are currently read-only",
                container_name(file_type)
            ))
        };

        Ok(FileInfo {
            location: path.to_string_lossy().into_owned(),
            display_name,
            source: SourceOrigin::LocalFile,
            tags,
            raw_tags,
            lyrics,
            artworks,
            technical,
            stats: crate::info::TrackStats {
                rating,
                ..crate::info::TrackStats::default()
            },
            capabilities,
        })
    }

    fn write(&self, path: &Path, edit: &TagEdit) -> Result<(), String> {
        let mut tagged = Probe::open(path)
            .map_err(|e| format!("Could not open file: {e}"))?
            .guess_file_type()
            .map_err(|e| format!("Could not identify audio format: {e}"))?
            .read()
            .map_err(|e| format!("Could not read audio tags: {e}"))?;

        let file_type = tagged.file_type();
        if !is_writable_file_type(file_type) {
            return Err(format!(
                "Editing {} files is not supported",
                container_name(file_type)
            ));
        }

        let target_type = tagged
            .primary_tag()
            .map(Tag::tag_type)
            .unwrap_or_else(|| preferred_tag_type(file_type));

        if tagged.tag(target_type).is_none() {
            tagged.insert_tag(Tag::new(target_type));
        }
        let Some(tag) = tagged.tag_mut(target_type) else {
            return Err("Could not prepare tag container for writing".into());
        };

        apply_field_edits(tag, &edit.fields);

        if let Some(lyrics_opt) = &edit.lyrics {
            tag.remove_key(ItemKey::Lyrics);
            tag.remove_key(ItemKey::UnsyncLyrics);
            if let Some(text) = lyrics_opt {
                if !text.trim().is_empty() {
                    let key = if tag.tag_type() == TagType::Id3v2 {
                        ItemKey::UnsyncLyrics
                    } else {
                        ItemKey::Lyrics
                    };
                    tag.insert_text(key, text.clone());
                }
            }
        }

        apply_artwork_edits(tag, &edit.artwork_ops)?;

        if let Some(new_rating) = edit.rating {
            apply_rating_edit(tag, new_rating);
        }

        tag.save_to_path(path, WriteOptions::default())
            .map_err(|e| format!("Could not save tags: {e}"))?;

        // WAV files: mirror core fields into the RIFF INFO chunk so players/demuxers
        // that only read LIST/INFO (including Symphonia's WAV reader) see edits too.
        if file_type == FileType::Wav && target_type != TagType::RiffInfo {
            let mut riff = tagged
                .tag(TagType::RiffInfo)
                .cloned()
                .unwrap_or_else(|| Tag::new(TagType::RiffInfo));
            apply_field_edits(&mut riff, &edit.fields);
            let _ = riff.save_to_path(path, WriteOptions::default());
        }
        Ok(())
    }
}

fn extract_tag_items(
    tag: &Tag,
    tags: &mut BTreeMap<String, String>,
    raw_tags: &mut Vec<(String, String)>,
    lyrics: &mut Option<crate::info::LyricsInfo>,
    technical: &mut TechnicalInfo,
) {
    for item in tag.items() {
        let ItemValue::Text(raw_val) = item.value() else {
            continue;
        };
        let val = raw_val
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_string();
        if val.is_empty() {
            continue;
        }

        let key = item.key();
        let raw_key = raw_key_name(key);
        if !matches!(key, ItemKey::Lyrics | ItemKey::UnsyncLyrics) {
            raw_tags.push((raw_key.clone(), val.clone()));
        }

        if matches!(key, ItemKey::Lyrics | ItemKey::UnsyncLyrics) {
            if lyrics.is_none() {
                let lang = std::str::from_utf8(item.lang())
                    .unwrap_or("")
                    .trim_matches('\0')
                    .to_string();
                let lang = if lang == "XXX" { String::new() } else { lang };
                *lyrics = lyrics_from_text(&val, lang, "Embedded".into());
            }
            continue;
        }

        match key {
            ItemKey::EncoderSoftware | ItemKey::EncoderSettings if technical.encoder.is_empty() => {
                technical.encoder.clone_from(&val);
            }
            ItemKey::ReplayGainTrackGain if technical.replay_gain_track.is_empty() => {
                technical.replay_gain_track.clone_from(&val);
            }
            ItemKey::ReplayGainAlbumGain if technical.replay_gain_album.is_empty() => {
                technical.replay_gain_album.clone_from(&val);
            }
            ItemKey::ReplayGainTrackPeak if technical.replay_gain_track_peak.is_empty() => {
                technical.replay_gain_track_peak.clone_from(&val);
            }
            ItemKey::ReplayGainAlbumPeak if technical.replay_gain_album_peak.is_empty() => {
                technical.replay_gain_album_peak.clone_from(&val);
            }
            _ => {}
        }

        if let Some(canonical) = canonical_key_for(key) {
            // Split "3/12" into track + tracktotal if needed
            if canonical == "track" {
                if let Some((num, tot)) = val.split_once('/') {
                    tags.entry("track".into())
                        .or_insert_with(|| num.trim().to_string());
                    if !tot.trim().is_empty() {
                        tags.entry("tracktotal".into())
                            .or_insert_with(|| tot.trim().to_string());
                    }
                    continue;
                }
            } else if canonical == "disc" {
                if let Some((num, tot)) = val.split_once('/') {
                    tags.entry("disc".into())
                        .or_insert_with(|| num.trim().to_string());
                    if !tot.trim().is_empty() {
                        tags.entry("disctotal".into())
                            .or_insert_with(|| tot.trim().to_string());
                    }
                    continue;
                }
            } else if canonical == "year" && val.len() >= 4 {
                tags.entry("year".into())
                    .or_insert_with(|| val.chars().take(4).collect());
                if val.len() > 4 {
                    tags.entry("date".into()).or_insert(val);
                }
                continue;
            }
            tags.entry(canonical.to_string()).or_insert(val);
        } else {
            let norm = raw_key.to_ascii_lowercase();
            if !norm.is_empty() && !matches!(norm.as_str(), "encodersoftware" | "encodersettings") {
                tags.entry(norm).or_insert(val);
            }
        }
    }
}

fn apply_field_edits(tag: &mut Tag, fields: &BTreeMap<String, Option<String>>) {
    let tag_type = tag.tag_type();
    for (raw_key, opt_val) in fields {
        let key_lower = raw_key.trim().to_ascii_lowercase();
        if key_lower.is_empty() {
            continue;
        }
        let Some(item_key) = item_key_for(&key_lower, tag_type)
            .or_else(|| ItemKey::from_key(tag_type, raw_key))
            .or_else(|| ItemKey::from_key(TagType::VorbisComments, raw_key))
        else {
            continue;
        };
        tag.remove_key(item_key);
        if key_lower == "year" {
            tag.remove_key(ItemKey::Year);
            tag.remove_key(ItemKey::RecordingDate);
            tag.remove_key(ItemKey::ReleaseDate);
        }
        if let Some(val) = opt_val {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                tag.push(TagItem::new(item_key, ItemValue::Text(trimmed.to_string())));
            }
        }
    }
}

fn apply_artwork_edits(tag: &mut Tag, ops: &[ArtworkAction]) -> Result<(), String> {
    for op in ops {
        match op {
            ArtworkAction::Add {
                role,
                mime,
                description,
                bytes,
            } => {
                let pic = build_lofty_picture(*role, mime, description, bytes)?;
                tag.push_picture(pic);
            }
            ArtworkAction::Replace {
                index,
                role,
                mime,
                description,
                bytes,
            } => {
                let pic = build_lofty_picture(*role, mime, description, bytes)?;
                if *index < tag.picture_count() as usize {
                    tag.set_picture(*index, pic);
                } else {
                    tag.push_picture(pic);
                }
            }
            ArtworkAction::SetRole {
                index,
                role,
                description,
            } => {
                if let Some(existing) = tag.pictures().get(*index).cloned() {
                    let mut updated = existing;
                    updated.set_pic_type(role_to_lofty(*role));
                    if let Some(desc) = description {
                        updated.set_description(if desc.is_empty() {
                            None
                        } else {
                            Some(desc.clone())
                        });
                    }
                    tag.set_picture(*index, updated);
                }
            }
            ArtworkAction::Remove { index } => {
                if *index < tag.picture_count() as usize {
                    tag.remove_picture(*index);
                }
            }
        }
    }
    Ok(())
}

fn build_lofty_picture(
    role: ArtworkRole,
    mime: &str,
    description: &str,
    bytes: &[u8],
) -> Result<LoftyPicture, String> {
    if bytes.is_empty() {
        return Err("Artwork image is empty".into());
    }
    let resolved = if mime.is_empty() {
        image_meta::sniff_mime(bytes)
    } else {
        mime
    };
    let lofty_mime = match resolved {
        "image/png" => MimeType::Png,
        "image/jpeg" | "image/jpg" => MimeType::Jpeg,
        "image/gif" => MimeType::Gif,
        "image/bmp" => MimeType::Bmp,
        "image/tiff" => MimeType::Tiff,
        other if !other.is_empty() => MimeType::Unknown(other.to_string()),
        _ => return Err("Unsupported artwork image format (use JPEG or PNG)".into()),
    };
    let mut pic = LoftyPicture::unchecked(bytes.to_vec())
        .pic_type(role_to_lofty(role))
        .mime_type(lofty_mime)
        .build();
    if !description.is_empty() {
        pic.set_description(Some(description.to_string()));
    }
    Ok(pic)
}

fn canonical_key_for(key: ItemKey) -> Option<&'static str> {
    Some(match key {
        ItemKey::TrackTitle => "title",
        ItemKey::TrackArtist => "artist",
        ItemKey::AlbumTitle => "album",
        ItemKey::AlbumArtist => "albumartist",
        ItemKey::TrackNumber => "track",
        ItemKey::TrackTotal => "tracktotal",
        ItemKey::DiscNumber => "disc",
        ItemKey::DiscTotal => "disctotal",
        ItemKey::Year | ItemKey::RecordingDate | ItemKey::ReleaseDate => "year",
        ItemKey::OriginalReleaseDate => "originalyear",
        ItemKey::Genre => "genre",
        ItemKey::Composer => "composer",
        ItemKey::Comment => "comment",
        ItemKey::Bpm | ItemKey::IntegerBpm => "bpm",
        ItemKey::InitialKey => "key",
        ItemKey::Mood => "mood",
        ItemKey::ContentGroup => "grouping",
        ItemKey::Label | ItemKey::Publisher => "label",
        ItemKey::Isrc => "isrc",
        ItemKey::CopyrightMessage => "copyright",
        ItemKey::Conductor => "conductor",
        ItemKey::Remixer => "remixer",
        ItemKey::Lyricist => "lyricist",
        ItemKey::TrackSubtitle => "subtitle",
        ItemKey::CatalogNumber => "catalognumber",
        ItemKey::Barcode => "barcode",
        ItemKey::Producer => "producer",
        ItemKey::Engineer => "engineer",
        ItemKey::MusicBrainzRecordingId => "musicbrainz_trackid",
        ItemKey::MusicBrainzReleaseId => "musicbrainz_albumid",
        ItemKey::MusicBrainzArtistId => "musicbrainz_artistid",
        _ => return None,
    })
}

fn item_key_for(canonical: &str, tag_type: TagType) -> Option<ItemKey> {
    Some(match canonical {
        "title" => ItemKey::TrackTitle,
        "artist" => ItemKey::TrackArtist,
        "album" => ItemKey::AlbumTitle,
        "albumartist" => ItemKey::AlbumArtist,
        "track" => ItemKey::TrackNumber,
        "tracktotal" => ItemKey::TrackTotal,
        "disc" => ItemKey::DiscNumber,
        "disctotal" => ItemKey::DiscTotal,
        "year" => {
            if ItemKey::Year.map_key(tag_type).is_some() {
                ItemKey::Year
            } else {
                ItemKey::RecordingDate
            }
        }
        "date" => ItemKey::RecordingDate,
        "originalyear" => ItemKey::OriginalReleaseDate,
        "genre" => ItemKey::Genre,
        "composer" => ItemKey::Composer,
        "comment" => ItemKey::Comment,
        "bpm" => {
            if ItemKey::Bpm.map_key(tag_type).is_some() {
                ItemKey::Bpm
            } else {
                ItemKey::IntegerBpm
            }
        }
        "key" => ItemKey::InitialKey,
        "mood" => ItemKey::Mood,
        "grouping" => ItemKey::ContentGroup,
        "label" => {
            if ItemKey::Label.map_key(tag_type).is_some() {
                ItemKey::Label
            } else {
                ItemKey::Publisher
            }
        }
        "isrc" => ItemKey::Isrc,
        "copyright" => ItemKey::CopyrightMessage,
        "conductor" => ItemKey::Conductor,
        "remixer" => ItemKey::Remixer,
        "lyricist" => ItemKey::Lyricist,
        "subtitle" => ItemKey::TrackSubtitle,
        "catalognumber" => ItemKey::CatalogNumber,
        "barcode" => ItemKey::Barcode,
        "producer" => ItemKey::Producer,
        "engineer" => ItemKey::Engineer,
        "musicbrainz_trackid" => ItemKey::MusicBrainzRecordingId,
        "musicbrainz_albumid" => ItemKey::MusicBrainzReleaseId,
        "musicbrainz_artistid" => ItemKey::MusicBrainzArtistId,
        _ => return None,
    })
}

fn raw_key_name(key: ItemKey) -> String {
    format!("{key:?}")
}

fn role_from_lofty(pt: PictureType) -> ArtworkRole {
    match pt {
        PictureType::CoverFront => ArtworkRole::FrontCover,
        PictureType::CoverBack => ArtworkRole::BackCover,
        PictureType::Media => ArtworkRole::Disc,
        PictureType::Leaflet => ArtworkRole::Leaflet,
        PictureType::Artist | PictureType::LeadArtist | PictureType::Band => ArtworkRole::Artist,
        PictureType::BandLogo | PictureType::PublisherLogo => ArtworkRole::Logo,
        PictureType::Illustration => ArtworkRole::Illustration,
        _ => ArtworkRole::Other,
    }
}

fn role_to_lofty(role: ArtworkRole) -> PictureType {
    match role {
        ArtworkRole::FrontCover => PictureType::CoverFront,
        ArtworkRole::BackCover => PictureType::CoverBack,
        ArtworkRole::Disc => PictureType::Media,
        ArtworkRole::Leaflet => PictureType::Leaflet,
        ArtworkRole::Artist => PictureType::Artist,
        ArtworkRole::Logo => PictureType::BandLogo,
        ArtworkRole::Illustration => PictureType::Illustration,
        ArtworkRole::Backdrop | ArtworkRole::Banner | ArtworkRole::Other => PictureType::Other,
    }
}

fn preferred_tag_type(ft: FileType) -> TagType {
    match ft {
        FileType::Flac | FileType::Opus | FileType::Speex | FileType::Vorbis => {
            TagType::VorbisComments
        }
        FileType::Mp4 => TagType::Mp4Ilst,
        FileType::Ape | FileType::Mpc | FileType::WavPack => TagType::Ape,
        _ => TagType::Id3v2,
    }
}

fn is_writable_file_type(ft: FileType) -> bool {
    !matches!(ft, FileType::Custom(_))
}

fn is_lossless(ft: FileType) -> bool {
    matches!(
        ft,
        FileType::Flac | FileType::Wav | FileType::Aiff | FileType::Ape | FileType::WavPack
    )
}

fn codec_name(ft: FileType) -> &'static str {
    match ft {
        FileType::Aac => "AAC",
        FileType::Aiff => "AIFF PCM",
        FileType::Ape => "Monkey's Audio",
        FileType::Flac => "FLAC",
        FileType::Mpeg => "MP3",
        FileType::Mp4 => "AAC / ALAC",
        FileType::Mpc => "Musepack",
        FileType::Opus => "Opus",
        FileType::Vorbis => "Vorbis",
        FileType::Speex => "Speex",
        FileType::Wav => "PCM WAV",
        FileType::WavPack => "WavPack",
        FileType::Custom(_) => "Audio",
        _ => "Audio",
    }
}

fn container_name(ft: FileType) -> &'static str {
    match ft {
        FileType::Aac => "ADTS",
        FileType::Aiff => "AIFF",
        FileType::Ape => "APE",
        FileType::Flac => "FLAC",
        FileType::Mpeg => "MPEG",
        FileType::Mp4 => "MP4 / M4A",
        FileType::Mpc => "Musepack",
        FileType::Opus | FileType::Vorbis | FileType::Speex => "Ogg",
        FileType::Wav => "RIFF WAV",
        FileType::WavPack => "WavPack",
        FileType::Custom(_) => "Unknown",
        _ => "Audio",
    }
}

fn tag_type_label(tt: TagType) -> &'static str {
    match tt {
        TagType::Ape => "APEv2",
        TagType::Id3v1 => "ID3v1",
        TagType::Id3v2 => "ID3v2",
        TagType::Mp4Ilst => "MP4 iTunes",
        TagType::VorbisComments => "Vorbis Comments",
        TagType::RiffInfo => "RIFF INFO",
        TagType::AiffText => "AIFF Text",
        _ => "Metadata",
    }
}

/// Winamp POPM email identifier used when writing `ID3v2` / generic `Popularimeter` tags.
const WINAMP_POPM_EMAIL: &str = "rating@winamp.com";

/// Extracts a 0..=100 rating from `tag`'s `Popularimeter` / `RATING` / `rate` items.
fn extract_tag_rating(tag: &Tag) -> u8 {
    let ratings: Vec<Popularimeter<'_>> = tag.ratings().collect();
    if ratings.is_empty() {
        return 0;
    }
    // Prefer Winamp, MusicBee, or Windows Media Player entries when multiple POPM frames exist.
    let preferred = ratings
        .iter()
        .find(|p| {
            let e = p.email();
            e.eq_ignore_ascii_case(WINAMP_POPM_EMAIL)
                || e.eq_ignore_ascii_case("MusicBee")
                || e.eq_ignore_ascii_case("Windows Media Player 9 Series")
        })
        .or_else(|| ratings.first());
    preferred.map_or(0, |p| u8::from(p.rating()).saturating_mul(20))
}

/// Extracts a 0..=100 rating from normalized tag maps (`fmps_rating`, `rating`, `rate`).
pub(crate) fn rating_from_map(tags: &BTreeMap<String, String>) -> u8 {
    for key in ["fmps_rating", "rating", "rate", "popularimeter"] {
        if let Some(val) = tags.get(key) {
            let parsed = parse_rating_value(val);
            if parsed > 0 {
                return parsed;
            }
        }
    }
    0
}

/// Parses a text rating (`0.0..=1.0` FMPS, `1..=5` stars, `6..=100` percent, or `email|stars|count`)
/// into the canonical `0..=100` scale.
pub(crate) fn parse_rating_value(raw: &str) -> u8 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    // Lofty serialized Popularimeter format: "email|stars|playcount"
    if let Some((_, rest)) = trimmed.split_once('|') {
        if let Some((stars_str, _)) = rest.split_once('|') {
            if let Ok(stars) = stars_str.trim().parse::<u8>() {
                return stars.min(5).saturating_mul(20);
            }
        }
    }
    if let Ok(n) = trimmed.parse::<i32>() {
        if n <= 0 {
            return 0;
        }
        if n <= 5 {
            return (n as u8).saturating_mul(20);
        }
        return n.min(100) as u8;
    }
    if let Ok(f) = trimmed.parse::<f64>() {
        if f <= 0.0 || !f.is_finite() {
            return 0;
        }
        if f <= 1.0 {
            return (f * 100.0).round().clamp(0.0, 100.0) as u8;
        }
        if f <= 5.0 {
            return (f * 20.0).round().clamp(0.0, 100.0) as u8;
        }
        return f.round().clamp(0.0, 100.0) as u8;
    }
    0
}

/// Writes or clears `rating` (`0..=100`, 0 clears) on `tag`, preserving any existing play counter.
fn apply_rating_edit(tag: &mut Tag, rating: u8) {
    let play_counter = tag.ratings().next().map_or(0, |p| p.play_counter);
    tag.remove_key(ItemKey::Popularimeter);
    let stars = ((u16::from(rating.min(100)) + 10) / 20).min(5) as u8;
    if let Ok(star_rating) = StarRating::try_from(stars) {
        let popm = Popularimeter::custom(WINAMP_POPM_EMAIL, star_rating, play_counter);
        tag.insert_text(ItemKey::Popularimeter, popm.to_string());
    }
}
