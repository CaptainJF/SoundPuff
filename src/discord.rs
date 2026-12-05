//! Discord Rich Presence: "Listening to SoundPuff", with the song, the artist, the cover and
//! a progress bar, through the Discord app on this computer (its local IPC). A thread of its
//! own does the talking, so a missing or slow Discord never holds up the window; it tries
//! again every 15 s until Discord is there.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

/// SoundPuff's application on Discord's developer portal.
const APP_ID: &str = "1578786823038173309";
const LOGO: &str = "https://raw.githubusercontent.com/CaptainJF/SoundPuff/main/docs/discord/logo.png";
const PAUSED: &str = "https://raw.githubusercontent.com/CaptainJF/SoundPuff/main/docs/discord/paused.png";
const GET_APP: &str = "https://github.com/CaptainJF/SoundPuff";

/// What Discord should show.
#[derive(Clone, PartialEq, Debug)]
pub struct Now {
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    pub link: String,
    /// The artist's page.
    pub artist_link: String,
    pub paused: bool,
    /// Where the song is and how long it is, in seconds.
    pub position: f64,
    pub duration: f64,
    /// Not a song but a profile being looked at: `title` is the name, `link` the page,
    /// `cover` the avatar.
    pub profile: bool,
    /// The third line: the song's likes and plays, or the profile's followers and tracks.
    pub likes: u64,
    pub plays: u64,
}

pub struct Presence {
    tx: Sender<Option<Now>>,
    /// What was last sent, and when the song's start was then (to see a seek).
    sent: Option<(Now, f64)>,
}

impl Presence {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || run(rx));
        Self { tx, sent: None }
    }

    /// Shows `now` (None: nothing). Sent when it changes, or when the song jumped (a seek)
    /// so the bar on Discord no longer matches.
    pub fn show(&mut self, now: Option<Now>) {
        let wall = unix_now();
        let changed = match (&self.sent, &now) {
            (None, None) => false,
            (Some((old, start)), Some(n)) => {
                let same = old.title == n.title && old.artist == n.artist && old.link == n.link && old.artist_link == n.artist_link && old.paused == n.paused && old.cover == n.cover && old.profile == n.profile;
                !same || (!n.paused && (wall - n.position - start).abs() > 2.0)
            }
            _ => true,
        };
        if changed {
            self.sent = now.clone().map(|n| {
                let start = wall - n.position;
                (n, start)
            });
            let _ = self.tx.send(now);
        }
    }
}

fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// 1234 → "1.2K", 3400000 → "3.4M".
fn short(n: u64) -> String {
    let f = |v: f64, s: &str| {
        let t = format!("{v:.1}");
        format!("{}{s}", t.strip_suffix(".0").unwrap_or(&t))
    };
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => f(n as f64 / 1e3, "K"),
        _ => f(n as f64 / 1e6, "M"),
    }
}

/// Discord limits each text to 128 characters (and at least 2).
fn fit(s: &str) -> String {
    let mut t: String = s.chars().take(128).collect();
    while t.chars().count() < 2 {
        t.push(' ');
    }
    t
}

fn activity(n: &Now) -> Activity<'_> {
    if n.profile {
        // Watching shows two lines and no third: the name, then the counts.
        let assets = Assets::new().large_image(n.cover.as_deref().unwrap_or(LOGO)).large_text(fit(&n.title)).small_image(LOGO).small_text("SoundPuff");
        let mut a = Activity::new()
            .activity_type(ActivityType::Watching)
            .status_display_type(StatusDisplayType::Name)
            .details(fit(&n.title))
            .state(fit(&format!("{} followers  ·  {} tracks", short(n.likes), short(n.plays))))
            .assets(assets);
        if n.link.starts_with("https://") {
            a = a.details_url(n.link.as_str()).buttons(vec![Button::new("Open profile", n.link.as_str()), Button::new("Get SoundPuff", GET_APP)]);
        } else {
            a = a.buttons(vec![Button::new("Get SoundPuff", GET_APP)]);
        }
        return a;
    }
    let assets = Assets::new()
        .large_image(n.cover.as_deref().unwrap_or(LOGO))
        .large_text(fit(&format!("♥ {}  ·  ▶ {}", short(n.likes), short(n.plays))))
        .small_image(if n.paused { PAUSED } else { LOGO })
        .small_text(if n.paused { "Paused" } else { "SoundPuff" });
    let mut a = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::Details)
        .details(fit(&n.title))
        .details_url(n.link.as_str())
        .state(fit(&n.artist))
        .assets(assets);
    if n.artist_link.starts_with("https://") {
        a = a.state_url(n.artist_link.as_str());
    }
    if !n.link.is_empty() {
        a = a.buttons(vec![Button::new("Listen on SoundCloud", n.link.as_str()), Button::new("Get SoundPuff", GET_APP)]);
    } else {
        a = a.buttons(vec![Button::new("Get SoundPuff", GET_APP)]);
    }
    if !n.paused && n.duration > 0.0 {
        let now = unix_now();
        let start = (now - n.position) as i64;
        a = a.timestamps(Timestamps::new().start(start).end(start + n.duration as i64));
    }
    a
}

fn run(rx: Receiver<Option<Now>>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut want: Option<Now> = None;
    let mut dirty = false;
    let mut last_try: Option<Instant> = None;
    let mut last_sent = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(n) => {
                want = n;
                dirty = true;
            }
            // Now and then again, so a Discord started (or restarted) later gets it too.
            Err(RecvTimeoutError::Timeout) => dirty |= want.is_some() && last_sent.elapsed() > Duration::from_secs(60),
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(c) = client.as_mut() {
                    let _ = c.clear_activity();
                    let _ = c.close();
                }
                return;
            }
        }
        if !dirty {
            continue;
        }
        if client.is_none() {
            if last_try.is_some_and(|t| t.elapsed() < Duration::from_secs(15)) {
                continue;
            }
            last_try = Some(Instant::now());
            let mut c = DiscordIpcClient::new(APP_ID);
            if c.connect().is_err() {
                continue;
            }
            client = Some(c);
        }
        let c = client.as_mut().expect("connected");
        let ok = match &want {
            Some(n) => c.set_activity(activity(n)).is_ok(),
            None => c.clear_activity().is_ok(),
        };
        if ok {
            dirty = false;
            last_sent = Instant::now();
        } else {
            // Discord closed: connect again next time.
            client = None;
            last_try = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_fit_discord() {
        assert_eq!(fit("a").chars().count(), 2);
        assert_eq!(fit(&"あ".repeat(200)).chars().count(), 128);
        assert_eq!(fit("Don't lie"), "Don't lie");
        assert_eq!(short(999), "999");
        assert_eq!(short(1234), "1.2K");
        assert_eq!(short(2000), "2K");
        assert_eq!(short(3_400_000), "3.4M");
    }
}
