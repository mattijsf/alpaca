// SPDX-License-Identifier: GPL-3.0-or-later

//! Installing third-party desktop music source plugins from a GitHub repository/release
//! address or a local `.zip` archive, with SHA-256 verification and update checks.
//!
//! No store or catalog is used: the listener supplies a GitHub address or a downloaded
//! archive. Unpacking writes fresh files directly into `Sources/<id>/`, so platform
//! quarantine flags on downloaded archives are not carried over.

use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

/// Maximum bytes downloaded or read for one plugin archive (128 MiB).
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum total unpacked bytes for one plugin (256 MiB).
const MAX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum files in one plugin archive.
const MAX_ENTRIES: usize = 512;
/// Maximum bytes read for a GitHub API JSON or checksum file (4 MiB).
const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
/// Origin metadata file kept beside `source.txt` for plugins installed from GitHub.
const ORIGIN_FILE: &str = "origin.txt";

/// Result of installing a plugin into `Sources/<id>/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    /// Folder id under `Sources/`.
    pub(crate) id: String,
    /// Human-readable plugin name from `source.txt`.
    pub(crate) name: String,
    /// Installed release tag, if installed from GitHub.
    pub(crate) tag: Option<String>,
}

/// Recorded GitHub origin of an installed plugin, for update checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) repo: String,
    pub(crate) tag: String,
}

/// Platform and CPU architecture used to pick a release archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) os: &'static str,
    pub(crate) arch: &'static str,
}

impl Target {
    pub(crate) fn current() -> Target {
        Target {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
        }
    }
}

/// Parsed user input for installing a plugin by address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Address {
    /// A GitHub repository (`owner/repo`), resolved via `/releases/latest`.
    GitHubRepo { owner: String, repo: String },
    /// A direct GitHub release asset URL (`.../releases/download/<tag>/<file>.zip`).
    GitHubReleaseFile {
        owner: String,
        repo: String,
        tag: String,
        asset: String,
        url: String,
    },
}

/// Minimal HTTP interface so release resolution, SHA-256 checks, and updates are tested
/// offline without hitting GitHub.
pub(crate) trait Http: Send + Sync {
    fn get_text(&self, url: &str) -> Result<String, String>;
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Live HTTP client over `ureq`.
pub(crate) struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub(crate) fn new() -> UreqHttp {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        UreqHttp { agent }
    }
}

impl Http for UreqHttp {
    fn get_text(&self, url: &str) -> Result<String, String> {
        let response = self
            .agent
            .get(url)
            .header("User-Agent", "Alpaca")
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| format!("Could not reach {url}: {e}"))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("Server answered with HTTP {status}"));
        }
        let mut text = String::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_TEXT_BYTES)
            .read_to_string(&mut text)
            .map_err(|e| format!("Download stopped part way: {e}"))?;
        Ok(text)
    }

    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let response = self
            .agent
            .get(url)
            .header("User-Agent", "Alpaca")
            .call()
            .map_err(|e| format!("Could not reach {url}: {e}"))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("Server answered with HTTP {status}"));
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_ARCHIVE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Download stopped part way: {e}"))?;
        if (bytes.len() as u64) > MAX_ARCHIVE_BYTES {
            return Err("Plugin archive is larger than 128 MB.".into());
        }
        Ok(bytes)
    }
}

/// Parses a GitHub repository (`owner/repo` or `https://github.com/owner/repo`) or a
/// GitHub release `.zip` URL.
pub(crate) fn parse_address(raw: &str) -> Result<Address, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository or release address.".into());
    }
    let path = if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://github.com/") {
        rest
    } else if trimmed.contains("://") {
        return Err("Only github.com repository and release addresses are supported.".into());
    } else {
        trimmed
    };
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return Err("Enter a GitHub repository like owner/repo.".into());
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !valid_slug(owner) || !valid_slug(repo) {
        return Err("Invalid GitHub repository address.".into());
    }
    if parts.len() >= 5 && parts[2] == "releases" && parts[3] == "download" {
        let tag = parts[4];
        let asset = parts[5..].join("/");
        if asset.to_ascii_lowercase().ends_with(".zip") {
            let url = format!("https://github.com/{owner}/{repo}/releases/download/{tag}/{asset}");
            return Ok(Address::GitHubReleaseFile {
                owner: owner.into(),
                repo: repo.into(),
                tag: tag.into(),
                asset,
                url,
            });
        }
        return Err("Release file must be a .zip archive.".into());
    }
    Ok(Address::GitHubRepo {
        owner: owner.into(),
        repo: repo.into(),
    })
}

/// Installs a plugin from a local `.zip` archive into `sources_dir`.
pub(crate) fn install_file(archive_path: &Path, sources_dir: &Path) -> Result<Installed, String> {
    let meta = fs::metadata(archive_path)
        .map_err(|e| format!("Could not open {}: {e}", archive_path.display()))?;
    if meta.len() > MAX_ARCHIVE_BYTES {
        return Err("Plugin archive is larger than 128 MB.".into());
    }
    let bytes = fs::read(archive_path)
        .map_err(|e| format!("Could not read {}: {e}", archive_path.display()))?;
    let fallback = archive_path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    install_zip_bytes(&bytes, sources_dir, &fallback, None)
}

/// Downloads, verifies SHA-256, and installs a plugin from a GitHub repository or release
/// file address into `sources_dir`.
pub(crate) fn install_github(
    raw: &str,
    sources_dir: &Path,
    target: Target,
    http: &dyn Http,
) -> Result<Installed, String> {
    let address = parse_address(raw)?;
    let (repo_slug, tag, asset_name, download_url, expected_sha) = match address {
        Address::GitHubRepo { owner, repo } => {
            let api_url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
            let json_text = http.get_text(&api_url)?;
            let release: Value = serde_json::from_str(&json_text)
                .map_err(|_| "GitHub did not return a valid release.".to_string())?;
            let tag = release
                .get("tag_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let picked = pick_release_asset(&release, target, http)?;
            (
                format!("{owner}/{repo}"),
                tag,
                picked.name,
                picked.url,
                picked.sha256,
            )
        }
        Address::GitHubReleaseFile {
            owner,
            repo,
            tag,
            asset,
            url,
        } => {
            let api_url =
                format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
            let json_text = http.get_text(&api_url)?;
            let release: Value = serde_json::from_str(&json_text)
                .map_err(|_| "GitHub did not return a valid release.".to_string())?;
            let expected = find_asset_sha256(&release, &asset, http)?;
            (format!("{owner}/{repo}"), tag, asset, url, expected)
        }
    };

    let bytes = http.get_bytes(&download_url)?;
    let actual_sha = sha256_hex(&bytes);
    if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        return Err(format!(
            "SHA-256 mismatch for {asset_name}: expected {expected_sha}, got {actual_sha}."
        ));
    }

    let fallback = asset_name
        .strip_suffix(".zip")
        .or_else(|| asset_name.strip_suffix(".ZIP"))
        .unwrap_or(&asset_name);
    let origin = Origin {
        repo: repo_slug,
        tag,
    };
    install_zip_bytes(&bytes, sources_dir, fallback, Some(&origin))
}

/// Checks whether a newer GitHub release exists for the plugin in `plugin_dir`.
/// Returns `Ok(Some(new_tag))` when an update is available, `Ok(None)` when up to date.
pub(crate) fn check_update(plugin_dir: &Path, http: &dyn Http) -> Result<Option<String>, String> {
    let Some(origin) = read_origin(plugin_dir) else {
        return Ok(None);
    };
    let api_url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        origin.repo
    );
    let json_text = http.get_text(&api_url)?;
    let release: Value = serde_json::from_str(&json_text)
        .map_err(|_| "GitHub did not return a valid release.".to_string())?;
    let latest = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if latest.is_empty() || latest == origin.tag {
        Ok(None)
    } else {
        Ok(Some(latest.to_string()))
    }
}

/// Reads `origin.txt` from a plugin folder, if installed from GitHub.
pub(crate) fn read_origin(plugin_dir: &Path) -> Option<Origin> {
    let text = fs::read_to_string(plugin_dir.join(ORIGIN_FILE)).ok()?;
    let mut repo = String::new();
    let mut tag = String::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('\t') {
            match k {
                "repo" => repo = v.trim().to_string(),
                "tag" => tag = v.trim().to_string(),
                _ => {}
            }
        }
    }
    if repo.is_empty() || tag.is_empty() {
        None
    } else {
        Some(Origin { repo, tag })
    }
}

struct PickedAsset {
    name: String,
    url: String,
    sha256: String,
}

fn pick_release_asset(
    release: &Value,
    target: Target,
    http: &dyn Http,
) -> Result<PickedAsset, String> {
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "Release has no downloadable files.".to_string())?;
    let zips: Vec<(&str, &str, Option<&str>)> = assets
        .iter()
        .filter_map(|a| {
            let name = a.get("name").and_then(Value::as_str)?;
            let url = a.get("browser_download_url").and_then(Value::as_str)?;
            let digest = a.get("digest").and_then(Value::as_str);
            name.to_ascii_lowercase()
                .ends_with(".zip")
                .then_some((name, url, digest))
        })
        .collect();
    if zips.is_empty() {
        return Err("Release has no .zip archive for this computer.".into());
    }

    let best = zips
        .iter()
        .filter_map(|&(name, url, digest)| {
            let score = platform_score(name, target);
            (score > 0).then_some((score, name, url, digest))
        })
        .max_by_key(|(score, _, _, _)| *score)
        .ok_or_else(|| {
            format!(
                "No release archive matches this system ({}-{}).",
                target.os, target.arch
            )
        })?;

    let sha256 = if let Some(hex) = best.3.and_then(parse_digest_field) {
        hex
    } else {
        find_asset_sha256(release, best.1, http)?
    };

    Ok(PickedAsset {
        name: best.1.to_string(),
        url: best.2.to_string(),
        sha256,
    })
}

fn find_asset_sha256(release: &Value, asset_name: &str, http: &dyn Http) -> Result<String, String> {
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "Release has no files.".to_string())?;

    // 1. Check GitHub's built-in `digest: "sha256:<hex>"` on the asset itself.
    for asset in assets {
        if asset.get("name").and_then(Value::as_str) == Some(asset_name) {
            if let Some(hex) = asset
                .get("digest")
                .and_then(Value::as_str)
                .and_then(parse_digest_field)
            {
                return Ok(hex);
            }
        }
    }

    // 2. Look for `<asset>.sha256` or a release-wide checksum file (`SHA256SUMS`, `checksums.txt`).
    let sidecar = format!("{asset_name}.sha256");
    let checksum_url = assets
        .iter()
        .find_map(|a| {
            let name = a.get("name").and_then(Value::as_str)?;
            let url = a.get("browser_download_url").and_then(Value::as_str)?;
            let lower = name.to_ascii_lowercase();
            let matches = name.eq_ignore_ascii_case(&sidecar)
                || lower == "sha256sums"
                || lower == "sha256sums.txt"
                || lower == "checksums.txt"
                || lower == "checksums.sha256";
            matches.then_some(url)
        })
        .ok_or_else(|| format!("Release does not publish a SHA-256 checksum for {asset_name}."))?;

    let text = http.get_text(checksum_url)?;
    parse_checksum_text(&text, asset_name)
        .ok_or_else(|| format!("SHA-256 checksum for {asset_name} was not found in release."))
}

fn parse_digest_field(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?.trim();
    is_sha256_hex(hex).then(|| hex.to_ascii_lowercase())
}

fn parse_checksum_text(text: &str, asset_name: &str) -> Option<String> {
    let mut single_hash: Option<String> = None;
    let mut line_count = 0usize;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        line_count += 1;
        let mut parts = line.split_whitespace();
        let first = parts.next()?;
        if !is_sha256_hex(first) {
            continue;
        }
        if let Some(file) = parts.next() {
            let clean = file
                .trim_start_matches('*')
                .rsplit('/')
                .next()
                .unwrap_or(file);
            if clean == asset_name {
                return Some(first.to_ascii_lowercase());
            }
        } else {
            single_hash = Some(first.to_ascii_lowercase());
        }
    }
    if line_count == 1 {
        single_hash
    } else {
        None
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn platform_score(name: &str, target: Target) -> u32 {
    let lower = name.to_ascii_lowercase();
    let os_tokens: &[&str] = match target.os {
        "macos" => &["macos", "darwin", "apple-darwin", "osx"],
        "windows" => &["windows", "win64", "win32", "pc-windows"],
        "linux" => &["linux"],
        _ => &[],
    };
    let other_os_tokens: &[&str] = match target.os {
        "macos" => &["windows", "win64", "linux"],
        "windows" => &["macos", "darwin", "linux"],
        "linux" => &["macos", "darwin", "windows", "win64"],
        _ => &[],
    };
    if other_os_tokens.iter().any(|t| lower.contains(t)) {
        return 0;
    }
    if !os_tokens.iter().any(|t| lower.contains(t)) {
        return 0;
    }

    let arch_tokens: &[&str] = match target.arch {
        "aarch64" => &["aarch64", "arm64"],
        "x86_64" => &["x86_64", "amd64", "x64"],
        _ => &[],
    };
    let other_arch_tokens: &[&str] = match target.arch {
        "aarch64" => &["x86_64", "amd64", "x64"],
        "x86_64" => &["aarch64", "arm64"],
        _ => &[],
    };
    if other_arch_tokens.iter().any(|t| lower.contains(t)) {
        return 0;
    }
    if arch_tokens.iter().any(|t| lower.contains(t)) {
        2
    } else {
        1
    }
}

/// Validates and unpacks a `.zip` archive into `sources_dir/<id>/`.
pub(crate) fn install_zip_bytes(
    bytes: &[u8],
    sources_dir: &Path,
    fallback_id: &str,
    origin: Option<&Origin>,
) -> Result<Installed, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("Not a valid .zip archive: {e}"))?;
    if archive.is_empty() {
        return Err("Plugin archive is empty.".into());
    }
    if archive.len() > MAX_ENTRIES {
        return Err(format!("Plugin archive has more than {MAX_ENTRIES} files."));
    }

    // Locate `source.txt` either at the archive root or one folder deep.
    let (prefix, manifest_text) = find_manifest(&mut archive)?;
    let manifest = parse_manifest(&manifest_text)?;

    let raw_id = prefix
        .as_deref()
        .filter(|p| !p.is_empty())
        .or_else(|| (!fallback_id.is_empty()).then_some(fallback_id))
        .unwrap_or(&manifest.run_program);
    let id = sanitize_id(raw_id)?;

    fs::create_dir_all(sources_dir).map_err(|e| format!("Could not create Sources folder: {e}"))?;
    let staging = sources_dir.join(format!(".install-{id}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("Could not prepare install folder: {e}"))?;

    if let Err(err) = unpack_entries(
        &mut archive,
        prefix.as_deref(),
        &staging,
        &manifest.run_program,
    ) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }

    if let Some(origin) = origin {
        let origin_text = format!("repo\t{}\ntag\t{}\n", origin.repo, origin.tag);
        if let Err(e) = fs::write(staging.join(ORIGIN_FILE), origin_text) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("Could not record plugin origin: {e}"));
        }
    }

    let dest = sources_dir.join(&id);
    if dest.exists() {
        fs::remove_dir_all(&dest)
            .map_err(|e| format!("Could not replace existing plugin {id}: {e}"))?;
    }
    if let Err(e) = fs::rename(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("Could not finish installing {id}: {e}"));
    }

    Ok(Installed {
        id,
        name: manifest.name,
        tag: origin.map(|o| o.tag.clone()),
    })
}

struct Manifest {
    name: String,
    run_program: String,
}

fn find_manifest(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
) -> Result<(Option<String>, String), String> {
    let mut found: Option<(Option<String>, String)> = None;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Could not read archive entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|e| format!("Invalid entry name in archive: {e}"))?;
        let rel = safe_rel_path(&name)?;
        let comps: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let prefix = match comps.as_slice() {
            [file] if file == "source.txt" => Some(None),
            [dir, file] if file == "source.txt" => Some(Some(dir.clone())),
            _ => None,
        };
        if let Some(prefix) = prefix {
            let mut text = String::new();
            entry
                .by_ref()
                .take(64 * 1024)
                .read_to_string(&mut text)
                .map_err(|e| format!("Could not read source.txt: {e}"))?;
            found = Some((prefix, text));
            break;
        }
    }
    found.ok_or_else(|| "Archive does not contain a source.txt manifest.".into())
}

fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let mut name = String::new();
    let mut run_program = String::new();
    let mut api = String::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let mut parts = line.split('\t');
        match (parts.next(), parts.next()) {
            (Some("name"), Some(v)) => name = v.trim().to_string(),
            (Some("run"), Some(v)) => run_program = v.trim().to_string(),
            (Some("api"), Some(v)) => api = v.trim().to_string(),
            _ => {}
        }
    }
    if name.is_empty() || run_program.is_empty() {
        return Err("source.txt must declare both name and run.".into());
    }
    if !api.is_empty() {
        let Some(version) = alpaca_sources::Version::read(&api) else {
            return Err(format!("source.txt has an unreadable api version: {api}"));
        };
        if version.major != alpaca_sources::VERSION.major {
            return Err(format!(
                "{name} requires source contract {api}, which is not compatible with {}.",
                alpaca_sources::VERSION
            ));
        }
    }
    Ok(Manifest { name, run_program })
}

fn unpack_entries(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    prefix: Option<&str>,
    dest: &Path,
    run_program: &str,
) -> Result<(), String> {
    let mut total_written = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Could not read archive entry: {e}"))?;
        if entry.is_symlink() {
            return Err("Plugin archives may not contain symbolic links.".into());
        }
        let name = entry
            .name()
            .map_err(|e| format!("Invalid entry name in archive: {e}"))?;
        let rel = safe_rel_path(&name)?;
        let stripped = match prefix {
            Some(dir) => match rel.strip_prefix(dir) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            },
            None => rel,
        };
        if stripped.as_os_str().is_empty() {
            continue;
        }
        let out_path = dest.join(&stripped);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Could not create folder: {e}"))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
        }
        let mut buf = Vec::new();
        entry
            .by_ref()
            .take(MAX_UNPACKED_BYTES - total_written + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Could not unpack {}: {e}", stripped.display()))?;
        total_written = total_written.saturating_add(buf.len() as u64);
        if total_written > MAX_UNPACKED_BYTES {
            return Err("Unpacked plugin is larger than 256 MB.".into());
        }
        fs::write(&out_path, &buf)
            .map_err(|e| format!("Could not write {}: {e}", stripped.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let is_run = stripped == Path::new(run_program)
                || stripped.file_name().is_some_and(|n| n == run_program);
            let mode = entry.unix_mode().unwrap_or(0o644);
            if is_run || (mode & 0o111) != 0 {
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(0o755));
            }
        }
        #[cfg(not(unix))]
        let _ = run_program;
    }
    Ok(())
}

fn safe_rel_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Unsafe path in plugin archive: {raw}"));
            }
        }
    }
    Ok(clean)
}

fn sanitize_id(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '.' {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        Err("Could not determine a valid folder name for this plugin.".into())
    } else {
        Ok(trimmed)
    }
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Computes lowercase hex SHA-256 of `data` (FIPS 180-4, zero external dependencies).
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let next = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(next[i]);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf.into_inner()
    }

    struct FakeHttp {
        texts: Vec<(String, String)>,
        bytes: Vec<(String, Vec<u8>)>,
    }

    impl Http for FakeHttp {
        fn get_text(&self, url: &str) -> Result<String, String> {
            self.texts
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, t)| t.clone())
                .ok_or_else(|| format!("404 {url}"))
        }
        fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
            self.bytes
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| format!("404 {url}"))
        }
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_github_repo_and_release_addresses() {
        assert_eq!(
            parse_address("owner/my-plugin").unwrap(),
            Address::GitHubRepo {
                owner: "owner".into(),
                repo: "my-plugin".into(),
            }
        );
        assert_eq!(
            parse_address("https://github.com/owner/my-plugin/").unwrap(),
            Address::GitHubRepo {
                owner: "owner".into(),
                repo: "my-plugin".into(),
            }
        );
        assert!(matches!(
            parse_address(
                "https://github.com/owner/my-plugin/releases/download/v1.0.0/plug-macos-arm64.zip"
            )
            .unwrap(),
            Address::GitHubReleaseFile { .. }
        ));
        assert!(parse_address("https://example.com/a/b").is_err());
    }

    #[test]
    fn installs_from_zip_and_rejects_zip_slip_and_bad_api() {
        let dir = alpaca_scratch::folder("install-zip");
        let good = make_zip(&[
            (
                "myplug/source.txt",
                b"name\tMy Plugin\nkind\tplugin\napi\t1.2\nrun\tmyplug\n",
            ),
            ("myplug/myplug", b"#!/bin/sh\n"),
        ]);
        let installed = install_zip_bytes(&good, &dir, "fallback", None).unwrap();
        assert_eq!(installed.id, "myplug");
        assert_eq!(installed.name, "My Plugin");
        assert!(dir.join("myplug/source.txt").is_file());

        let slip = make_zip(&[
            ("../evil/source.txt", b"name\tEvil\nrun\tevil\n"),
            ("../evil/evil", b"x"),
        ]);
        assert!(install_zip_bytes(&slip, &dir, "evil", None).is_err());

        let bad_api = make_zip(&[(
            "source.txt",
            b"name\tFuture\nkind\tplugin\napi\t99.0\nrun\tfuture\n",
        )]);
        assert!(install_zip_bytes(&bad_api, &dir, "future", None).is_err());
    }

    #[test]
    fn installs_from_github_verifies_sha256_and_checks_updates() {
        let dir = alpaca_scratch::folder("install-gh");
        let archive = make_zip(&[
            (
                "demo/source.txt",
                b"name\tDemo Plugin\nkind\tplugin\napi\t1.2\nrun\tdemo\n",
            ),
            ("demo/demo", b"#!/bin/sh\n"),
        ]);
        let digest = sha256_hex(&archive);
        let release_v1 = format!(
            r#"{{
                "tag_name": "v1.0.0",
                "assets": [
                    {{
                        "name": "demo-linux-x86_64.zip",
                        "browser_download_url": "https://dl/linux.zip",
                        "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    }},
                    {{
                        "name": "demo-macos-arm64.zip",
                        "browser_download_url": "https://dl/macos.zip",
                        "digest": "sha256:{digest}"
                    }}
                ]
            }}"#
        );
        let http = FakeHttp {
            texts: vec![(
                "https://api.github.com/repos/alice/demo/releases/latest".into(),
                release_v1,
            )],
            bytes: vec![("https://dl/macos.zip".into(), archive.clone())],
        };
        let target = Target {
            os: "macos",
            arch: "aarch64",
        };
        let installed = install_github("alice/demo", &dir, target, &http).unwrap();
        assert_eq!(installed.id, "demo");
        assert_eq!(installed.tag.as_deref(), Some("v1.0.0"));
        assert_eq!(check_update(&dir.join("demo"), &http).unwrap(), None);

        // Newer tag is reported by check_update.
        let http_v2 = FakeHttp {
            texts: vec![(
                "https://api.github.com/repos/alice/demo/releases/latest".into(),
                r#"{"tag_name":"v1.1.0","assets":[]}"#.into(),
            )],
            bytes: vec![],
        };
        assert_eq!(
            check_update(&dir.join("demo"), &http_v2)
                .unwrap()
                .as_deref(),
            Some("v1.1.0")
        );

        // Tampered bytes fail SHA-256 verification.
        let bad_http = FakeHttp {
            texts: http.texts,
            bytes: vec![("https://dl/macos.zip".into(), b"tampered".to_vec())],
        };
        let err = install_github("alice/demo", &dir, target, &bad_http).unwrap_err();
        assert!(err.contains("SHA-256 mismatch"));
    }
}
