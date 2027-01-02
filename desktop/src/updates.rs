//! Checks GitHub Releases for a newer version, at most once a day unless asked.

use serde::Deserialize;
use std::io::ErrorKind;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const CHECK_INTERVAL: u64 = 24 * 60 * 60;
const RELEASES_API: &str = "https://api.github.com/repos/TinyWorkshopDesign/calamo-note/releases/latest";
const RELEASES_PREFIX: &str = "https://github.com/TinyWorkshopDesign/calamo-note/releases/";
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    pub version: String,
    pub url: String,
}

pub struct Outcome {
    pub manual: bool,
    pub checked_at: u64,
    pub result: Result<Option<Release>, String>,
}

#[derive(Default)]
pub struct State {
    pub available: Option<Release>,
    pub checking: bool,
    pub error: Option<String>,
}

impl State {
    /// Shown in the library until dismissed for this version.
    pub fn banner(&self, dismissed: &str) -> Option<&Release> {
        self.available.as_ref().filter(|r| r.tag != dismissed)
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn is_due(automatic: bool, last_checked: u64, now: u64) -> bool {
    automatic && (last_checked == 0 || now.saturating_sub(last_checked) >= CHECK_INTERVAL)
}

/// Runs the release check off the UI thread and wakes the window when done.
pub fn spawn_check(manual: bool, tell: Sender<Outcome>, wake: Arc<dyn Fn() + Send + Sync>) {
    std::thread::spawn(move || {
        let result = fetch_latest(CURRENT);
        let _ = tell.send(Outcome { manual, checked_at: now_unix(), result });
        wake();
    });
}

fn fetch_latest(current: &str) -> Result<Option<Release>, String> {
    let body = fetch_body(current)?;
    parse_release(&body, current)
}

fn fetch_body(current: &str) -> Result<String, String> {
    let ua = format!("User-Agent: CalamoNote/{current}");
    let curl = Command::new("curl")
        .args(["-fsSL", "--max-time", "10", "--max-filesize", "262144", "--proto", "=https", "-H", "Accept: application/vnd.github+json", "-H", &ua, RELEASES_API])
        .stdin(Stdio::null())
        .output();
    let out = match curl {
        Ok(o) => o,
        Err(e) if e.kind() == ErrorKind::NotFound => Command::new("wget")
            .args(["-qO-", "--timeout=10", "--https-only", "--header=Accept: application/vnd.github+json", &format!("--header={ua}"), RELEASES_API])
            .stdin(Stdio::null())
            .output()
            .map_err(|err| err.to_string())?,
        Err(e) => return Err(e.to_string()),
    };
    if !out.status.success() || out.stdout.len() > MAX_RESPONSE_BYTES {
        return Err("request failed".into());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Payload {
    tag_name: String,
    html_url: Option<String>,
    draft: Option<bool>,
    prerelease: Option<bool>,
}

/// Parses a GitHub release JSON response; returns `Ok(None)` when up to date or not stable.
pub fn parse_release(body: &str, current: &str) -> Result<Option<Release>, String> {
    let payload: Payload = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if payload.draft == Some(true) || payload.prerelease == Some(true) {
        return Ok(None);
    }
    let Some((version, candidate)) = parse_tag(&payload.tag_name) else {
        return Ok(None);
    };
    if !is_newer(candidate, parse_version(current)) {
        return Ok(None);
    }
    let url = validated_url(payload.html_url.as_deref(), &payload.tag_name);
    Ok(Some(Release { tag: payload.tag_name, version, url }))
}

/// Accepts tags of the form `v1.2` or `v1.2.3`, each part up to 6 ASCII digits.
pub fn parse_tag(tag: &str) -> Option<(String, [u32; 3])> {
    let version = tag.strip_prefix('v')?;
    let parts: Vec<&str> = version.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut nums = [0u32; 3];
    for (i, part) in parts.iter().enumerate() {
        if !(1..=6).contains(&part.len()) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        nums[i] = part.parse().ok()?;
    }
    Some((version.to_owned(), nums))
}

pub fn parse_version(version: &str) -> [u32; 3] {
    let stripped = version.strip_prefix('v').unwrap_or(version);
    let mut nums = [0u32; 3];
    for (i, part) in stripped.split('.').take(3).enumerate() {
        nums[i] = part.parse().unwrap_or(0);
    }
    nums
}

pub fn is_newer(a: [u32; 3], b: [u32; 3]) -> bool {
    a > b
}

pub fn validated_url(raw: Option<&str>, tag: &str) -> String {
    if let Some(url) = raw.filter(|u| u.starts_with(RELEASES_PREFIX)) {
        return url.to_owned();
    }
    format!("{RELEASES_PREFIX}tag/{tag}")
}

/// Opens a validated GitHub release page in the system browser.
pub fn open_release(url: &str) {
    if !url.starts_with(RELEASES_PREFIX) {
        return;
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = Command::new(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer(parse_version("1.10.0"), parse_version("1.9.0")));
        assert!(is_newer(parse_version("1.1.4"), parse_version("1.1.3")));
        assert!(!is_newer(parse_version("1.1.0"), parse_version("1.1")));
        assert!(!is_newer(parse_version("1.1.3"), parse_version("1.1.3")));
        assert!(!is_newer(parse_version("1.1.2"), parse_version("1.1.3")));
    }

    #[test]
    fn validates_release_tags() {
        assert_eq!(parse_tag("v1.2"), Some(("1.2".into(), [1, 2, 0])));
        assert_eq!(parse_tag("v1.1.4"), Some(("1.1.4".into(), [1, 1, 4])));
        assert_eq!(parse_tag("1.1.4"), None);
        assert_eq!(parse_tag("v1"), None);
        assert_eq!(parse_tag("v1.2.3.4"), None);
        assert_eq!(parse_tag("v1.2.3-beta"), None);
        assert_eq!(parse_tag("v1234567.0.0"), None);
    }

    #[test]
    fn parses_valid_and_rejects_draft_or_foreign_url() {
        let newer = r#"{"tag_name":"v1.2.0","html_url":"https://github.com/TinyWorkshopDesign/calamo-note/releases/tag/v1.2.0","draft":false,"prerelease":false}"#;
        let rel = parse_release(newer, "1.1.3").unwrap().unwrap();
        assert_eq!(rel.version, "1.2.0");
        assert_eq!(rel.url, "https://github.com/TinyWorkshopDesign/calamo-note/releases/tag/v1.2.0");

        let foreign = r#"{"tag_name":"v1.2.0","html_url":"https://evil.example/payload","draft":false,"prerelease":false}"#;
        let rel = parse_release(foreign, "1.1.3").unwrap().unwrap();
        assert_eq!(rel.url, "https://github.com/TinyWorkshopDesign/calamo-note/releases/tag/v1.2.0");

        let same = r#"{"tag_name":"v1.1.3","draft":false,"prerelease":false}"#;
        assert_eq!(parse_release(same, "1.1.3").unwrap(), None);

        let draft = r#"{"tag_name":"v2.0.0","draft":true,"prerelease":false}"#;
        assert_eq!(parse_release(draft, "1.1.3").unwrap(), None);

        let pre = r#"{"tag_name":"v2.0.0","draft":false,"prerelease":true}"#;
        assert_eq!(parse_release(pre, "1.1.3").unwrap(), None);
    }

    #[test]
    fn checks_interval_respects_toggle_and_day_cadence() {
        assert!(!is_due(false, 0, 100_000));
        assert!(is_due(true, 0, 100_000));
        assert!(!is_due(true, 100_000, 100_000 + CHECK_INTERVAL - 1));
        assert!(is_due(true, 100_000, 100_000 + CHECK_INTERVAL));
        assert!(!is_due(true, 200_000, 100_000));
    }
}
