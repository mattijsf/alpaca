// SPDX-License-Identifier: GPL-3.0-or-later

//! Winamp Skin Museum client for desktop shells: searches and shuffles the public catalog at
//! `skins.webamp.org` and downloads classic `.wsz` skins directly into the listener's `Skins`
//! folder.

use std::fmt::Write as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

const MUSEUM_ENDPOINT: &str = "https://skins.webamp.org/graphql";
const MAX_SKIN_BYTES: u64 = 32 * 1024 * 1024;
const MAX_FILENAME_STEM: usize = 96;

/// One classic skin returned by the Winamp Skin Museum catalog or search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MuseumSkin {
    pub(crate) md5: String,
    pub(crate) filename: String,
    pub(crate) display_name: String,
    pub(crate) download_url: String,
}

/// One paged response from the Winamp Skin Museum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MuseumPage {
    pub(crate) total: u32,
    pub(crate) offset: u32,
    pub(crate) more: bool,
    pub(crate) items: Vec<MuseumSkin>,
}

fn http_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(timeout_secs)))
        .build()
        .into()
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

fn sanitize_query(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn display_name_from_filename(filename: &str) -> String {
    let trimmed = filename.trim();
    let without_ext = trimmed
        .strip_suffix(".wsz")
        .or_else(|| trimmed.strip_suffix(".WSZ"))
        .or_else(|| trimmed.strip_suffix(".wal"))
        .or_else(|| trimmed.strip_suffix(".WAL"))
        .or_else(|| trimmed.strip_suffix(".zip"))
        .or_else(|| trimmed.strip_suffix(".ZIP"))
        .unwrap_or(trimmed);
    let cleaned = without_ext.replace('_', " ");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "Winamp Skin".to_string()
    } else {
        cleaned.to_string()
    }
}

/// Builds a safe, flat filename (ending in `.wsz` or `.wal`) for storing `skin` in the desktop
/// `Skins` folder without path traversal or invalid filesystem characters.
pub(crate) fn safe_skin_filename(filename: &str, md5: &str) -> String {
    let base = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = if Path::new(base)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wal"))
    {
        "wal"
    } else {
        "wsz"
    };
    let stem = base
        .rsplit_once('.')
        .map_or(base, |(stem, _)| stem)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '(' | ')' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_FILENAME_STEM)
        .collect::<String>();
    let stem = stem.trim().trim_matches('.');
    if stem.is_empty() {
        let fallback: String = md5
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(12)
            .collect();
        let fallback = if fallback.is_empty() {
            "skin".to_string()
        } else {
            fallback.to_ascii_lowercase()
        };
        format!("{fallback}.{ext}")
    } else {
        format!("{stem}.{ext}")
    }
}

fn parse_nodes(nodes: Option<&Vec<Value>>) -> Vec<MuseumSkin> {
    let Some(list) = nodes else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|node| {
            let md5 = node.get("md5")?.as_str()?.trim();
            let download_url = node.get("download_url")?.as_str()?.trim();
            if md5.is_empty() || download_url.is_empty() {
                return None;
            }
            let nsfw = node.get("nsfw").and_then(Value::as_bool).unwrap_or(false);
            if nsfw {
                return None;
            }
            let filename = node
                .get("filename")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("{md5}.wsz"), str::to_string);
            let display_name = display_name_from_filename(&filename);
            Some(MuseumSkin {
                md5: md5.to_string(),
                filename,
                display_name,
                download_url: download_url.to_string(),
            })
        })
        .collect()
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn stride_for(length: u64, seed: u64) -> u64 {
    if length < 3 {
        return 1;
    }
    let mut step = (((length as f64) * 0.618_033_988_7) as u64).max(1) | 1;
    step = step.wrapping_add(seed % length);
    while gcd(step, length) != 1 {
        step += 1;
    }
    (step % length).max(1)
}

fn shuffle_page_index(wanted: u64, total_pages: u64, seed: u64) -> u64 {
    if total_pages < 2 || wanted >= total_pages {
        return wanted;
    }
    let stride = stride_for(total_pages, seed);
    let shift = seed.wrapping_mul(2_654_435_761) % total_pages;
    (wanted.wrapping_mul(stride).wrapping_add(shift)) % total_pages
}

fn shuffle_within(items: Vec<MuseumSkin>, page: u64, seed: u64) -> Vec<MuseumSkin> {
    let n = items.len() as u64;
    if n < 2 {
        return items;
    }
    let stride = stride_for(n, seed);
    let shift = page.wrapping_add(seed) % n;
    (0..n)
        .map(|i| {
            let idx = (i.wrapping_mul(stride).wrapping_add(shift) % n) as usize;
            items[idx].clone()
        })
        .collect()
}

/// Parses a GraphQL JSON response from the Winamp Skin Museum.
pub(crate) fn parse_page_json(
    body: &str,
    is_search: bool,
    offset: u32,
    effective_offset: u32,
    clamped_count: u32,
    shuffle_seed: Option<u32>,
) -> Result<MuseumPage, String> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| format!("Skin Museum returned invalid JSON: {e}"))?;
    if let Some(errs) = root.get("errors") {
        return Err(format!("Skin Museum refused request: {errs}"));
    }
    let data = root
        .get("data")
        .ok_or_else(|| "Skin Museum response missing data".to_string())?;
    if is_search {
        let raw_nodes = data.get("search_classic_skins").and_then(Value::as_array);
        let raw_len = raw_nodes.map_or(0, Vec::len);
        let items = parse_nodes(raw_nodes);
        let more = raw_len >= clamped_count as usize;
        let total = if more {
            offset
                .saturating_add(raw_len as u32)
                .saturating_add(clamped_count)
        } else {
            offset.saturating_add(raw_len as u32)
        };
        Ok(MuseumPage {
            total,
            offset,
            more,
            items,
        })
    } else {
        let skins = data
            .get("skins")
            .ok_or_else(|| "Skin Museum response missing skins".to_string())?;
        let total = skins
            .get("count")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
        let raw_nodes = skins.get("nodes").and_then(Value::as_array);
        let raw_len = raw_nodes.map_or(0, Vec::len);
        let mut items = parse_nodes(raw_nodes);
        if let Some(seed) = shuffle_seed {
            let page_idx = u64::from(effective_offset) / u64::from(clamped_count);
            items = shuffle_within(items, page_idx, u64::from(seed));
        }
        let more = offset.saturating_add(raw_len as u32) < total;
        Ok(MuseumPage {
            total,
            offset,
            more,
            items,
        })
    }
}

/// Fetches a page of classic Winamp skins from the Winamp Skin Museum GraphQL endpoint.
pub(crate) fn fetch_page(
    query: Option<&str>,
    offset: u32,
    count: u32,
    shuffle_seed: Option<u32>,
) -> Result<MuseumPage, String> {
    let clamped_count = count.clamp(1, 60);
    let trimmed = query.map(sanitize_query).unwrap_or_default();
    let is_search = !trimmed.is_empty();
    let effective_offset = if is_search {
        offset
    } else if let Some(seed) = shuffle_seed {
        let pages = (90_000 / u64::from(clamped_count)).max(2);
        let wanted_page = u64::from(offset) / u64::from(clamped_count);
        let dealt = shuffle_page_index(wanted_page, pages, u64::from(seed));
        (dealt * u64::from(clamped_count)) as u32
    } else {
        offset
    };

    let gql = if is_search {
        let escaped = trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "{{ search_classic_skins(query: \"{escaped}\", first: {clamped_count}, offset: {offset}) \
             {{ md5 filename download_url nsfw }} }}"
        )
    } else {
        format!(
            "{{ skins(sort: MUSEUM, first: {clamped_count}, offset: {effective_offset}) \
             {{ count nodes {{ ... on ClassicSkin \
             {{ md5 filename download_url nsfw }} }} }} }}"
        )
    };

    let url = format!("{MUSEUM_ENDPOINT}?query={}", percent_encode(&gql));
    let body = http_agent(20)
        .get(&url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Skin Museum request failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Skin Museum read failed: {e}"))?;

    parse_page_json(
        &body,
        is_search,
        offset,
        effective_offset,
        clamped_count,
        shuffle_seed,
    )
}

/// Checks that `bytes` is a non-empty valid zip archive (`.wsz`/`.wal`).
pub(crate) fn validate_skin_archive(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 4 {
        return Err("Downloaded skin archive is empty".to_string());
    }
    zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("Downloaded file is not a valid skin archive: {e}"))?;
    Ok(())
}

/// Downloads `skin` into `skins_dir` and returns its path on disk.
pub(crate) fn download_skin(skins_dir: &Path, skin: &MuseumSkin) -> Result<PathBuf, String> {
    if !skin.download_url.starts_with("https://") && !skin.download_url.starts_with("http://") {
        return Err("Skin Museum returned an invalid download URL".to_string());
    }
    std::fs::create_dir_all(skins_dir)
        .map_err(|e| format!("Could not create Skins folder: {e}"))?;
    let name = safe_skin_filename(&skin.filename, &skin.md5);
    let dest = skins_dir.join(&name);
    if dest.is_file() {
        return Ok(dest);
    }
    let bytes = http_agent(45)
        .get(&skin.download_url)
        .call()
        .map_err(|e| format!("Skin download failed: {e}"))?
        .into_body()
        .with_config()
        .limit(MAX_SKIN_BYTES)
        .read_to_vec()
        .map_err(|e| format!("Skin read failed: {e}"))?;
    validate_skin_archive(&bytes)?;
    let part = skins_dir.join(format!(".{name}.part"));
    std::fs::write(&part, &bytes).map_err(|e| format!("Could not write skin: {e}"))?;
    std::fs::rename(&part, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("Could not save skin: {e}")
    })?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn parses_browse_and_filters_nsfw() {
        let body = r#"{
            "data": {
                "skins": {
                    "count": 100000,
                    "nodes": [
                        {
                            "md5": "0123456789abcdef",
                            "filename": "Matrix_Green.wsz",
                            "download_url": "https://r2.webampskins.org/skins/0123456789abcdef.wsz",
                            "nsfw": false
                        },
                        {
                            "md5": "fedcba9876543210",
                            "filename": "Hidden.wsz",
                            "download_url": "https://r2.webampskins.org/skins/fedcba9876543210.wsz",
                            "nsfw": true
                        }
                    ]
                }
            }
        }"#;
        let page = parse_page_json(body, false, 0, 0, 40, None).expect("parse browse");
        assert_eq!(page.total, 100_000);
        assert!(page.more);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].display_name, "Matrix Green");
    }

    #[test]
    fn parses_search_and_sanitizes_filenames() {
        let body = r#"{
            "data": {
                "search_classic_skins": [
                    {
                        "md5": "abcdef0123456789",
                        "filename": "../../Cyber/Amp:2000.wsz",
                        "download_url": "https://r2.webampskins.org/skins/abcdef0123456789.wsz",
                        "nsfw": false
                    }
                ]
            }
        }"#;
        let page = parse_page_json(body, true, 0, 0, 40, None).expect("parse search");
        assert!(!page.more);
        assert_eq!(page.items.len(), 1);
        assert_eq!(
            safe_skin_filename(&page.items[0].filename, &page.items[0].md5),
            "Amp_2000.wsz"
        );
        assert_eq!(
            safe_skin_filename("../../../.wsz", "ABCDEF0123456789"),
            "abcdef012345.wsz"
        );
    }

    #[test]
    fn validates_zip_archives() {
        assert!(validate_skin_archive(b"not a zip").is_err());
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            writer
                .start_file("main.bmp", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"BM").unwrap();
            writer.finish().unwrap();
        }
        assert!(validate_skin_archive(&cursor.into_inner()).is_ok());
    }
}
