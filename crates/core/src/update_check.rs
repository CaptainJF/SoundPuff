//! Is there a newer SoundPuff on GitHub? (The phone app's check; the desktop has its own
//! updater in the app.)

use anyhow::Result;
use serde_json::Value;

const LATEST: &str = "https://api.github.com/repos/CaptainJF/SoundPuff/releases/latest";
/// The release file the phone app installs from.
pub const APK_NAME: &str = "soundpuff-android-arm64.apk";

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub apk_url: String,
}

/// The release's version and apk, if it has one.
pub fn pick_android(release: &Value) -> Option<Update> {
    let version = release["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let apk_url = release["assets"].as_array()?.iter().find(|a| a["name"] == APK_NAME)?["browser_download_url"].as_str()?.to_string();
    Some(Update { version, apk_url })
}

fn parts(v: &str) -> Option<Vec<u64>> {
    v.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

/// `a` is a later version than `b` (numbers compared part by part).
pub fn newer_than(a: &str, b: &str) -> bool {
    match (parts(a), parts(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The latest release's apk if it's newer than `current`.
pub fn latest_android(current: &str) -> Result<Option<Update>> {
    let http = reqwest::blocking::Client::builder().user_agent("SoundPuff").timeout(std::time::Duration::from_secs(20)).build()?;
    let j: Value = http.get(LATEST).send()?.error_for_status()?.json()?;
    Ok(pick_android(&j).filter(|u| newer_than(&u.version, current)))
}
