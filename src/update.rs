//! Updates from GitHub Releases (CaptainJF/SoundPuff). A release carries the installer
//! (`SoundPuff-setup-<v>.exe`), the portable zip (`SoundPuff.zip`) and `SHA256SUMS.txt`;
//! a download is used only if its SHA-256 matches. An installed copy runs the new
//! installer silently (which closes this one and starts the new one); a portable copy
//! swaps its own exe: the running one is renamed aside, the new one put in its place.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

const LIST: &str = "https://api.github.com/repos/CaptainJF/SoundPuff/releases?per_page=30";
pub const RELEASES: &str = "https://github.com/CaptainJF/SoundPuff/releases";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// Each newer version's release notes, newest first: (version, text).
    pub notes: Vec<(String, String)>,
    setup: Option<String>,
    zip: Option<String>,
    mac: Option<String>,
    sums: Option<String>,
}

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Whether `a` is a later version than `b` (dotted numbers).
pub fn newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches('v').split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a) > parse(b)
}

/// The latest release, if it's newer than this build, with the notes of every version
/// between (drafts and pre-releases left out).
pub fn check(http: &reqwest::blocking::Client) -> Result<Option<Release>> {
    let list: serde_json::Value = http.get(LIST).header("User-Agent", "SoundPuff-updater").header("Accept", "application/vnd.github+json").send()?.error_for_status()?.json()?;
    let tag = |j: &serde_json::Value| j["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    let mut newer_ones: Vec<&serde_json::Value> = list.as_array().context("no releases")?.iter().filter(|j| !j["draft"].as_bool().unwrap_or(false) && !j["prerelease"].as_bool().unwrap_or(false) && newer(&tag(j), current())).collect();
    newer_ones.sort_by(|a, b| if newer(&tag(a), &tag(b)) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
    let Some(&j) = newer_ones.first() else { return Ok(None) };
    let version = tag(j);
    let notes = newer_ones.iter().map(|j| (tag(j), j["body"].as_str().unwrap_or("").to_string())).collect();
    let asset = |pred: &dyn Fn(&str) -> bool| {
        j["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(|n| pred(n)))).and_then(|x| x["browser_download_url"].as_str()).map(String::from)
    };
    Ok(Some(Release {
        version,
        notes,
        setup: asset(&|n| n.starts_with("SoundPuff-setup-") && n.ends_with(".exe")),
        zip: asset(&|n| n == "SoundPuff.zip"),
        mac: asset(&|n| n == "SoundPuff-macos.zip"),
        sums: asset(&|n| n == "SHA256SUMS.txt"),
    }))
}

/// Whether this copy was put in place by the installer (it has an uninstaller beside it).
pub fn installed() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("unins000.exe").exists())).unwrap_or(false)
}

fn download(http: &reqwest::blocking::Client, url: &str, to: &Path) -> Result<()> {
    let bytes = http.get(url).header("User-Agent", "SoundPuff-updater").send()?.error_for_status()?.bytes()?;
    std::fs::write(to, &bytes)?;
    Ok(())
}

fn verify(http: &reqwest::blocking::Client, r: &Release, file: &Path) -> Result<()> {
    let sums_url = r.sums.as_deref().context("SHA256SUMS.txt がありません")?;
    let sums = http.get(sums_url).header("User-Agent", "SoundPuff-updater").send()?.error_for_status()?.text()?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let want = sums.lines().find_map(|l| {
        let (h, n) = l.split_once(char::is_whitespace)?;
        (n.trim().trim_start_matches('*') == name).then(|| h.trim().to_ascii_lowercase())
    });
    let want = want.context("チェックサムが見つかりません")?;
    let got = format!("{:x}", Sha256::digest(std::fs::read(file)?));
    if got != want {
        let _ = std::fs::remove_file(file);
        bail!("ダウンロードしたファイルが壊れています");
    }
    Ok(())
}

fn dir() -> PathBuf {
    let d = crate::cache_root().join("updates");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The .app this runs from (…/SoundPuff.app/Contents/MacOS/soundpuff).
#[cfg(target_os = "macos")]
fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?.to_path_buf();
    (app.extension().is_some_and(|e| e == "app")).then_some(app)
}

/// On a Mac: the new .app unpacked beside this one, this one moved aside, the new one opened.
#[cfg(target_os = "macos")]
pub fn install(http: &reqwest::blocking::Client, r: &Release) -> Result<()> {
    let app = bundle().context("SoundPuff.app の中から起動していません")?;
    let url = r.mac.as_deref().context("Mac 版がありません")?;
    let file = dir().join("SoundPuff-macos.zip");
    download(http, url, &file)?;
    verify(http, r, &file)?;
    let parent = app.parent().context("no folder")?;
    let staging = parent.join(".SoundPuff-update");
    let _ = std::fs::remove_dir_all(&staging);
    if !std::process::Command::new("ditto").args(["-x", "-k"]).arg(&file).arg(&staging).status()?.success() {
        bail!("zip を展開できませんでした");
    }
    let new = staging.join("SoundPuff.app");
    let old = parent.join("SoundPuff.old.app");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&app, &old)?;
    if let Err(e) = std::fs::rename(&new, &app) {
        let _ = std::fs::rename(&old, &app);
        return Err(e.into());
    }
    let _ = std::fs::remove_dir_all(&staging);
    std::process::Command::new("open").arg("-n").arg(&app).spawn()?;
    Ok(())
}

/// Downloads, checks and starts the update. On Ok the app should quit right away.
#[cfg(not(target_os = "macos"))]
pub fn install(http: &reqwest::blocking::Client, r: &Release) -> Result<()> {
    if installed() {
        let url = r.setup.as_deref().context("インストーラーがありません")?;
        let file = dir().join(url.rsplit('/').next().unwrap_or("SoundPuff-setup.exe"));
        download(http, url, &file)?;
        verify(http, r, &file)?;
        std::process::Command::new(&file).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn()?;
        return Ok(());
    }
    let url = r.zip.as_deref().context("zip がありません")?;
    let file = dir().join("SoundPuff.zip");
    download(http, url, &file)?;
    verify(http, r, &file)?;
    let out = dir().join("unpacked");
    let _ = std::fs::remove_dir_all(&out);
    let ok = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", "Expand-Archive", "-Force", "-LiteralPath"])
        .arg(&file)
        .arg("-DestinationPath")
        .arg(&out)
        .status()?
        .success();
    if !ok {
        bail!("zip を展開できませんでした");
    }
    let new = out.join("SoundPuff").join("SoundPuff.exe");
    let new = if new.exists() { new } else { out.join("SoundPuff.exe") };
    let exe = std::env::current_exe()?;
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old)?;
    // Bytes, not fs::copy: CopyFileEx can fail here with "couldn't encrypt" (os error 6000).
    if let Err(e) = std::fs::read(&new).and_then(|b| std::fs::write(&exe, b)) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.into());
    }
    std::process::Command::new(&exe).spawn()?;
    Ok(())
}

/// What an earlier update left behind (the old exe, downloads).
pub fn clean_up() {
    #[cfg(target_os = "macos")]
    if let Some(old) = bundle().and_then(|a| a.parent().map(|p| p.join("SoundPuff.old.app"))) {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let _ = std::fs::remove_dir_all(old);
        });
    }
    // The old exe is still held for a moment by the copy that's quitting: retry a while.
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old.exe");
        if old.exists() {
            std::thread::spawn(move || {
                for _ in 0..30 {
                    if std::fs::remove_file(&old).is_ok() || !old.exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            });
        }
    }
    let _ = std::fs::remove_dir_all(crate::cache_root().join("updates"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_versions() {
        assert!(newer("0.1.1", "0.1.0"));
        assert!(newer("v0.10.0", "0.9.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
    }
}

/// The points of one release's notes in language `lang` ("ja", "en", "ko"): the `- `
/// lines under the line `日本語`, `English` or `한국어` (or `<!-- ja -->` and so on, as
/// v0.1.6 had); English if there's no section in that language, and all of them if the
/// notes aren't split by language.
pub fn points(notes: &str, lang: &str) -> Vec<String> {
    let section = |t: &str| match t {
        "日本語" | "<!-- ja -->" => Some("ja"),
        "English" | "<!-- en -->" => Some("en"),
        "한국어" | "<!-- ko -->" => Some("ko"),
        _ => None,
    };
    let has = |code: &str| notes.lines().any(|l| section(l.trim()) == Some(code));
    let split = notes.lines().any(|l| section(l.trim()).is_some());
    let want = if has(lang) { lang } else { "en" };
    let mut on = !split;
    let mut out = Vec::new();
    for l in notes.lines() {
        let t = l.trim();
        if let Some(code) = section(t) {
            on = code == want;
        } else if on && let Some(p) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            out.push(p.trim().to_string());
        }
    }
    out
}

#[cfg(test)]
mod notes_tests {
    use super::*;

    #[test]
    fn points_by_language() {
        let n = "<!-- ja -->\n- 日本語の点\n- 二つ目\n\n<!-- en -->\n- An English point\n\n**Full Changelog**: https://x";
        assert_eq!(points(n, "ja"), vec!["日本語の点", "二つ目"]);
        assert_eq!(points(n, "en"), vec!["An English point"]);
        // No Korean section: English.
        assert_eq!(points(n, "ko"), vec!["An English point"]);
        let k = format!("{n}\n<!-- ko -->\n- 한국어");
        assert_eq!(points(&k, "ko"), vec!["한국어"]);
        let plain = "日本語
- 点

English
- Point

한국어
- 점";
        assert_eq!(points(plain, "ja"), vec!["点"]);
        assert_eq!(points(plain, "en"), vec!["Point"]);
        assert_eq!(points(plain, "ko"), vec!["점"]);
    }

    #[test]
    fn points_unsplit_and_empty() {
        assert_eq!(points("- one\n* two\ntext", "ja"), vec!["one", "two"]);
        assert!(points("**Full Changelog**: https://x", "en").is_empty());
    }
}
