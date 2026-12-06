// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-platform Winamp Skin Museum client, thumbnail disk cache, and installed skin store.
//!
//! Shared by both iOS and Android via `core/mobile-ffi` (`AlpacaSkinSession`), eliminating
//! duplicated HTTP clients and JSON parsers in the thin mobile shells.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const MUSEUM_ENDPOINT: &str = "https://skins.webamp.org/graphql";
const MAX_SKIN_BYTES: u64 = 32 * 1024 * 1024;
const MAX_THUMB_BYTES: u64 = 4 * 1024 * 1024;

/// One classic skin returned by the Winamp Skin Museum catalog or search.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MuseumSkinVm {
    /// Content hash identifying the skin archive.
    pub md5: String,
    /// Original archive filename (e.g. `"Base-2.91.wsz"`).
    pub filename: String,
    /// Public screenshot preview URL.
    pub screenshot_url: String,
    /// Public `.wsz` download URL.
    pub download_url: String,
    /// Optional museum web page URL.
    pub museum_url: Option<String>,
    /// Optional author readme text shipped inside the skin archive.
    pub readme_text: Option<String>,
    /// Whether the museum flagged this skin as NSFW.
    pub nsfw: bool,
}

/// One paged response from the Winamp Skin Museum.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MuseumPageVm {
    /// Total matching skins (exact for browse, estimated for search).
    pub total: u32,
    /// Starting offset of this page.
    pub offset: u32,
    /// Whether more pages are available after this one.
    pub more: bool,
    /// Skins on this page.
    pub items: Vec<MuseumSkinVm>,
}

/// One locally installed skin downloaded from the museum.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledSkinVm {
    /// Unique selector ID passed to `select_skin` (e.g. `"installed:<md5>"`).
    pub id: String,
    /// Content hash of the archive.
    pub md5: String,
    /// Human-readable display name.
    pub name: String,
    /// Original filename (`.wsz` or `.wal`).
    pub filename: String,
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
                use std::fmt::Write;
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

fn parse_nodes(nodes: Option<&Vec<Value>>) -> Vec<MuseumSkinVm> {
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
            let filename = node
                .get("filename")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("{md5}.wsz"), str::to_string);
            let screenshot_url = node
                .get("screenshot_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let museum_url = node
                .get("museum_url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let readme_text = node
                .get("readme_text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let nsfw = node.get("nsfw").and_then(Value::as_bool).unwrap_or(false);
            if nsfw {
                return None;
            }
            Some(MuseumSkinVm {
                md5: md5.to_string(),
                filename,
                screenshot_url,
                download_url: download_url.to_string(),
                museum_url,
                readme_text,
                nsfw,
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

fn shuffle_within(items: Vec<MuseumSkinVm>, page: u64, seed: u64) -> Vec<MuseumSkinVm> {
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

/// Fetches a page of Winamp skins from the public Winamp Skin Museum GraphQL endpoint.
///
/// When `shuffle_seed` is `Some(seed)` and `query` is empty, pages and items within each page
/// are deterministically permuted across the ~100,000 skin catalog without extra network calls.
///
/// # Errors
/// Returns an error string if the network request fails or the museum returns invalid JSON.
pub fn fetch_museum_page(
    query: Option<&str>,
    offset: u32,
    count: u32,
    shuffle_seed: Option<u32>,
) -> Result<MuseumPageVm, String> {
    let clamped_count = count.clamp(1, 60);
    let trimmed = query.map(sanitize_query).unwrap_or_default();
    let is_search = !trimmed.is_empty();
    let effective_offset = if is_search {
        offset
    } else if let Some(seed) = shuffle_seed {
        // Museum holds ~100k skins; ~3,000 full pages at 30/page keeps offsets in valid range.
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
             {{ md5 filename download_url screenshot_url museum_url readme_text nsfw }} }}"
        )
    } else {
        format!(
            "{{ skins(sort: MUSEUM, first: {clamped_count}, offset: {effective_offset}) \
             {{ count nodes {{ ... on ClassicSkin \
             {{ md5 filename download_url screenshot_url museum_url readme_text nsfw }} }} }} }}"
        )
    };

    let url = format!("{MUSEUM_ENDPOINT}?query={}", percent_encode(&gql));
    let body = http_agent(20)
        .get(&url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("museum request failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("museum read failed: {e}"))?;

    let root: Value =
        serde_json::from_str(&body).map_err(|e| format!("museum invalid json: {e}"))?;
    if let Some(errs) = root.get("errors") {
        return Err(format!("museum refused: {errs}"));
    }
    let data = root
        .get("data")
        .ok_or_else(|| "museum response missing data".to_string())?;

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
        Ok(MuseumPageVm {
            total,
            offset,
            more,
            items,
        })
    } else {
        let skins = data
            .get("skins")
            .ok_or_else(|| "museum response missing skins".to_string())?;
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
        Ok(MuseumPageVm {
            total,
            offset,
            more,
            items,
        })
    }
}

fn sanitize_md5(md5: &str) -> Result<String, String> {
    let clean: String = md5
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_lowercase();
    if clean.len() < 8 {
        return Err("invalid skin md5".to_string());
    }
    Ok(clean)
}

fn skins_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skins")
}

fn thumbs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skins-cache")
}

/// Fetches a museum skin screenshot PNG, caching it under `<data_dir>/skins-cache/<md5>.png`.
///
/// # Errors
/// Returns an error string if the download fails.
pub fn fetch_thumbnail(data_dir: &Path, md5: &str, url: &str) -> Result<Vec<u8>, String> {
    let clean = sanitize_md5(md5)?;
    let dir = thumbs_dir(data_dir);
    let _ = fs::create_dir_all(&dir);
    let cache_path = dir.join(format!("{clean}.png"));
    if let Ok(bytes) = fs::read(&cache_path) {
        if !bytes.is_empty() {
            return Ok(bytes);
        }
    }
    let bytes = http_agent(15)
        .get(url)
        .call()
        .map_err(|e| format!("thumbnail request failed: {e}"))?
        .into_body()
        .with_config()
        .limit(MAX_THUMB_BYTES)
        .read_to_vec()
        .map_err(|e| format!("thumbnail read failed: {e}"))?;
    let _ = fs::write(&cache_path, &bytes);
    Ok(bytes)
}

fn display_name_from_filename(filename: &str) -> String {
    let trimmed = filename.trim();
    let without_ext = trimmed
        .strip_suffix(".wsz")
        .or_else(|| trimmed.strip_suffix(".WSZ"))
        .or_else(|| trimmed.strip_suffix(".wal"))
        .or_else(|| trimmed.strip_suffix(".WAL"))
        .or_else(|| trimmed.strip_suffix(".zip"))
        .unwrap_or(trimmed);
    without_ext.replace('_', " ").trim().to_string()
}

/// Downloads a museum skin archive to `<data_dir>/skins/` and writes its metadata sidecar.
///
/// # Errors
/// Returns an error string if the download or disk write fails.
pub fn install_skin(
    data_dir: &Path,
    md5: &str,
    filename: &str,
    download_url: &str,
) -> Result<InstalledSkinVm, String> {
    let clean = sanitize_md5(md5)?;
    let dir = skins_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("create skins dir failed: {e}"))?;

    let ext = if filename.to_ascii_lowercase().ends_with(".wal") {
        "wal"
    } else {
        "wsz"
    };
    let archive_path = dir.join(format!("{clean}.{ext}"));
    if !archive_path.exists() {
        let bytes = http_agent(45)
            .get(download_url)
            .call()
            .map_err(|e| format!("skin download failed: {e}"))?
            .into_body()
            .with_config()
            .limit(MAX_SKIN_BYTES)
            .read_to_vec()
            .map_err(|e| format!("skin read failed: {e}"))?;
        if bytes.len() < 4 {
            return Err("downloaded skin archive is empty".to_string());
        }
        fs::write(&archive_path, &bytes).map_err(|e| format!("write skin failed: {e}"))?;
    }

    let safe_name = if filename.trim().is_empty() {
        format!("{clean}.{ext}")
    } else {
        filename.trim().to_string()
    };
    let installed = InstalledSkinVm {
        id: format!("installed:{clean}"),
        md5: clean.clone(),
        name: display_name_from_filename(&safe_name),
        filename: safe_name,
    };
    let meta_path = dir.join(format!("{clean}.json"));
    if let Ok(json) = serde_json::to_string_pretty(&installed) {
        let _ = fs::write(meta_path, json);
    }
    Ok(installed)
}

/// Lists all locally installed museum skins in `<data_dir>/skins/`, sorted by display name.
pub fn list_installed_skins(data_dir: &Path) -> Vec<InstalledSkinVm> {
    let dir = skins_dir(data_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(item) = serde_json::from_str::<InstalledSkinVm>(&raw) {
                if resolve_installed_archive(data_dir, &item.md5).is_some() {
                    out.push(item);
                }
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Resolves an installed skin's archive path and original filename from `<data_dir>/skins/`.
pub fn resolve_installed_archive(data_dir: &Path, md5: &str) -> Option<(PathBuf, String)> {
    let clean = sanitize_md5(md5).ok()?;
    let dir = skins_dir(data_dir);
    let wsz = dir.join(format!("{clean}.wsz"));
    if wsz.exists() {
        return Some((wsz, format!("{clean}.wsz")));
    }
    let wal = dir.join(format!("{clean}.wal"));
    if wal.exists() {
        return Some((wal, format!("{clean}.wal")));
    }
    None
}

/// Reads the persisted active skin ID (`"classic"`, `"modern"`, or `"installed:<md5>"`).
pub fn load_active_skin_id(data_dir: &Path) -> String {
    let path = skins_dir(data_dir).join("active.txt");
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "classic".to_string())
}

/// Persists the active skin ID under `<data_dir>/skins/active.txt`.
pub fn save_active_skin_id(data_dir: &Path, id: &str) {
    let dir = skins_dir(data_dir);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("active.txt"), id.trim());
}

/// Imports a local `.wsz` or `.wal` skin archive into `<data_dir>/skins/`.
///
/// # Errors
/// Returns an error string if the source file cannot be read or copied.
pub fn import_skin_file(data_dir: &Path, source_path: &Path) -> Result<InstalledSkinVm, String> {
    let bytes = fs::read(source_path).map_err(|e| format!("read skin file failed: {e}"))?;
    if bytes.len() < 4 {
        return Err("skin archive is empty".to_string());
    }
    let filename = source_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imported.wsz")
        .to_string();
    let ext = if filename.to_ascii_lowercase().ends_with(".wal") {
        "wal"
    } else {
        "wsz"
    };
    // Deterministic hex ID from FNV-1a 64-bit hash of archive bytes.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let hex_id = format!("{hash:016x}");
    let dir = skins_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("create skins dir failed: {e}"))?;
    fs::write(dir.join(format!("{hex_id}.{ext}")), &bytes)
        .map_err(|e| format!("write skin failed: {e}"))?;
    let installed = InstalledSkinVm {
        id: format!("installed:{hex_id}"),
        md5: hex_id.clone(),
        name: display_name_from_filename(&filename),
        filename,
    };
    if let Ok(json) = serde_json::to_string_pretty(&installed) {
        let _ = fs::write(dir.join(format!("{hex_id}.json")), json);
    }
    Ok(installed)
}

/// Deletes a locally installed skin from `<data_dir>/skins/`.
///
/// # Errors
/// Returns an error string if `md5` is invalid.
pub fn delete_installed_skin(data_dir: &Path, md5: &str) -> Result<(), String> {
    let clean = sanitize_md5(md5)?;
    let dir = skins_dir(data_dir);
    for ext in ["wsz", "wal", "json"] {
        let path = dir.join(format!("{clean}.{ext}"));
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
    if load_active_skin_id(data_dir) == format!("installed:{clean}") {
        save_active_skin_id(data_dir, "classic");
    }
    Ok(())
}

/// One saved track or internet radio bookmark.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookmarkVm {
    /// Display title for the bookmark.
    pub title: String,
    /// Track path, `<source>:<id>`, or HTTP/HTTPS stream URL.
    pub location: String,
}

fn bookmarks_path(data_dir: &Path) -> PathBuf {
    data_dir.join("bookmarks.json")
}

/// Lists all saved bookmarks from `<data_dir>/bookmarks.json`.
pub fn list_bookmarks(data_dir: &Path) -> Vec<BookmarkVm> {
    fs::read_to_string(bookmarks_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<BookmarkVm>>(&raw).ok())
        .unwrap_or_default()
}

/// Adds or updates a bookmark and returns the updated list.
pub fn add_bookmark(data_dir: &Path, title: &str, location: &str) -> Vec<BookmarkVm> {
    let loc = location.trim();
    if loc.is_empty() {
        return list_bookmarks(data_dir);
    }
    let label = if title.trim().is_empty() {
        loc.to_string()
    } else {
        title.trim().to_string()
    };
    let mut list = list_bookmarks(data_dir);
    list.retain(|b| b.location != loc);
    list.insert(
        0,
        BookmarkVm {
            title: label,
            location: loc.to_string(),
        },
    );
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = fs::write(bookmarks_path(data_dir), json);
    }
    list
}

/// Removes a bookmark by location and returns the updated list.
pub fn remove_bookmark(data_dir: &Path, location: &str) -> Vec<BookmarkVm> {
    let mut list = list_bookmarks(data_dir);
    list.retain(|b| b.location != location);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = fs::write(bookmarks_path(data_dir), json);
    }
    list
}
