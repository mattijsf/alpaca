// SPDX-License-Identifier: GPL-3.0-or-later

//! Checking whether a newer version of Alpaca exists from `https://alpaca.fm/update.json`.
//!
//! The file has two required JSON fields, matching the Android app's `SourceUpdates`:
//!
//! ```json
//! { "version": "0.5.0", "page": "https://alpaca.fm/download" }
//! ```
//!
//! The player only reports that a newer version exists and opens `page` in the listener's
//! browser when asked; it never downloads or installs an app update automatically.

use std::io::Read;
use std::time::Duration;

use serde_json::Value;

/// Where the latest desktop release metadata lives.
pub(crate) const UPDATE_URL: &str = "https://alpaca.fm/update.json";
/// Bound on the response size (the file is two short JSON fields).
const MAX_BYTES: u64 = 16 * 1024;

/// Parsed contents of `update.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Latest {
    /// Latest published version string, e.g. `"0.5.0"`.
    pub(crate) version: String,
    /// HTTPS download page opened in the browser.
    pub(crate) page: String,
}

/// Outcome of an app version check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Status {
    /// No check has been run yet in this session.
    #[default]
    Idle,
    /// Check is currently running on a background thread.
    Checking,
    /// Installed version is current.
    UpToDate,
    /// A newer version is available on `latest.page`.
    Available(Latest),
    /// Could not reach or parse `update.json`.
    Failed(String),
}

/// Parses `update.json` into [`Latest`]. Both `version` and an `https://` `page` with no
/// whitespace or control characters are required.
pub(crate) fn parse(json: &str) -> Option<Latest> {
    let root: Value = serde_json::from_str(json).ok()?;
    let version = root.get("version")?.as_str()?.trim();
    let page = root.get("page")?.as_str()?.trim();
    if version.is_empty()
        || !page.starts_with("https://")
        || page.len() <= "https://".len()
        || page.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(Latest {
        version: version.to_string(),
        page: page.to_string(),
    })
}

/// Whether `latest` comes after `installed`, comparing dot-separated numeric parts so
/// `0.10.0` is after `0.9.3`. A leading `v` and any `-...` suffix are ignored.
pub(crate) fn is_newer(latest: &str, installed: &str) -> bool {
    let a = numbers(latest);
    let b = numbers(installed);
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Decides the update [`Status`] from a parsed [`Latest`] and the installed version.
pub(crate) fn decide(latest: Option<Latest>, installed: &str) -> Status {
    match latest {
        None => Status::Failed("Could not read update information.".into()),
        Some(latest) if is_newer(&latest.version, installed) => Status::Available(latest),
        Some(_) => Status::UpToDate,
    }
}

/// Fetches `url` over HTTPS and compares its version with `installed`.
pub(crate) fn check(url: &str, installed: &str) -> Status {
    match fetch(url) {
        Ok(body) => decide(parse(&body), installed),
        Err(why) => Status::Failed(why),
    }
}

fn fetch(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();
    let response = agent
        .get(url)
        .header("User-Agent", "Alpaca")
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("Could not check for updates (HTTP {status})."));
    }
    let mut body = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_BYTES)
        .read_to_string(&mut body)
        .map_err(|e| format!("Could not read update information: {e}"))?;
    Ok(body)
}

fn numbers(version: &str) -> Vec<u32> {
    let core = version
        .trim()
        .split('-')
        .next()
        .unwrap_or("")
        .strip_prefix('v')
        .or_else(|| version.trim().split('-').next())
        .unwrap_or("");
    core.split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().unwrap_or(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(is_newer("v1.0.0", "0.99.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn parses_valid_update_json_and_rejects_non_https() {
        let valid = r#"{"version": "0.2.0", "page": "https://alpaca.fm/download"}"#;
        let parsed = parse(valid).unwrap();
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.page, "https://alpaca.fm/download");

        // Reject http://, missing fields, or whitespace in page URL.
        assert!(parse(r#"{"version": "0.2.0", "page": "http://alpaca.fm/"}"#).is_none());
        assert!(parse(r#"{"version": "", "page": "https://alpaca.fm/"}"#).is_none());
        assert!(parse(r#"{"version": "0.2.0", "page": "https://alpaca.fm/ a"}"#).is_none());
        assert!(parse("<html>not json</html>").is_none());
    }

    #[test]
    fn decides_available_up_to_date_and_failed() {
        let newer = parse(r#"{"version": "0.2.0", "page": "https://alpaca.fm/"}"#);
        assert!(matches!(decide(newer, "0.1.0"), Status::Available(_)));

        let same = parse(r#"{"version": "0.1.0", "page": "https://alpaca.fm/"}"#);
        assert_eq!(decide(same, "0.1.0"), Status::UpToDate);

        assert!(matches!(decide(None, "0.1.0"), Status::Failed(_)));
    }
}
