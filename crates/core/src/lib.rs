//! SoundPuff's shared core: everything the desktop and phone apps both use.

pub mod align;
pub mod api;
pub mod backdrop;
pub mod emoji;
pub mod i18n;
pub mod icons;
pub mod lyrics;
pub mod player;
pub mod queue;
pub mod spatial;
pub mod themes;
pub mod update_check;

use std::path::PathBuf;
use std::sync::OnceLock;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static REFRESH: OnceLock<fn(&str) -> Option<String>> = OnceLock::new();

/// Where things are kept between runs. The phone app sets its own folder once at start
/// (`set_cache_root`); the desktop app uses the per-user data folder.
pub fn cache_root() -> PathBuf {
    ROOT.get_or_init(|| data_base().join("soundcloud-rs")).clone()
}

/// Sets where things are kept; only the first call counts. Call before anything reads it.
pub fn set_cache_root(dir: PathBuf) {
    let _ = ROOT.set(dir);
}

/// Where the signed-in token is kept between runs.
pub fn token_path() -> PathBuf {
    cache_root().join("token.txt")
}

/// How a refused token is renewed, which depends on the app (desktop: its sign-in window's profile).
pub fn set_token_refresher(f: fn(&str) -> Option<String>) {
    let _ = REFRESH.set(f);
}

/// A fresh token in place of `old`, if the app knows how to get one.
pub fn refresh_token(old: &str) -> Option<String> {
    REFRESH.get().and_then(|f| f(old))
}

/// The per-user data folder of the system.
pub fn data_base() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    base.unwrap_or_else(std::env::temp_dir)
}

/// 999, 1.2K, 3.4M.
pub fn fmt_count(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// "3日前" from an API time like "2026-11-28T05:36:15Z".
pub fn ago(iso: &str) -> String {
    let parse = || -> Option<i64> {
        let (d, t) = iso.split_once('T')?;
        let mut d = d.split('-').map(|x| x.parse::<i64>().ok());
        let (y, m, dd) = (d.next()??, d.next()??, d.next()??);
        let mut t = t.trim_end_matches('Z').split(':').map(|x| x.parse::<f64>().ok());
        let (h, mi, s) = (t.next()??, t.next()??, t.next()?.unwrap_or(0.0));
        // Days from the civil date (Howard Hinnant's algorithm).
        let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
        let era = yy.div_euclid(400);
        let yoe = yy - era * 400;
        let doy = (153 * mm + 2) / 5 + dd - 1;
        let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
        Some(days * 86400 + (h * 3600.0 + mi * 60.0 + s) as i64)
    };
    let Some(then) = parse() else { return String::new() };
    ago_secs(then)
}

/// "3日前" from a Unix time in seconds.
pub fn ago_secs(then: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let s = (now - then).max(0);
    match s {
        0..60 => crate::i18n::tl("たった今").into(),
        60..3600 => crate::i18n::tlf(crate::i18n::tl("{}分前"), &[&(s / 60)]),
        3600..86400 => crate::i18n::tlf(crate::i18n::tl("{}時間前"), &[&(s / 3600)]),
        86400..2_592_000 => crate::i18n::tlf(crate::i18n::tl("{}日前"), &[&(s / 86400)]),
        2_592_000..31_536_000 => crate::i18n::tlf(crate::i18n::tl("{}か月前"), &[&(s / 2_592_000)]),
        _ => crate::i18n::tlf(crate::i18n::tl("{}年前"), &[&(s / 31_536_000)]),
    }
}

