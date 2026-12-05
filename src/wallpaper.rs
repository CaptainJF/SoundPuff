//! Wallpaper Engine (Steam) import, ported from Tapehouse: finds the library (Workshop items
//! and local projects), lists the video and web wallpapers, and copies a chosen one into the
//! app's data folder so it keeps working if the Workshop item is unsubscribed. Scene
//! wallpapers need Wallpaper Engine's own renderer, so they are only counted. Web wallpapers
//! need a browser this app doesn't have: their preview (often an animated GIF) stands in.

use crate::i18n::{tl, tlf};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone)]
pub struct WeItem {
    pub folder: PathBuf,
    pub name: String,
    /// "video" | "web"
    pub kind: String,
    pub preview: Option<PathBuf>,
}

pub struct WeList {
    pub found: bool,
    pub items: Vec<WeItem>,
    pub scenes: usize,
}

fn steam_root() -> PathBuf {
    let mut root = PathBuf::from(r"C:\Program Files (x86)\Steam");
    let mut cmd = Command::new("reg");
    cmd.args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Ok(out) = cmd.output() {
        let s = String::from_utf8_lossy(&out.stdout);
        if let Some(v) = s.lines().find(|l| l.contains("SteamPath")).and_then(|l| l.split("REG_SZ").nth(1)) {
            root = PathBuf::from(v.trim().replace('/', "\\"));
        }
    }
    root
}

/// Every Steam library folder (the main one plus those in libraryfolders.vdf).
fn steam_libraries() -> Vec<PathBuf> {
    let root = steam_root();
    let mut libs = vec![root.clone()];
    if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for line in vdf.lines() {
            if let Some(rest) = line.trim().strip_prefix("\"path\"") {
                let p = rest.trim().trim_matches('"').replace("\\\\", "\\");
                if !p.is_empty() {
                    libs.push(PathBuf::from(p));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    libs.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
    libs
}

fn read_project(folder: &Path) -> Option<serde_json::Value> {
    let s = std::fs::read_to_string(folder.join("project.json")).ok()?;
    serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()
}

pub fn scan() -> WeList {
    let mut items = vec![];
    let mut scenes = 0;
    let mut found = false;
    let mut seen = std::collections::HashSet::new();
    for lib in steam_libraries() {
        let we = lib.join("steamapps").join("common").join("wallpaper_engine").join("projects");
        for base in [lib.join("steamapps").join("workshop").join("content").join("431960"), we.join("myprojects"), we.join("defaultprojects")] {
            let Ok(rd) = std::fs::read_dir(&base) else { continue };
            found = true;
            for e in rd.flatten() {
                let folder = e.path();
                if !folder.is_dir() || !seen.insert(folder.clone()) {
                    continue;
                }
                let Some(p) = read_project(&folder) else { continue };
                let kind = p["type"].as_str().unwrap_or("").to_lowercase();
                if kind != "video" && kind != "web" {
                    if kind == "scene" {
                        scenes += 1;
                    }
                    continue;
                }
                let Some(file) = p["file"].as_str() else { continue };
                if !folder.join(file).exists() {
                    continue;
                }
                let preview = p["preview"].as_str().map(|f| folder.join(f)).filter(|f| f.exists());
                let name: String = p["title"].as_str().unwrap_or(&e.file_name().to_string_lossy()).trim().chars().take(80).collect();
                items.push(WeItem { folder, name, kind, preview });
            }
        }
    }
    items.sort_by_key(|i| i.name.to_lowercase());
    WeList { found, items, scenes }
}

fn slug(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let s: String = s.trim_matches('-').chars().take(40).collect();
    if s.is_empty() { "wallpaper".into() } else { s }
}

/// Copies a wallpaper into `root` (its own folder); the background item for it.
pub fn import(root: &Path, it: &WeItem) -> Result<crate::background::Item, String> {
    let p = read_project(&it.folder).ok_or("project.json を読めません")?;
    let id = format!("we-{:x}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) & 0xffffff, slug(&it.name));
    let dest = root.join(&id);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let name: String = it.name.chars().take(60).collect();
    let (src, video, gif) = if it.kind == "video" {
        let file = p["file"].as_str().ok_or(tl("壁紙のファイルが指定されていません"))?;
        (it.folder.join(file), true, false)
    } else {
        // A web wallpaper: its preview is what can be shown here.
        let pv = it.preview.clone().ok_or(tl("この Web 壁紙にはプレビューがないため使えません"))?;
        let gif = pv.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        (pv, false, gif)
    };
    let fname = src.file_name().ok_or(tl("ファイル名が不正です"))?.to_string_lossy().into_owned();
    if let Err(e) = std::fs::copy(&src, dest.join(&fname)) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(tlf(tl("コピーできません: {}"), &[&e]));
    }
    Ok(crate::background::Item { id: id.clone(), name, file: format!("{id}/{fname}"), gif, video, we: true })
}
