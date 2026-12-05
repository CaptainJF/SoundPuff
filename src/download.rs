//! Downloads with yt-dlp: the one on PATH, else a copy kept in the app's folder (fetched
//! from yt-dlp's GitHub releases the first time). Signed in, the account's token goes along
//! so Go+ songs come whole. With ffmpeg about, the title, artist and cover are written in.

use crate::i18n::tl;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn runs(p: &Path, arg: &str) -> bool {
    hidden(Command::new(p).arg(arg).stdout(Stdio::null()).stderr(Stdio::null())).status().is_ok_and(|s| s.success())
}

#[cfg(windows)]
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
#[cfg(target_os = "macos")]
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
#[cfg(not(any(windows, target_os = "macos")))]
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux";

/// yt-dlp: on PATH, else ours (downloaded if it isn't there yet).
fn ytdlp(http: &reqwest::blocking::Client) -> Result<PathBuf> {
    let plain = PathBuf::from("yt-dlp");
    if runs(&plain, "--version") {
        return Ok(plain);
    }
    let ours = crate::cache_root().join(format!("yt-dlp{}", std::env::consts::EXE_SUFFIX));
    if !ours.exists() {
        let bytes = http.get(YTDLP_URL).send()?.error_for_status()?.bytes()?;
        std::fs::create_dir_all(crate::cache_root())?;
        let tmp = ours.with_extension("part");
        std::fs::write(&tmp, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&tmp, &ours)?;
    }
    Ok(ours)
}

/// Where songs are saved: Music\soundcloud-rs (as ytm-rs keeps Music\ytm-rs), made if missing.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = home.join("Music").join("soundcloud-rs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Downloads one song's audio into `dir`; the file written.
pub fn track(http: &reqwest::blocking::Client, url: &str, token: Option<String>, dir: &Path) -> Result<PathBuf> {
    if url.is_empty() {
        bail!("{}", tl("曲のURLがありません").to_string());
    }
    let exe = ytdlp(http).context(tl("yt-dlp を用意できませんでした"))?;
    let mut cmd = Command::new(&exe);
    // Its output in UTF-8: in the console's code page a name with "§" or "η" came back
    // garbled, and the song never made the Downloads list.
    cmd.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    cmd.args(["--encoding", "utf-8", "--no-playlist", "--no-progress", "--no-simulate", "-f", "bestaudio/best", "--print", "after_move:filepath", "-P"]).arg(dir).args(["-o", "%(uploader)s - %(title)s.%(ext)s"]);
    if runs(Path::new("ffmpeg"), "-version") {
        cmd.args(["--embed-metadata", "--embed-thumbnail"]);
    }
    if let Some(t) = token {
        cmd.args(["--username", "oauth", "--password", &t]);
    }
    cmd.arg(url);
    let out = hidden(&mut cmd).stdin(Stdio::null()).output().context(tl("yt-dlp を起動できません"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match stdout.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
        Some(p) if out.status.success() => {
            let p = PathBuf::from(p);
            if p.exists() {
                return Ok(p);
            }
            // Its name didn't come through: the newest file in the folder is it.
            newest(dir).context(tl("保存したファイルが見つかりません"))
        }
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or(tl("失敗しました")).trim().to_string();
            bail!("{line}")
        }
    }
}

fn newest(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_file()).max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok()).map(|e| e.path())
}

fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["m4a", "mp3", "opus", "ogg", "wav", "flac", "aac", "webm"].contains(&e.to_ascii_lowercase().as_str()))
}

/// A song downloaded from here (kept in a list, for the library's Downloads tab).
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub artwork: Option<String>,
    pub path: PathBuf,
    /// Seconds since 1970, when it was downloaded.
    pub at: u64,
}

fn list_path() -> PathBuf {
    crate::cache_root().join("downloads.json")
}

/// The downloads, newest first; ones whose file is gone are left out.
pub fn list() -> Vec<Entry> {
    let Ok(s) = std::fs::read_to_string(list_path()) else { return vec![] };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return vec![] };
    v.as_array()
        .into_iter()
        .flatten()
        .map(|e| Entry {
            id: e["id"].as_u64().unwrap_or(0),
            title: e["title"].as_str().unwrap_or("").into(),
            artist: e["artist"].as_str().unwrap_or("").into(),
            artwork: e["artwork"].as_str().map(String::from),
            path: PathBuf::from(e["path"].as_str().unwrap_or("")),
            at: e["at"].as_u64().unwrap_or(0),
        })
        .filter(|e: &Entry| e.path.exists())
        .collect()
}

/// What the Downloads tab shows: the list, and any other song in [`folder`] (saved some
/// other way, or whose entry got lost), newest first.
pub fn all() -> Vec<Entry> {
    let mut v = list();
    if let Ok(rd) = std::fs::read_dir(folder()) {
        for f in rd.flatten() {
            let path = f.path();
            if !is_audio(&path) || v.iter().any(|e| e.path == path) {
                continue;
            }
            let stem = path.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
            let (artist, title) = stem.split_once(" - ").map_or((String::new(), stem.clone()), |(a, t)| (a.to_string(), t.to_string()));
            let at = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            v.push(Entry { id: 0, title, artist, artwork: None, path, at });
        }
    }
    v.sort_by(|a, b| b.at.cmp(&a.at));
    v
}

/// Songs downloaded before they went to [`folder`] are moved there (once, at start).
pub fn move_old() {
    let dir = folder();
    let mut all = list();
    let mut moved = false;
    for e in &mut all {
        if e.path.parent() == Some(dir.as_path()) {
            continue;
        }
        let Some(name) = e.path.file_name() else { continue };
        let to = dir.join(name);
        if to.exists() {
            continue;
        }
        // A rename where it can be; across drives, a copy then the old one removed.
        let ok = std::fs::rename(&e.path, &to).is_ok() || (std::fs::copy(&e.path, &to).is_ok() && std::fs::remove_file(&e.path).is_ok());
        if ok {
            e.path = to;
            moved = true;
        }
    }
    if moved {
        save(&all);
    }
}

fn save(all: &[Entry]) {
    let v: Vec<serde_json::Value> = all
        .iter()
        .map(|e| serde_json::json!({ "id": e.id, "title": e.title, "artist": e.artist, "artwork": e.artwork, "path": e.path.to_string_lossy(), "at": e.at }))
        .collect();
    let _ = std::fs::create_dir_all(crate::cache_root());
    let _ = std::fs::write(list_path(), serde_json::to_string(&v).unwrap_or_default());
}

/// Adds one to the front of the list (replacing an older download of the same song).
pub fn remember(e: Entry) {
    let mut all = list();
    all.retain(|x| x.id != e.id);
    all.insert(0, e);
    save(&all);
}
