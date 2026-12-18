//! "A new version is available": checks the GitHub releases of
//! AstroSoftwareMoon/AstroPilot, compares semantic versions and picks the
//! right download for this computer. Nothing is sent but a plain GET to
//! api.github.com; turn it off with `check_updates = false`.

use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const REPO: &str = "AstroSoftwareMoon/AstroPilot";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// How often the app looks, at most.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub url: String,
    pub notes: String,
    pub published_at: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// `v1.2.3` / `1.2.3-beta.1` → semver.
pub fn parse_version(tag: &str) -> Option<semver::Version> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    semver::Version::parse(t).ok()
}

/// Is `candidate` newer than `current`?
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn to_info(r: GhRelease) -> Option<ReleaseInfo> {
    let v = parse_version(&r.tag_name)?;
    Some(ReleaseInfo {
        version: v.to_string(),
        name: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("AstroPilot {}", r.tag_name)),
        tag: r.tag_name,
        url: r.html_url,
        notes: r.body.unwrap_or_default(),
        published_at: r.published_at.unwrap_or_default(),
        prerelease: r.prerelease,
        assets: r.assets.into_iter().map(|a| Asset { name: a.name, url: a.browser_download_url, size: a.size }).collect(),
    })
}

/// Pick the newest release from the API's list.
pub fn newest(json: &str, include_prereleases: bool) -> anyhow::Result<Option<ReleaseInfo>> {
    let list: Vec<GhRelease> = serde_json::from_str(json)?;
    let mut best: Option<(semver::Version, ReleaseInfo)> = None;
    for r in list {
        if r.draft || (r.prerelease && !include_prereleases) {
            continue;
        }
        if let Some(info) = to_info(r) {
            let v = parse_version(&info.version).unwrap();
            if best.as_ref().map(|(b, _)| v > *b).unwrap_or(true) {
                best = Some((v, info));
            }
        }
    }
    Ok(best.map(|(_, i)| i))
}

/// Ask GitHub for the newest release. `Ok(Some)` only when it is newer than `current`.
pub async fn check(client: &reqwest::Client, current: &str, include_prereleases: bool) -> anyhow::Result<Option<ReleaseInfo>> {
    // Testing hook: read the release list from a local JSON file instead of GitHub.
    if let Ok(feed) = std::env::var("ASTROPILOT_UPDATE_FEED") {
        let text = std::fs::read_to_string(feed)?;
        return Ok(newest(&text, include_prereleases)?.filter(|r| is_newer(&r.version, current)));
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=15");
    let mut req = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", concat!("AstroPilot-updater/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15));
    if let Ok(t) = std::env::var("GITHUB_TOKEN") {
        if !t.is_empty() {
            req = req.bearer_auth(t);
        }
    }
    let resp = req.send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None); // no releases yet
    }
    if !resp.status().is_success() {
        anyhow::bail!("GitHub answered {}", resp.status());
    }
    let text = resp.text().await?;
    Ok(newest(&text, include_prereleases)?.filter(|r| is_newer(&r.version, current)))
}

/// The best download for this OS and CPU, by file name.
pub fn pick_asset<'a>(release: &'a ReleaseInfo, os: &str, arch: &str) -> Option<&'a Asset> {
    let prefs: &[&str] = match os {
        "windows" => &["-setup.exe", ".msi", "windows"],
        "macos" => &[".dmg", "macos", "darwin"],
        _ => &[".appimage", ".deb", ".rpm", "linux"],
    };
    let arch_ok = |n: &str| match arch {
        "aarch64" => {
            n.contains("aarch64")
                || n.contains("arm64")
                || n.contains("universal")
                || !(n.contains("x86_64") || n.contains("x64") || n.contains("amd64"))
        }
        _ => !(n.contains("aarch64") || n.contains("arm64")),
    };
    for p in prefs {
        if let Some(a) = release.assets.iter().find(|a| {
            let n = a.name.to_lowercase();
            n.contains(p) && arch_ok(&n) && !n.ends_with(".sig") && !n.ends_with(".sha256")
        }) {
            return Some(a);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"tag_name":"v0.3.0-beta.1","name":"","html_url":"https://x/b","prerelease":true,"draft":false,"assets":[]},
      {"tag_name":"v0.2.0","name":"AstroPilot v0.2.0","html_url":"https://x/2","body":"Notes","published_at":"2026-12-20T10:00:00Z","prerelease":false,"draft":false,
       "assets":[{"name":"AstroPilot_0.2.0_x64-setup.exe","browser_download_url":"https://x/a.exe","size":10},
                 {"name":"AstroPilot_0.2.0_universal.dmg","browser_download_url":"https://x/a.dmg","size":11},
                 {"name":"AstroPilot_0.2.0_amd64.AppImage","browser_download_url":"https://x/a.AppImage","size":12},
                 {"name":"AstroPilot_0.2.0_amd64.AppImage.sig","browser_download_url":"https://x/s","size":1}]},
      {"tag_name":"v9.9.9","html_url":"https://x/d","draft":true,"prerelease":false,"assets":[]},
      {"tag_name":"nightly","html_url":"https://x/n","draft":false,"prerelease":false,"assets":[]}
    ]"#;

    #[test]
    fn versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta.1", "0.1.0"));
        assert!(is_newer("0.2.0-beta.1", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn picks_newest_stable_unless_asked() {
        let r = newest(SAMPLE, false).unwrap().unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.notes, "Notes");
        let r = newest(SAMPLE, true).unwrap().unwrap();
        assert_eq!(r.version, "0.3.0-beta.1");
        assert_eq!(r.name, "AstroPilot v0.3.0-beta.1");
    }

    #[test]
    fn assets() {
        let r = newest(SAMPLE, false).unwrap().unwrap();
        assert!(pick_asset(&r, "windows", "x86_64").unwrap().name.ends_with(".exe"));
        assert!(pick_asset(&r, "macos", "aarch64").unwrap().name.ends_with(".dmg"));
        assert!(pick_asset(&r, "linux", "x86_64").unwrap().name.ends_with(".AppImage"));
    }
}
