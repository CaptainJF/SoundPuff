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
            })
        });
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
                if let Some(p) = &self.player {
                    p.start(song.clone());
                    p.set_paused(false);
                }
                self.song = Some(song);
                self.tell_system();
                if let Some(me) = self.user {
                    let (api, t) = (self.api.clone(), t.clone());
                    std::thread::spawn(move || {
                        let _ = api.record_play(&t, me);
                    });
                }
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
        }
        self.tell_system();
    }

    pub fn position(&self) -> f64 {
        self.song.as_ref().map_or(0.0, |s| s.position())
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
