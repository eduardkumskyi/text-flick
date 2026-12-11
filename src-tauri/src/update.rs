//! "Check for Updates": asks GitHub for the latest release. Nothing is downloaded
//! or installed automatically; the user gets a link to the release page.

use serde::Serialize;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

pub const REPO: &str = "eduardkumskyi/text-flick";

#[derive(Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
}

/// Parse "v1.2.3" / "1.2.3" (pre-release suffixes ignored) into numbers.
fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((
        it.next()??,
        it.next().flatten().unwrap_or(0),
        it.next().flatten().unwrap_or(0),
    ))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(l), Some(c)) if l > c)
}

pub async fn check(current: &str) -> Result<UpdateInfo, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .https_only(true)
        .user_agent(concat!("TextFlick/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Can't reach GitHub. Check your internet connection.")?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Err("No releases have been published yet.".into()),
        403 | 429 => return Err("GitHub is rate-limiting requests. Try again later.".into()),
        s => return Err(format!("GitHub returned an error ({s}).")),
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let latest = v["tag_name"]
        .as_str()
        .ok_or("Unexpected reply from GitHub.")?;
    Ok(UpdateInfo {
        current: current.to_string(),
        latest: latest.trim_start_matches('v').to_string(),
        available: is_newer(latest, current),
    })
}

/// Open one of this project's GitHub pages in the browser. Only a fixed set of
/// pages is allowed, so the web UI can't make the app open arbitrary URLs.
pub fn open_page(app: &AppHandle, page: &str) -> Result<(), String> {
    let path = match page {
        "home" => "",
        "releases" => "/releases/latest",
        "issues" => "/issues",
        "privacy" => "/blob/main/PRIVACY.md",
        _ => return Err("Unknown page".into()),
    };
    app.opener()
        .open_url(format!("https://github.com/{REPO}{path}"), None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.3.0", "0.2.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("v0.3.0-beta.1", "0.3.0"));
        assert!(!is_newer("garbage", "0.2.0"));
    }
}
