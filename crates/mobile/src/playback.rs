//! Playing: the queue, the song now, and moving on when it ends. It runs on a thread of its
//! own, because with the screen off or the app in the background nothing is drawn (and the
//! screens' code doesn't run), but the music has to go on and the notification's buttons
//! have to work.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use soundpuff_core::api::{Api, Track};
use soundpuff_core::i18n::tl;
use soundpuff_core::player::{self, Player, Song};
use soundpuff_core::queue::Queue;

use crate::platform::{self, MediaAction};

pub struct Playback {
    api: Arc<Api>,
    player: Option<Player>,
    me: Weak<Mutex<Playback>>,
    pub queue: Queue<Track>,
    pub song: Option<Arc<Song>>,
    /// The track being fetched to play, and since when.
    pub loading: Option<(u64, Instant)>,
    pub paused: bool,
    /// Paused because another app took the sound (a call); it comes back when that ends.
    paused_by_focus: bool,
    /// The signed-in account (plays are recorded to its history).
    pub user: Option<u64>,
    /// Something to tell the person (shown by the screens when they're up).
    pub notice: Option<String>,
    /// Songs that failed in a row (to stop skipping through a queue with no connection).
    failures: u32,
    repaint: Option<egui::Context>,
    /// Where to start the restored song (the last one, as left), until it's played.
    resume: Option<(u64, f64)>,
    /// Since when it's been paused (a long pause outlives the song's stream addresses).
    paused_at: Option<Instant>,
    /// The position last seen moving, and when (to notice playback that has stalled).
    moved: (f64, Instant),
    /// Seconds the next song fades in over the end of this one (0: off).
    pub xfade: f64,
    /// The next song, read ahead for the crossfade (its id, and the song once here).
    next_ready: Option<(u64, Option<Arc<Song>>)>,
    /// Plays reported to the account's history so far (the screens reload it when this moves).
    pub recorded: u64,
    /// What was last written to disk (so it's written only when it changed).
    saved: (u64, u64),
}

pub type Shared = Arc<Mutex<Playback>>;

impl Playback {
    pub fn start(api: Arc<Api>) -> Shared {
        let player = match Player::new() {
            Ok(p) => Some(p),
            Err(e) => {
                log::error!("audio: {e}");
                None
            }
        };
        let pb = Arc::new_cyclic(|me| {
            Mutex::new(Playback {
                api,
                player,
                me: me.clone(),
                queue: Queue::default(),
                song: None,
                loading: None,
                paused: false,
                paused_by_focus: false,
                user: None,
                notice: None,
                failures: 0,
                repaint: None,
                resume: None,
                recorded: 0,
                xfade: std::fs::read_to_string(Self::xfade_file()).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0.0),
                next_ready: None,
                paused_at: None,
                moved: (0.0, Instant::now()),
                saved: (0, 0),
            })
        });
        lock(&pb).restore();
        let w = Arc::downgrade(&pb);
        std::thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                while let Some(pb) = w.upgrade() {
                    lock(&pb).tick();
                    drop(pb);
                    std::thread::sleep(Duration::from_millis(200));
                }
            })
            .ok();
        pb
    }

    pub fn set_repaint(&mut self, ctx: &egui::Context) {
        self.repaint = Some(ctx.clone());
    }

    /// Media buttons, and the song ending by itself.
    fn tick(&mut self) {
        for a in platform::take_media() {
            self.media(a);
        }
        self.save();
        self.crossfade_tick();
        self.stall_tick();
        if self.song.as_ref().is_some_and(|s| s.ended()) && self.loading.is_none() {
            self.song = None;
            match self.queue.ended() {
                Some(t) => self.play(t),
                None => {
                    self.paused = true;
                    self.tell_system();
                }
            }
        }
    }

    pub fn media(&mut self, a: MediaAction) {
        match a {
            MediaAction::Play => self.set_paused(false),
            MediaAction::Pause => self.set_paused(true),
            MediaAction::Toggle => self.set_paused(!self.paused),
            MediaAction::Next => self.next(),
            MediaAction::Prev => self.prev(),
            MediaAction::Seek(ms) => self.seek(ms as f64 / 1000.0),
            MediaAction::FocusLost => {
                if !self.paused {
                    self.paused_by_focus = true;
                    self.set_paused(true);
                }
            }
            MediaAction::FocusBack => {
                if self.paused_by_focus {
                    self.set_paused(false);
                }
            }
        }
    }

    pub fn play_list(&mut self, tracks: Vec<Track>, start: usize) {
        self.failures = 0;
        self.queue.play_queue(tracks, start);
        if let Some(t) = self.queue.current().cloned() {
            self.play(t);
        }
    }

    /// Starts fetching `t`; it plays once its first part is here.
    pub fn play(&mut self, t: Track) {
        if let Some(s) = self.song.take() {
            s.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(p) = &self.player {
            p.stop();
        }
        // A song read ahead for the crossfade, if not this one, is let go.
        if let Some((_, Some(s))) = self.next_ready.take_if(|(id, _)| *id != t.id) {
            s.cancel.store(true, Ordering::Relaxed);
        }
        if self.resume.is_some_and(|(id, _)| id != t.id) {
            self.resume = None;
        }
        self.loading = Some((t.id, Instant::now()));
        self.paused = false;
        self.paused_by_focus = false;
        platform::now_playing(&t, true);
        let (api, me) = (self.api.clone(), self.me.clone());
        std::thread::spawn(move || {
            let r = player::load(api, &t);
            if let Some(pb) = me.upgrade() {
                lock(&pb).loaded(&t, r);
            }
        });
        self.repaint();
    }

    fn loaded(&mut self, t: &Track, r: anyhow::Result<Arc<Song>>) {
        if self.loading.is_none_or(|(id, _)| id != t.id) {
            return;
        }
        self.loading = None;
        match r {
            Ok(song) => {
                self.failures = 0;
                if let Some((_, at)) = self.resume.take().filter(|(id, _)| *id == t.id) {
                    song.seek(at);
                }
                if let Some(p) = &self.player {
                    p.start(song.clone());
                    p.set_paused(false);
                }
                self.song = Some(song);
                self.tell_system();
                self.report_play(t);
            }
            Err(e) => {
                log::warn!("load {}: {e}", t.id);
                self.notice = Some(format!("{}: {}", tl("再生できませんでした"), t.title));
                self.failures += 1;
                // Skip what can't be played, unless nothing has been playing (offline).
                if self.failures < 3 {
                    if let Some(n) = self.queue.next() {
                        self.play(n);
                        return;
                    }
                }
                self.paused = true;
                self.tell_system();
            }
        }
        self.repaint();
    }

    pub fn set_paused(&mut self, paused: bool) {
        if !paused {
            self.paused_by_focus = false;
        }
        if self.song.is_none() {
            // Nothing loaded (it failed, or ended): Play starts the current song again.
            if !paused && self.loading.is_none() {
                if let Some(t) = self.queue.current().cloned() {
                    self.play(t);
                }
            }
            return;
        }
        // Back after a long pause: the stream's addresses (and maybe the phone's audio
        // output) have run out by now, so it's loaded again where it was.
        if !paused && self.paused_at.is_some_and(|at| at.elapsed() > Duration::from_secs(180)) {
            self.paused_at = None;
            self.reload_here(true);
            return;
        }
        self.paused_at = if paused { Some(Instant::now()) } else { None };
        self.paused = paused;
        if let Some(p) = &self.player {
            p.set_paused(paused);
        }
        self.tell_system();
        self.repaint();
    }

    /// Plays the queue's `i`th song.
    pub fn jump(&mut self, i: usize) {
        if let Some(t) = self.queue.jump(i) {
            self.play(t);
        }
    }

    pub fn next(&mut self) {
        if let Some(t) = self.queue.next() {
            self.play(t);
        }
    }

    /// Previous: back to the start if past the first seconds, else the song before.
    pub fn prev(&mut self) {
        if self.song.as_ref().is_some_and(|s| s.position() > 3.0) {
            self.seek(0.0);
            return;
        }
        if let Some(t) = self.queue.prev() {
            self.play(t);
        }
    }

    pub fn seek(&mut self, secs: f64) {
        if let Some(s) = &self.song {
            s.seek(secs);
        } else if let Some((_, at)) = &mut self.resume {
            *at = secs.max(0.0);
        }
        self.tell_system();
    }

    pub fn position(&self) -> f64 {
        match &self.song {
            Some(s) => s.position(),
            None => self.resume.map_or(0.0, |(_, at)| at),
        }
    }

    /// Adds `t` to the account's history.
    fn report_play(&self, t: &Track) {
        if let Some(me) = self.user {
            let (api, t, weak) = (self.api.clone(), t.clone(), self.me.clone());
            std::thread::spawn(move || {
                // A song restored from the last run (or with a permit that ran out)
                // lacks its uploader and permit: the report needs a fresh copy.
                let t = if t.auth.is_empty() || t.uploader.id == 0 {
                    api.tracks_by_ids(&[t.id]).ok().and_then(|v| v.into_iter().next()).unwrap_or(t)
                } else {
                    t
                };
                match api.record_play(&t, me) {
                    Ok(()) => {
                        log::info!("play recorded: {}", t.id);
                        if let Some(pb) = weak.upgrade() {
                            let mut pb = lock(&pb);
                            pb.recorded += 1;
                            pb.repaint();
                        }
                    }
                    Err(e) => log::warn!("play not recorded ({}): {e}", t.id),
                }
            });
        }
    }

    /// The current song loaded afresh, carrying on from where it is (with a new audio
    /// output too, if `new_output`).
    fn reload_here(&mut self, new_output: bool) {
        let Some(t) = self.queue.current().cloned() else { return };
        let at = self.position();
        log::info!("reloading {} at {at:.1}s", t.id);
        if new_output {
            if let Some(p) = &self.player {
                p.stop();
            }
            match Player::new() {
                Ok(p) => self.player = Some(p),
                Err(e) => log::warn!("audio: {e}"),
            }
        }
        // A fresh copy of the track (a new permit), then the song from that point.
        self.play(Track { auth: String::new(), ..t.clone() });
        self.resume = Some((t.id, at));
    }

    /// Playing, yet not moving for a while (its stream stopped coming): load it again there.
    fn stall_tick(&mut self) {
        let Some(song) = &self.song else { return };
        let pos = song.position();
        if self.paused || self.loading.is_some() || song.ended() || (pos - self.moved.0).abs() > 0.05 {
            self.moved = (pos, Instant::now());
            return;
        }
        if self.moved.1.elapsed() > Duration::from_secs(8) {
            self.moved = (pos, Instant::now());
            self.reload_here(false);
        }
    }

    fn xfade_file() -> std::path::PathBuf {
        soundpuff_core::cache_root().join("crossfade.txt")
    }

    /// Sets the crossfade (seconds, 0 off) and keeps it for next time.
    pub fn set_xfade(&mut self, secs: f64) {
        self.xfade = secs;
        self.next_ready = None;
        let _ = std::fs::create_dir_all(soundpuff_core::cache_root());
        let _ = std::fs::write(Self::xfade_file(), secs.to_string());
    }

    /// As the PC app: the next song is read a little before the end, and over the last
    /// `xfade` seconds it fades in while this one fades out.
    fn crossfade_tick(&mut self) {
        let secs = self.xfade;
        let (Some(song), Some(cur)) = (self.song.clone(), self.queue.current().cloned()) else { return };
        if secs <= 0.0 || self.paused || self.loading.is_some() {
            return;
        }
        let Some(next) = self.queue.upcoming().cloned() else {
            self.next_ready = None;
            return;
        };
        let total = cur.duration_ms as f64 / 1000.0;
        let left = total - song.position();
        if total < secs * 3.0 || song.position() < secs {
            return;
        }
        // Read it ahead, 10 s before the fade starts.
        if left <= secs + 10.0 && self.next_ready.as_ref().is_none_or(|(id, _)| *id != next.id) {
            self.next_ready = Some((next.id, None));
            let (api, me, t) = (self.api.clone(), self.me.clone(), next.clone());
            std::thread::spawn(move || {
                let r = player::load(api, &t);
                if let Some(pb) = me.upgrade() {
                    let mut pb = lock(&pb);
                    if let (Ok(s), Some((id, slot))) = (r, pb.next_ready.as_mut()) {
                        if *id == t.id {
                            *slot = Some(s);
                        }
                    }
                }
            });
        }
        if left <= secs {
            let Some((id, Some(ready))) = self.next_ready.take() else { return };
            if id != next.id {
                return;
            }
            let Some(t) = self.queue.next() else { return };
            // (The old one isn't cancelled: it plays on, fading out, until it ends.)
            drop(song);
            if let Some(p) = &self.player {
                p.crossfade(ready.clone(), left.max(0.5));
            }
            self.song = Some(ready);
            self.failures = 0;
            platform::now_playing(&t, true);
            self.tell_system();
            self.report_play(&t);
            self.repaint();
        }
    }

    fn last_file() -> std::path::PathBuf {
        soundpuff_core::cache_root().join("last-play.json")
    }

    /// Writes the queue, its place and the time into the song, when they changed
    /// (whole seconds), so the next start shows the same song where it was left.
    fn save(&mut self) {
        let Some(i) = self.queue.index() else { return };
        let Some(t) = self.queue.current() else { return };
        let key = (t.id, self.position() as u64);
        if key == self.saved {
            return;
        }
        self.saved = key;
        let ids: Vec<u64> = self.queue.items().iter().map(|t| t.id).collect();
        let j = serde_json::json!({
            "ids": ids, "index": i, "pos": self.position(),
            "cur": { "id": t.id, "title": t.title, "artist": t.artist, "artwork": t.artwork, "duration_ms": t.duration_ms },
        });
        let _ = std::fs::create_dir_all(soundpuff_core::cache_root());
        let _ = std::fs::write(Self::last_file(), j.to_string());
    }

    /// The last song, shown paused where it was left; the queue's details (and the song's
    /// permit to stream) come from one request in the background.
    fn restore(&mut self) {
        let Ok(text) = std::fs::read_to_string(Self::last_file()) else { return };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let ids: Vec<u64> = j["ids"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).collect()).unwrap_or_default();
        let index = j["index"].as_u64().unwrap_or(0) as usize;
        if index >= ids.len() {
            return;
        }
        let c = &j["cur"];
        let items: Vec<Track> = ids
            .iter()
            .map(|&id| {
                if id == ids[index] {
                    Track {
                        id,
                        title: c["title"].as_str().unwrap_or("").into(),
                        artist: c["artist"].as_str().unwrap_or("").into(),
                        artwork: c["artwork"].as_str().map(String::from),
                        duration_ms: c["duration_ms"].as_u64().unwrap_or(0),
                        ..Default::default()
                    }
                } else {
                    Track { id, ..Default::default() }
                }
            })
            .collect();
        let pos = j["pos"].as_f64().unwrap_or(0.0);
        self.queue.play_queue(items, index);
        self.paused = true;
        self.resume = Some((ids[index], pos));
        self.saved = (ids[index], pos as u64);
        let (api, me) = (self.api.clone(), self.me.clone());
        std::thread::spawn(move || {
            let Ok(full) = api.tracks_by_ids(&ids) else { return };
            let Some(pb) = me.upgrade() else { return };
            let mut pb = lock(&pb);
            // Only if it's still that queue (nothing else was started meanwhile).
            if full.len() == ids.len() && pb.queue.items().iter().map(|t| t.id).eq(ids.iter().copied()) {
                pb.queue.refill(full);
                pb.repaint();
            }
        });
    }

    fn tell_system(&self) {
        if let Some(t) = self.queue.current() {
            platform::now_playing_at(t, !self.paused && self.song.is_some(), (self.position() * 1000.0) as i64);
        }
    }

    fn repaint(&self) {
        if let Some(c) = &self.repaint {
            c.request_repaint();
        }
    }
}

/// The lock, even if a thread panicked holding it (the state is still usable).
pub fn lock(pb: &Mutex<Playback>) -> MutexGuard<'_, Playback> {
    pb.lock().unwrap_or_else(|e| e.into_inner())
}
