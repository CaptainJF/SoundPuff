//! The phone app's screens: bottom tabs (Home, Search, Library), a mini player above them,
//! and the full player over everything.

pub mod art;
pub mod nav;
mod player_view;
pub use player_view::lyric_scroll_target;
mod screens;
pub mod style;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use egui::{Color32, Pos2, Rect, Sense, Vec2, pos2, vec2};
use soundpuff_core::api::{Api, Card, Comment, FeedItem, Playlist, Shelf, Tab, Target, Track, User};
use soundpuff_core::i18n::tl;
use soundpuff_core::lyrics::Lyrics;
use soundpuff_core::queue::Repeat;
use soundpuff_core::themes;

use crate::platform;
use crate::playback::{self, Playback};
use nav::{Nav, Screen};
use style::*;

/// Something loading in the background, and how it went.
pub enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(t) => Some(t),
            _ => None,
        }
    }
    pub fn idle(&self) -> bool {
        matches!(self, Load::Idle)
    }
}

/// What the background threads send back.
pub enum Msg {
    Art(art::ArtMsg),
    Home(Result<Vec<Shelf>, String>),
    Search(u64, Result<soundpuff_core::api::SearchAll, String>),
    List(usize, Result<Vec<Track>, String>),
    /// A Trending-by-genre chip's tracks, by the chip's title.
    Genre(String, Result<Vec<Track>, String>),
    Me(Result<User, String>),
    Likes(Result<Vec<Track>, String>),
    Playlists(Result<Vec<Playlist>, String>),
    Following(Result<Vec<Card>, String>),
    History(Result<Vec<Track>, String>),
    Lyrics(u64, Vec<Lyrics>),
    Comments(u64, Result<Vec<Comment>, String>),
    Liked(Result<Vec<u64>, String>),
    /// A like or unlike was sent: (track, liked, the outcome).
    LikeSent(u64, bool, Result<(), String>),
    Feed(Result<Vec<FeedItem>, String>),
    Recent(Result<Vec<Card>, String>),
    Discover(Result<Vec<Track>, String>),
    UserFull(usize, Result<User, String>),
    UserTracks(usize, Result<Vec<Track>, String>),
    UserLists(usize, Result<Vec<Playlist>, String>),
    UserPeople(usize, Result<Vec<Card>, String>),
    /// A tapped soundcloud.com link or @mention, worked out.
    Resolved(Result<soundpuff_core::api::Resolved, String>),
}

/// A list of tracks opened from a card, a playlist or a person.
/// The playing song's state, copied for one frame.
pub struct Snap {
    pub track: Option<Track>,
    pub pos: f64,
    pub paused: bool,
    pub loading: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
}

/// Someone's profile, as opened: who, the tab showing, and what each tab has loaded.
pub struct UserPage {
    pub user: User,
    pub tab: Tab,
    pub tracks: Load<Vec<Track>>,
    pub playlists: Load<Vec<Playlist>>,
    pub people: Load<Vec<Card>>,
}

pub struct ListPage {
    pub title: String,
    /// The card's or playlist's picture, if it had one.
    pub art: Option<String>,
    pub tracks: Load<Vec<Track>>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum NpTab {
    Art,
    Lyrics,
    Comments,
    Queue,
    About,
}

pub struct App {
    pub api: Arc<Api>,
    pub pb: playback::Shared,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub nav: Nav,
    pub art: art::Art,
    pub home: Load<Vec<Shelf>>,
    pub search_q: String,
    search_gen: u64,
    pub search: Load<soundpuff_core::api::SearchAll>,
    /// Search's tabs: All, Tracks, Profiles, Playlists, Albums.
    pub search_tab: usize,
    pub lists: Vec<ListPage>,
    pub users: Vec<UserPage>,
    /// The Feed's top switch: 0 Discover, 1 Following.
    pub feed_mode: usize,
    pub discover: Load<Vec<Track>>,
    /// Which Discover card is showing, and how far it's been dragged.
    pub discover_at: usize,
    pub discover_drag: f32,
    /// The song whose "add to playlist" sheet is open.
    pub add_pick: Option<Track>,
    /// The song whose … menu is open.
    pub menu_pick: Option<Track>,
    /// The backdrop's cover, the one before it (fading out) and when the change began.
    pub bg_url: Option<String>,
    pub bg_prev: Option<String>,
    pub bg_fade: f64,
    pub me: Load<User>,
    pub likes: Load<Vec<Track>>,
    pub playlists: Load<Vec<Playlist>>,
    pub following: Load<Vec<Card>>,
    pub history: Load<Vec<Track>>,
    pub feed: Load<Vec<FeedItem>>,
    pub recent: Load<Vec<Card>>,
    pub liked: std::collections::HashSet<u64>,
    /// A like held back by SoundCloud's bot check, sent again once its CAPTCHA is solved.
    pub captcha_retry: Option<(u64, bool)>,
    /// The flowing backdrop's time, held while paused (it isn't redrawn then).
    pub flow_frozen: Option<f32>,
    /// Time spent paused, taken off the flow's clock.
    pub flow_shift: f32,
    /// The liked-ids list was asked for this session (Home's hearts).
    pub liked_loaded: bool,
    /// Play the likes shuffled once they arrive (the banner's Shuffle, tapped before).
    pub shuffle_likes: bool,
    pub lib_tab: usize,
    /// Trending by genre on Home: the chip picked, and each opened genre's tracks.
    pub genre_pick: usize,
    pub genre_tracks: std::collections::HashMap<String, Load<Vec<Track>>>,
    pub error: Option<(String, Instant)>,
    pub lyrics: Option<(u64, Load<Vec<Lyrics>>)>,
    /// The lyrics were scrolled by hand: they stop following the song until "back to now".
    pub lyr_free: bool,
    /// Where the following lyrics are scrolled to (eased toward the current line).
    pub lyr_pos: Option<f32>,
    /// Each lyric line's own scroll (position, speed), springing after `lyr_pos` (Apple Music's way).
    pub lyr_spring: Vec<(f32, f32)>,
    /// The scroll the lines were heading for before the last change, and when it changed.
    pub lyr_wave: (f32, f32, f64),
    /// How far the player has been pulled down (to put it away).
    pub np_drag: f32,
    /// How far the player is up (0 put away, 1 open), eased toward where it's going.
    pub np_show: f32,
    /// Its speed (shares of the screen a second), for the spring.
    pub np_vel: f32,
    /// The plays reported last time the history was loaded.
    pub seen_recorded: u64,
    /// How far down it's drawn while sliding (the frame's share of `np_show`).
    pub np_slide: f32,
    pub comments: Option<(u64, Load<Vec<Comment>>)>,
    pub np_tab: NpTab,
    /// Settings page: the language picked.
    pub lang: soundpuff_core::i18n::Lang,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style::fonts(&cc.egui_ctx);
        #[cfg(target_os = "android")]
        platform::android::set_ctx(&cc.egui_ctx);
        #[cfg(target_os = "ios")]
        {
            // After UIKit has started: the lock screen's buttons only take hold then.
            platform::ios::set_ctx(&cc.egui_ctx);
            platform::ios::init_audio();
            if let Some(rs) = &cc.wgpu_render_state {
                soundpuff_core::backdrop::wgpu_flow::init(rs);
            }
        }
        let settings = platform::Settings::load();
        themes::set(settings.theme.min(themes::ALL.len() - 1));
        soundpuff_core::i18n::set(settings.lang);
        style::visuals(&cc.egui_ctx);
        // A refused token (they last a few hours) is renewed through the sign-in's cookies.
        soundpuff_core::set_token_refresher(platform::refresh_token);
        let api = Arc::new(Api::new().expect("http client"));
        // Colour emoji as Android draws them (Google's), shown as pictures over the text.
        // Each phone's own emoji: Apple's on an iPhone, Google's (Android's) elsewhere.
        #[cfg(target_os = "ios")]
        soundpuff_core::emoji::load(api.http.clone());
        #[cfg(not(target_os = "ios"))]
        soundpuff_core::emoji::load_google(api.http.clone());
        let token = std::fs::read_to_string(soundpuff_core::token_path()).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        api.set_token(token);
        let (tx, rx) = channel();
        let pb = Playback::start(api.clone());
        playback::lock(&pb).set_repaint(&cc.egui_ctx);
        let mut app = Self {
            api,
            pb,
            tx,
            rx,
            nav: Nav::default(),
            art: art::Art::default(),
            home: Load::Idle,
            search_q: String::new(),
            search_gen: 0,
            search: Load::Idle,
            search_tab: 0,
            lists: Vec::new(),
            users: Vec::new(),
            feed_mode: 1,
            discover: Load::Idle,
            discover_at: 0,
            discover_drag: 0.0,
            add_pick: None,
            menu_pick: None,
            bg_url: None,
            bg_prev: None,
            bg_fade: 0.0,
            me: Load::Idle,
            likes: Load::Idle,
            playlists: Load::Idle,
            following: Load::Idle,
            history: Load::Idle,
            feed: Load::Idle,
            recent: Load::Idle,
            liked: Default::default(),
            captcha_retry: None,
            flow_frozen: None,
            flow_shift: 0.0,
            liked_loaded: false,
            shuffle_likes: false,
            lib_tab: 0,
            genre_pick: 0,
            genre_tracks: Default::default(),
            error: None,
            lyrics: None,
            lyr_free: false,
            lyr_pos: None,
            lyr_spring: Vec::new(),
            lyr_wave: (0.0, 0.0, 0.0),
            np_drag: 0.0,
            np_show: 0.0,
            np_vel: 0.0,
            seen_recorded: 0,
            np_slide: 0.0,
            comments: None,
            np_tab: NpTab::Art,
            lang: settings.lang,
        };
        std::thread::spawn(art::trim_cache);
        app.load_home(&cc.egui_ctx);
        // What was last seen, at once; the fresh answers replace it when they come.
        if let Some(h) = soundpuff_core::api::Api::home_saved() {
            app.home = Load::Ready(h);
        }
        if app.signed_in() {
            app.load_me(&cc.egui_ctx);
            // The account and its recently played as last seen, until the fresh ones come.
            if let Some(u) = soundpuff_core::api::Api::me_saved() {
                playback::lock(&app.pb).user = Some(u.id);
                app.me = Load::Ready(u);
            }
            if let Some(r) = soundpuff_core::api::Api::recent_saved() {
                app.recent = Load::Ready(r);
                app.spawn(&cc.egui_ctx, |a| a.recent(), Msg::Recent);
            }
        }
        app
    }

    pub fn signed_in(&self) -> bool {
        self.api.token().is_some()
    }

    /// Runs `f` on a thread and hands its result to `wrap` as a message.
    pub fn spawn<T: Send + 'static>(&self, ctx: &egui::Context, f: impl FnOnce(&Api) -> anyhow::Result<T> + Send + 'static, wrap: impl FnOnce(Result<T, String>) -> Msg + Send + 'static) {
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = f(&api).map_err(|e| e.to_string());
            let _ = tx.send(wrap(r));
            ctx.request_repaint();
        });
    }

    pub fn load_home(&mut self, ctx: &egui::Context) {
        self.home = Load::Loading;
        self.spawn(ctx, |a| a.home(), Msg::Home);
    }

    pub fn run_search(&mut self, ctx: &egui::Context) {
        let q = self.search_q.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_gen += 1;
        let g = self.search_gen;
        self.search = Load::Loading;
        self.spawn(ctx, move |a| a.search_all(&q), move |r| Msg::Search(g, r));
    }

    pub fn load_me(&mut self, ctx: &egui::Context) {
        self.me = Load::Loading;
        self.spawn(ctx, |a| a.me(), Msg::Me);
    }

    /// What Home needs once signed in: the recently played grid and which songs are liked
    /// (for the hearts). The library's own lists wait until their tab is opened.
    pub fn load_home_extras(&mut self, ctx: &egui::Context) {
        if self.recent.idle() {
            self.recent = Load::Loading;
            self.spawn(ctx, |a| a.recent(), Msg::Recent);
        }
        if !self.liked_loaded {
            self.liked_loaded = true;
            self.spawn(ctx, |a| a.liked_ids(), Msg::Liked);
        }
    }

    /// One of the library's lists (0 likes, 1 playlists, 2 following, 3 history), fetched when
    /// its tab is first shown or Retry is tapped; only that one.
    pub fn load_lib_list(&mut self, ctx: &egui::Context, k: usize) {
        let Some(me) = self.me.ready().map(|u| u.id) else { return };
        match k {
            0 => {
                self.likes = Load::Loading;
                self.spawn(ctx, move |a| a.likes(me).map(|p| p.tracks), Msg::Likes);
            }
            1 => {
                self.playlists = Load::Loading;
                self.spawn(ctx, move |a| a.my_playlists_with_art(me), Msg::Playlists);
            }
            2 => {
                self.following = Load::Loading;
                self.spawn(ctx, move |a| a.following(me, 200), Msg::Following);
            }
            _ => {
                self.history = Load::Loading;
                self.spawn(ctx, |a| a.history(), Msg::History);
            }
        }
    }

    pub fn load_feed(&mut self, ctx: &egui::Context) {
        self.feed = Load::Loading;
        self.spawn(ctx, |a| a.feed(None).map(|(f, _)| f), Msg::Feed);
    }

    /// Opens a list of tracks (a card or a playlist) as a page of its own.
    pub fn open_list(&mut self, ctx: &egui::Context, title: String, art: Option<String>, target: Target) {
        if let Target::User(u) = target {
            return self.open_user(ctx, u);
        }
        let i = self.lists.len();
        self.lists.push(ListPage { title, art, tracks: Load::Loading });
        self.spawn(ctx, move |a| a.card_tracks(&target), move |r| Msg::List(i, r));
        self.nav.push(Screen::List(i));
    }

    /// A link or @mention tapped in a description or comment: SoundCloud's own open here
    /// (the player steps aside), anything else in the browser.
    pub fn open_link(&mut self, ctx: &egui::Context, target: &str) {
        let url = match target.strip_prefix('@') {
            Some(name) => format!("https://soundcloud.com/{name}"),
            None if target.starts_with("http") => target.to_string(),
            None => format!("https://{target}"),
        };
        let host = url.split('/').nth(2).unwrap_or("");
        if !(host.ends_with("soundcloud.com") || host == "snd.sc") {
            platform::open_url(&url);
            return;
        }
        self.spawn(ctx, move |a| a.resolve(&url), Msg::Resolved);
    }

    pub fn open_user(&mut self, ctx: &egui::Context, u: User) {
        let i = self.users.len();
        let id = u.id;
        self.users.push(UserPage { user: u, tab: Tab::Top, tracks: Load::Idle, playlists: Load::Idle, people: Load::Idle });
        // The rest of them (banner, counts, bio): the card only had the name and picture.
        self.spawn(ctx, move |a| a.user(id), move |r| Msg::UserFull(i, r));
        self.user_tab(ctx, i, Tab::Top);
        self.nav.push(Screen::User(i as u64));
    }

    /// Shows tab `tab` of profile `i`, loading it the first time.
    pub fn user_tab(&mut self, ctx: &egui::Context, i: usize, tab: Tab) {
        let Some(p) = self.users.get_mut(i) else { return };
        let id = p.user.id;
        let switched = p.tab != tab;
        p.tab = tab;
        match tab {
            Tab::Top | Tab::Tracks | Tab::Reposts => {
                if switched || p.tracks.idle() {
                    p.tracks = Load::Loading;
                    self.spawn(ctx, move |a| a.user_tab(id, tab).map(|p| p.tracks), move |r| Msg::UserTracks(i, r));
                }
            }
            Tab::Playlists => {
                if p.playlists.idle() {
                    p.playlists = Load::Loading;
                    self.spawn(ctx, move |a| a.user_playlists(id), move |r| Msg::UserLists(i, r));
                }
            }
            Tab::Followers | Tab::Following => {
                if switched || p.people.idle() {
                    p.people = Load::Loading;
                    let f = tab == Tab::Followers;
                    self.spawn(ctx, move |a| if f { a.followers(id, 60) } else { a.following(id, 60) }, move |r| Msg::UserPeople(i, r));
                }
            }
            Tab::About => {}
        }
    }

    /// Discover: tracks from SoundCloud's own picks for this account (the home page's
    /// generated lists), a card at a time.
    pub fn load_discover(&mut self, ctx: &egui::Context) {
        self.discover = Load::Loading;
        self.discover_at = 0;
        self.spawn(
            ctx,
            |a| {
                let targets: Vec<Target> = a.home()?.into_iter().flat_map(|s| s.items).map(|c| c.target).filter(|t| matches!(t, Target::System(_) | Target::SystemUrn(_))).take(4).collect();
                let mut seen = std::collections::HashSet::new();
                let mut out = Vec::new();
                for t in &targets {
                    for tr in a.card_tracks(t).unwrap_or_default() {
                        if seen.insert(tr.id) {
                            out.push(tr);
                        }
                    }
                }
                Ok(out.into_iter().take(60).collect())
            },
            Msg::Discover,
        );
    }

    /// What's playing, for the screens (a copy: the playback thread keeps the original).
    pub fn snap(&self) -> Snap {
        let pb = playback::lock(&self.pb);
        Snap {
            track: pb.queue.current().cloned(),
            pos: pb.position(),
            paused: pb.paused || pb.song.is_none(),
            loading: pb.loading.is_some(),
            shuffle: pb.queue.shuffle(),
            repeat: pb.queue.repeat(),
        }
    }

    /// Plays `tracks` from `start` as the new queue.
    pub fn play_list(&mut self, _ctx: &egui::Context, tracks: Vec<Track>, start: usize) {
        playback::lock(&self.pb).play_list(tracks, start);
    }

    /// "Play next": right after the playing song; plays it now if nothing is.
    pub fn play_next(&mut self, t: Track) {
        let mut pb = playback::lock(&self.pb);
        if pb.queue.index().is_none() { pb.play_list(vec![t], 0) } else { pb.queue.play_next(t) }
    }

    /// "Add to queue": at the end; plays it now if nothing is.
    pub fn add_to_queue(&mut self, t: Track) {
        let mut pb = playback::lock(&self.pb);
        if pb.queue.index().is_none() { pb.play_list(vec![t], 0) } else { pb.queue.add(t) }
    }

    pub fn toggle_pause(&mut self) {
        let mut pb = playback::lock(&self.pb);
        let p = !pb.paused;
        pb.set_paused(p);
    }

    pub fn next(&mut self, _ctx: &egui::Context) {
        playback::lock(&self.pb).next();
    }

    pub fn prev(&mut self, _ctx: &egui::Context) {
        playback::lock(&self.pb).prev();
    }

    pub fn seek(&mut self, secs: f64) {
        playback::lock(&self.pb).seek(secs);
    }

    pub fn toggle_shuffle(&mut self) {
        playback::lock(&self.pb).queue.toggle_shuffle();
    }

    pub fn cycle_repeat(&mut self) {
        playback::lock(&self.pb).queue.cycle_repeat();
    }

    /// Loads what the full player's open tab shows, for the playing song.
    pub fn want_np_tab(&mut self, ctx: &egui::Context) {
        let Some(t) = self.snap().track else { return };
        match self.np_tab {
            NpTab::Art | NpTab::Queue | NpTab::About => {}
            NpTab::Lyrics => {
                if self.lyrics.as_ref().is_none_or(|(id, _)| *id != t.id) {
                    self.lyrics = Some((t.id, Load::Loading));
                    self.lyr_free = false;
                    let (api, tx, ctx2) = (self.api.clone(), self.tx.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let l = soundpuff_core::lyrics::fetch(&api.http, t.id, &t.artist, &t.title, t.duration_ms as f64 / 1000.0);
                        let _ = tx.send(Msg::Lyrics(t.id, l));
                        ctx2.request_repaint();
                    });
                }
            }
            NpTab::Comments => {
                if self.comments.as_ref().is_none_or(|(id, _)| *id != t.id) {
                    self.comments = Some((t.id, Load::Loading));
                    let id = t.id;
                    self.spawn(ctx, move |a| a.comments(id, None).map(|(c, _)| c), move |r| Msg::Comments(id, r));
                }
            }
        }
    }

    pub fn toggle_like(&mut self, ctx: &egui::Context, track: u64) {
        let on = !self.liked.contains(&track);
        self.send_like(ctx, track, on);
    }

    /// Shows `track` as liked (or not) at once, and sends it; `LikeSent` undoes it on failure.
    fn send_like(&mut self, ctx: &egui::Context, track: u64, on: bool) {
        let Some(me) = self.me.ready().map(|u| u.id) else { return };
        if on {
            self.liked.insert(track);
        } else {
            self.liked.remove(&track);
        }
        self.spawn(ctx, move |a| a.set_like(me, track, on), move |r| Msg::LikeSent(track, on, r));
    }

    pub fn show_error(&mut self, e: impl Into<String>) {
        let e = e.into();
        if !e.is_empty() {
            log::warn!("{e}");
            self.error = Some((e, Instant::now()));
        }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Art(a) => self.art.done(ctx, a),
                Msg::Home(r) => self.home = into_load(r),
                Msg::Search(g, r) => {
                    if g == self.search_gen {
                        self.search = into_load(r);
                    }
                }
                Msg::Genre(g, r) => {
                    self.genre_tracks.insert(g, into_load(r));
                }
                Msg::List(i, r) => {
                    if let Some(l) = self.lists.get_mut(i) {
                        l.tracks = into_load(r);
                    }
                }
                Msg::Me(r) => {
                    let unauthorized = r.as_ref().err().is_some_and(|e| soundpuff_core::api::is_unauthorized_text(e));
                    self.me = into_load(r);
                    playback::lock(&self.pb).user = self.me.ready().map(|u| u.id);
                    if unauthorized {
                        // Expired and not renewed: forget the token but keep the site's sign-in,
                        // so signing in again takes one tap, not the password.
                        self.sign_out_keeping_site();
                    } else {
                        self.load_home_extras(ctx);
                    }
                }
                Msg::Likes(r) => {
                    self.likes = into_load(r);
                    // The banner's Shuffle was tapped before the likes were here.
                    if std::mem::take(&mut self.shuffle_likes) {
                        if let Some(t) = self.likes.ready().cloned().filter(|t| !t.is_empty()) {
                            let start = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % t.len();
                            self.play_list(ctx, t, start);
                            if !self.snap().shuffle {
                                self.toggle_shuffle();
                            }
                        }
                    }
                }
                Msg::Playlists(r) => self.playlists = into_load(r),
                Msg::Following(r) => self.following = into_load(r),
                Msg::History(r) => self.history = into_load(r),
                Msg::Feed(r) => self.feed = into_load(r),
                Msg::Recent(r) => self.recent = into_load(r),
                Msg::Discover(r) => self.discover = into_load(r),
                Msg::Resolved(r) => match r {
                    Ok(soundpuff_core::api::Resolved::Track(t)) => {
                        self.play_list(ctx, vec![t], 0);
                        self.nav.open_player();
                    }
                    Ok(soundpuff_core::api::Resolved::User(u)) => {
                        self.nav.close_player();
                        self.open_user(ctx, u);
                    }
                    Ok(soundpuff_core::api::Resolved::List(c)) => {
                        self.nav.close_player();
                        self.open_list(ctx, c.title, c.artwork, c.target);
                    }
                    Err(e) => log::warn!("link: {e}"),
                },
                Msg::UserFull(i, r) => {
                    if let (Some(p), Ok(u)) = (self.users.get_mut(i), r) {
                        p.user = u;
                    }
                }
                Msg::UserTracks(i, r) => {
                    if let Some(p) = self.users.get_mut(i) {
                        p.tracks = into_load(r);
                    }
                }
                Msg::UserLists(i, r) => {
                    if let Some(p) = self.users.get_mut(i) {
                        p.playlists = into_load(r);
                    }
                }
                Msg::UserPeople(i, r) => {
                    if let Some(p) = self.users.get_mut(i) {
                        p.people = into_load(r);
                    }
                }
                Msg::LikeSent(track, on, r) => {
                    if let Err(e) = r {
                        // Not done: put the heart back as it was.
                        if on {
                            self.liked.remove(&track);
                        } else {
                            self.liked.insert(track);
                        }
                        if let Some(url) = soundpuff_core::api::captcha_url(&e) {
                            // SoundCloud's bot check: the user solves its CAPTCHA, then it's sent again.
                            self.captcha_retry = Some((track, on));
                            platform::show_captcha(url);
                        } else {
                            self.show_error(e);
                        }
                    }
                }
                Msg::Liked(r) => match r {
                    Ok(ids) => self.liked = ids.into_iter().collect(),
                    Err(e) => self.show_error(e),
                },
                Msg::Lyrics(id, l) => {
                    if let Some((lid, slot)) = &mut self.lyrics {
                        if *lid == id {
                            *slot = Load::Ready(l);
                        }
                    }
                }
                Msg::Comments(id, r) => {
                    if let Some((cid, slot)) = &mut self.comments {
                        if *cid == id {
                            *slot = into_load(r);
                        }
                    }
                }
            }
        }
    }

    /// Signs out, here and on the site (the user asked to).
    pub fn sign_out(&mut self) {
        platform::clear_login();
        self.sign_out_keeping_site();
    }

    /// Forgets the token only; the site's own sign-in (its cookies) stays.
    pub fn sign_out_keeping_site(&mut self) {
        let _ = std::fs::remove_file(soundpuff_core::token_path());
        self.api.set_token(None);
        self.me = Load::Idle;
        self.likes = Load::Idle;
        self.playlists = Load::Idle;
        self.following = Load::Idle;
        self.history = Load::Idle;
        self.feed = Load::Idle;
        self.recent = Load::Idle;
        self.discover = Load::Idle;
        self.liked.clear();
        self.liked_loaded = false;
        soundpuff_core::api::Api::forget_saved();
        // And everyone's again once signed out.
        self.home = Load::Idle;
    }

    /// A token from the sign-in screen.
    pub fn signed_in_with(&mut self, ctx: &egui::Context, token: String) {
        let _ = std::fs::create_dir_all(soundpuff_core::cache_root());
        let _ = std::fs::write(soundpuff_core::token_path(), &token);
        self.api.set_token(Some(token));
        self.load_me(ctx);
        // Home is the account's own once signed in, and so are the Feed's two halves.
        self.load_home(ctx);
        self.feed = Load::Idle;
        self.discover = Load::Idle;
    }

    /// What the system tells the app: media buttons, the sign-in's result, typed text.
    fn platform_events(&mut self, ctx: &egui::Context) {
        for e in platform::take_events() {
            match e {
                platform::Event::Login(t) => self.signed_in_with(ctx, t),
                platform::Event::Tab(k) => {
                    let s = [Screen::Home, Screen::Feed, Screen::Search, Screen::Library][k.min(3)].clone();
                    if s == Screen::Feed && self.feed.idle() {
                        self.load_feed(ctx);
                    }
                    self.nav.tab(s);
                }
                platform::Event::Captcha(cookie) => {
                    self.api.set_datadome(&cookie, platform::web_ua());
                    if let Some((track, on)) = self.captcha_retry.take() {
                        self.send_like(ctx, track, on);
                    }
                }
                platform::Event::Text(t) => {
                    self.search_q = t;
                    self.nav.tab(Screen::Search);
                    self.run_search(ctx);
                }
            }
        }
    }
}

fn into_load<T>(r: Result<T, String>) -> Load<T> {
    match r {
        Ok(t) => Load::Ready(t),
        Err(e) => Load::Failed(e),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        self.platform_events(&ctx);
        let notice = playback::lock(&self.pb).notice.take();
        if let Some(n) = notice {
            self.show_error(n);
        }
        let snap = self.snap();
        // A new song while lyrics or comments are open: theirs.
        let shown = match self.np_tab {
            NpTab::Art => None,
            NpTab::Lyrics => self.lyrics.as_ref().map(|(id, _)| *id),
            NpTab::Comments => self.comments.as_ref().map(|(id, _)| *id),
            NpTab::Queue | NpTab::About => snap.track.as_ref().map(|t| t.id),
        };
        if self.np_tab != NpTab::Art && snap.track.as_ref().is_some_and(|t| Some(t.id) != shown) {
            self.want_np_tab(&ctx);
        }
        // The system Back button: closes the sheet first, then walks the screens back.
        if ctx.input(|i| i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)) {
            if self.menu_pick.is_some() {
                self.menu_pick = None;
            } else if self.add_pick.is_some() {
                self.add_pick = None;
            } else if !self.nav.back() {
                platform::move_to_back();
            }
        }

        // A play was added to the account's history: what shows it loads again (the
        // server takes a moment to list it).
        let recorded = playback::lock(&self.pb).recorded;
        if recorded != self.seen_recorded {
            self.seen_recorded = recorded;
            if !self.history.idle() {
                self.spawn(&ctx, |a| {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    a.history()
                }, Msg::History);
            }
            self.spawn(&ctx, |a| {
                std::thread::sleep(std::time::Duration::from_secs(2));
                a.recent()
            }, Msg::Recent);
        }
        let full = ui.max_rect();
        let safe = platform::safe_area(&ctx, full);
        let t = themes::current();
        ui.painter().rect_filled(full, 0.0, rgb(t.bg));
        themes::paint_wash(t, ui.painter(), full);
        self.paint_backdrop(ui, frame, full, false);

        // Bottom: tabs, and the mini player above them.
        // iOS: the system's own tab bar (Liquid Glass) sits there instead, over the home strip.
        #[cfg(target_os = "ios")]
        let tabs_h = (platform::ios::tab_bar_height() - (full.bottom() - safe.bottom())).max(TAB_H);
        #[cfg(not(target_os = "ios"))]
        let tabs_h = TAB_H;
        let tabs = Rect::from_min_max(pos2(safe.left(), safe.bottom() - tabs_h), safe.right_bottom());
        let mini = if snap.track.is_some() { Some(Rect::from_min_max(pos2(safe.left() + 8.0, tabs.top() - MINI_H - 6.0), pos2(safe.right() - 8.0, tabs.top() - 6.0))) } else { None };
        #[cfg(not(target_os = "ios"))]
        let page = Rect::from_min_max(safe.min, pos2(safe.right(), mini.map_or(tabs.top(), |m| m.top() - 4.0)));
        // iOS: the page runs on under the glass tab bar (and the mini player), as in Apple's own
        // apps; its lists end with room for both (see `screens::vscroll`).
        #[cfg(target_os = "ios")]
        let page = Rect::from_min_max(safe.min, pos2(safe.right(), full.bottom()));
        #[cfg(target_os = "ios")]
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("bottom-pad"), full.bottom() - mini.map_or(tabs.top(), |m| m.top() - 4.0)));

        let mut page_ui = ui.new_child(egui::UiBuilder::new().max_rect(page).layout(egui::Layout::top_down(egui::Align::Min)));
        page_ui.set_clip_rect(page);
        screens::page(self, &mut page_ui);

        if let Some(m) = mini {
            player_view::mini(self, ui, m);
        }
        #[cfg(not(target_os = "ios"))]
        self.tab_bar(ui, tabs, full);
        #[cfg(target_os = "ios")]
        {
            // The glass bar only shows; the taps on it land here. Its four tabs share the
            // capsule (inset from the screen's sides) evenly, over the bar's top 49 pt.
            // As in the official app, it slides down out of sight while the player comes up
            // (and back while it goes, or follows the finger pulling it down).
            let up = (self.np_show - self.np_drag / full.height().max(1.0)).clamp(0.0, 1.0);
            let show = up < 0.999 && self.menu_pick.is_none() && self.add_pick.is_none();
            if show && self.np_show == 0.0 {
                let band = Rect::from_min_max(pos2(full.left() + 20.0, tabs.top()), pos2(full.right() - 20.0, tabs.top() + 49.0));
                let w = band.width() / 4.0;
                for (k, s) in [Screen::Home, Screen::Feed, Screen::Search, Screen::Library].into_iter().enumerate() {
                    let cell = Rect::from_min_size(pos2(band.left() + w * k as f32, band.top()), vec2(w, band.height()));
                    if ui.interact(cell, egui::Id::new(("gtab", k)), Sense::click()).clicked() {
                        if s == Screen::Feed && self.feed.idle() {
                            self.load_feed(ui.ctx());
                        }
                        self.nav.tab(s);
                    }
                }
            }
            let sel = [Screen::Home, Screen::Feed, Screen::Search, Screen::Library].iter().position(|s| s == self.nav.root()).unwrap_or(0);
            platform::ios::tab_bar(show, sel, [tl("ホーム"), tl("フィード"), tl("検索"), tl("ライブラリ")].map(String::from), up);
        }

        // The player slides up from the bottom and back down, easing in place (as iOS sheets).
        // The official app's: UIView's spring animation of 0.4 s, damping 1 (no bounce), its
        // starting speed the finger's (SCPlayerKit's NewPlayerTransitionDriver). A critically
        // damped spring settles in about 8.6 / ω, so ω = 8.6 / 0.4.
        let goal = if self.nav.player_open() { 1.0 } else { 0.0 };
        if self.np_show != goal || self.np_vel != 0.0 {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            let w = 8.6 / 0.4;
            for _ in 0..4 {
                let h = dt / 4.0;
                let a = -w * w * (self.np_show - goal) - 2.0 * w * self.np_vel;
                self.np_vel += a * h;
                self.np_show += self.np_vel * h;
            }
            if (goal - self.np_show).abs() < 0.002 && self.np_vel.abs() < 0.05 {
                self.np_show = goal;
                self.np_vel = 0.0;
            }
            self.np_show = self.np_show.clamp(0.0, 1.0);
            ctx.request_repaint();
        }
        if self.np_show > 0.0 {
            let e = self.np_show;
            self.np_slide = (1.0 - e) * full.height();
            player_view::full(self, ui, frame, full, safe);
        }
        // The search field (a real Android one) goes when the search screen isn't showing.
        platform::end_frame(self.nav.player_open() || self.add_pick.is_some() || self.menu_pick.is_some());
        #[cfg(target_os = "ios")]
        if platform::ios::needs_ticks() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if self.add_pick.is_some() {
            self.add_sheet(ui, full, safe);
        }
        if self.menu_pick.is_some() {
            self.menu_sheet(ui, full, safe);
        }
        self.toast(ui, safe);
        self.art.pump(&self.api, &self.tx, &ctx);
        // The seek bar and lyrics move while playing.
        if !snap.paused || snap.loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(if self.nav.player_open() { 33 } else { 250 }));
        }
    }

    #[cfg(not(target_os = "ios"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        platform::stop_service();
    }

    #[cfg(target_os = "ios")]
    fn on_exit(&mut self) {
        platform::stop_service();
    }
}

impl App {
    /// The playing song's cover behind the pages (flowing, for themes that flow), veiled by the
    /// theme and darker still for bright covers.
    pub fn paint_backdrop(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame, r: Rect, now_playing: bool) {
        let t = themes::current();
        let veil = if now_playing { t.np_cover } else { t.cover };
        let (Some(veil), Some(track)) = (veil, self.snap().track) else { return };
        let Some(url) = track.artwork.clone() else { return };
        let tex = self.art.get(&url).cloned();
        let Some((small, luma)) = self.art.small(&url) else { return };
        let now = ui.ctx().input(|i| i.time);
        // A new song: the old cover fades out over 1.2 s (as on the desktop).
        if self.bg_url.as_deref() != Some(url.as_str()) {
            self.bg_prev = self.bg_url.take();
            self.bg_url = Some(url.clone());
            self.bg_fade = now;
        }
        let fade = (((now - self.bg_fade) / 1.2) as f32).clamp(0.0, 1.0);
        let fade = fade * fade * (3.0 - 2.0 * fade);
        let prev = if fade < 1.0 { self.bg_prev.as_deref().and_then(|u| self.art.small(u)) } else { None };
        let luma = match &prev {
            Some((_, pl)) => pl + (luma - pl) * fade,
            None => luma,
        };
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let keep = (1.0 - veil as f32 / 255.0) * soundpuff_core::backdrop::readable_dim(luma * (1.0 - veil as f32 / 255.0));
        let p = ui.painter_at(r);
        let time = now as f32;
        if t.flow && !soundpuff_core::backdrop::failed() {
            // The flow's clock stops while paused, so nothing is redrawn for it then; playing,
            // it moves slowly enough for 15 fps behind the pages (30 in the player).
            // The time spent paused is taken off the clock, so playing again carries on from
            // where it stopped (no jump).
            let snap = self.snap();
            if snap.paused && !snap.loading {
                self.flow_frozen.get_or_insert(time);
            } else if let Some(at) = self.flow_frozen.take() {
                self.flow_shift += time - at;
            }
            let time = self.flow_frozen.unwrap_or(time) - self.flow_shift;
            // The first cover comes up out of black, as a new one does over the old.
            let keep = if self.bg_prev.is_none() { keep * fade } else { keep };
            soundpuff_core::backdrop::paint(&p, r, soundpuff_core::backdrop::Frame { cur: small, prev: prev.map(|(i, _)| i), blend: if fade < 1.0 { fade } else { 1.0 }, time, zoom: 1.0, dim: keep });
            if self.flow_frozen.is_none() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(if now_playing { 33 } else { 66 }));
            }
            return;
        }
        let side = r.width().max(r.height()) * 1.3;
        let full_uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let at = Rect::from_center_size(r.center(), vec2(side, side));
        if fade < 1.0 {
            if let Some(pt) = self.bg_prev.clone().and_then(|u| self.art.get(&u).cloned()) {
                p.image(pt.id(), at, full_uv, Color32::WHITE);
            }
        }
        let Some(tex) = tex else { return };
        p.image(tex.id(), at, full_uv, Color32::from_white_alpha((255.0 * fade) as u8));
        let (br, bg, bb) = t.bg;
        p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(br, bg, bb, (255.0 * (1.0 - keep)) as u8));
    }

    /// The tabs along the bottom: icon over label; the open one white (its icon filled where
    /// there's a filled one), the rest dimmed.
    fn tab_bar(&mut self, ui: &mut egui::Ui, r: Rect, full: Rect) {
        use soundpuff_core::icons as ic;
        let t = themes::current();
        // The bar runs under the system's gesture area too.
        let under = Rect::from_min_max(r.min, pos2(r.right(), full.bottom()));
        ui.painter().rect_filled(under, 0.0, rgb(t.menu).gamma_multiply(0.97));
        let items = [
            (Screen::Home, tl("ホーム"), ic::HOME, ic::HOME_FILL),
            (Screen::Feed, tl("フィード"), ic::FEED, ic::FEED),
            (Screen::Search, tl("検索"), ic::SEARCH, ic::SEARCH),
            (Screen::Library, tl("ライブラリ"), ic::LIBRARY, ic::LIBRARY),
        ];
        let w = r.width() / items.len() as f32;
        for (k, (s, label, icon, icon_on)) in items.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.left() + w * k as f32, r.top()), vec2(w, r.height()));
            let resp = ui.interact(cell, egui::Id::new(("tab", k)), Sense::click());
            let on = self.nav.root() == &s && !self.nav.player_open();
            let col = if on { text() } else { dim() };
            ic::paint(ui.painter(), if on { icon_on } else { icon }, cell.center() - vec2(0.0, 8.0), 24.0, col);
            ui.painter().text(cell.center() + vec2(0.0, 15.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.5), col);
            if resp.clicked() {
                if s == Screen::Feed && self.feed.idle() {
                    self.load_feed(ui.ctx());
                }
                self.nav.tab(s);
            }
        }
    }

    /// Plays `t` (if it isn't already) and opens the player on its comments.
    pub fn open_comments(&mut self, ctx: &egui::Context, list: &[Track], k: usize) {
        if self.snap().track.map(|c| c.id) != list.get(k).map(|t| t.id) {
            self.play_list(ctx, list.to_vec(), k);
        }
        self.np_tab = NpTab::Comments;
        self.want_np_tab(ctx);
        self.nav.open_player();
    }

    /// Opens the "add to playlist" sheet for `t` (loading the playlists if need be).
    pub fn open_add(&mut self, ctx: &egui::Context, t: Track) {
        if self.playlists.idle() {
            self.playlists = Load::Loading;
            self.spawn(ctx, |a| a.my_playlists(), Msg::Playlists);
        }
        self.add_pick = Some(t);
    }

    /// The sheet from the bottom listing the account's playlists; tapping one adds the song.
    fn add_sheet(&mut self, ui: &mut egui::Ui, full: Rect, safe: Rect) {
        let ctx = ui.ctx().clone();
        let Some(t) = self.add_pick.clone() else { return };
        let th = themes::current();
        ui.painter().rect_filled(full, 0.0, egui::Color32::from_black_alpha(140));
        let h = (safe.height() * 0.6).max(240.0);
        let sheet = Rect::from_min_max(pos2(full.left(), full.bottom() - h), full.max);
        let outside = ui.interact(full, egui::Id::new("add-scrim"), Sense::click());
        ui.painter().rect_filled(sheet, egui::CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, rgb(th.menu));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sheet.shrink2(vec2(0.0, 12.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        child.horizontal(|ui| {
            ui.add_space(16.0);
            ui.label(egui::RichText::new(tl("プレイリストに追加")).font(style::bold(18.0)).color(rgb(th.text)));
        });
        child.add_space(8.0);
        let mut chosen = None;
        match &self.playlists {
            Load::Ready(ls) => {
                let ls = ls.clone();
                screens::vscroll(child.ctx()).id_salt("add-lists").show(&mut child, |ui| {
                    for p in &ls {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
                        let pic = Rect::from_min_size(pos2(r.left() + 16.0, r.top() + 6.0), vec2(44.0, 44.0));
                        screens::cover(self, ui, pic, p.artwork.as_deref(), 6.0);
                        ui.painter().text(pos2(pic.right() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, &p.title, egui::FontId::proportional(15.0), rgb(th.text));
                        if resp.clicked() {
                            chosen = Some((p.id, p.title.clone()));
                        }
                    }
                    if ls.is_empty() {
                        ui.label(tl("プレイリストがありません"));
                    }
                });
            }
            Load::Failed(e) => {
                child.label(e.as_str());
            }
            _ => {
                child.vertical_centered(|ui| ui.spinner());
            }
        }
        if let Some((pid, title)) = chosen {
            let tid = t.id;
            self.spawn(&ctx, move |a| a.add_to_playlist(pid, tid), |r| Msg::Liked(Err(r.err().unwrap_or_default())));
            self.error = Some((soundpuff_core::i18n::tlf(tl("「{}」に追加しました"), &[&title]), Instant::now()));
            self.add_pick = None;
        } else if outside.clicked() && !sheet.contains(outside.interact_pointer_pos().unwrap_or_default()) {
            self.add_pick = None;
        }
    }

    /// A song's … menu, as a sheet from the bottom (as the official app): the song at the
    /// top, then Play next, Add to queue, Like, Add to playlist, Go to artist, Copy link.
    fn menu_sheet(&mut self, ui: &mut egui::Ui, full: Rect, safe: Rect) {
        let ctx = ui.ctx().clone();
        let Some(t) = self.menu_pick.clone() else { return };
        let th = themes::current();
        let signed = self.signed_in();
        let liked = self.liked.contains(&t.id);
        // (label, action) — the action's index is matched below.
        let mut items: Vec<(&str, u8)> = vec![(tl("次に再生"), 0), (tl("キューに追加"), 1)];
        if signed {
            items.push((if liked { tl("いいねを取り消す") } else { tl("いいね") }, 2));
            items.push((tl("プレイリストに追加"), 3));
        }
        items.push((tl("アーティストへ移動"), 4));
        if !t.permalink.is_empty() {
            items.push((tl("リンクをコピー"), 5));
        }
        const ITEM: f32 = 52.0;
        let h = 84.0 + ITEM * items.len() as f32 + (full.bottom() - safe.bottom()) + 12.0;
        let open = ctx.animate_bool_with_time(egui::Id::new("menu-sheet"), true, 0.18);
        ui.painter().rect_filled(full, 0.0, egui::Color32::from_black_alpha((140.0 * open) as u8));
        let top = full.bottom() - h * open;
        let sheet = Rect::from_min_max(pos2(full.left(), top), pos2(full.right(), top + h));
        let outside = ui.interact(full, egui::Id::new("menu-scrim"), Sense::click());
        ui.painter().rect_filled(sheet, egui::CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, rgb(th.menu));
        // The grabber, then the song.
        ui.painter().rect_filled(Rect::from_center_size(pos2(sheet.center().x, sheet.top() + 8.0), vec2(36.0, 5.0)), 2.5, rgb(th.text).gamma_multiply(0.3));
        let pic = Rect::from_min_size(pos2(sheet.left() + 16.0, sheet.top() + 20.0), vec2(52.0, 52.0));
        screens::cover(self, ui, pic, t.artwork.as_deref(), 4.0);
        let w = sheet.right() - pic.right() - 28.0;
        let g = screens::job_line(ui, &[(&t.title, style::bold(16.0), rgb(th.text))], w, 1);
        g.put(ui, pos2(pic.right() + 12.0, pic.top() + 6.0), rgb(th.text));
        let g = screens::one_line(ui, &t.artist, 14.0, style::dim(), w);
        g.put(ui, pos2(pic.right() + 12.0, pic.top() + 30.0), style::dim());
        ui.painter().hline(sheet.x_range(), sheet.top() + 84.0, egui::Stroke::new(1.0, style::faint().gamma_multiply(0.3)));
        let mut chosen = None;
        for (k, (label, act)) in items.iter().enumerate() {
            let r = Rect::from_min_size(pos2(sheet.left(), sheet.top() + 84.0 + ITEM * k as f32), vec2(sheet.width(), ITEM));
            let resp = ui.interact(r, egui::Id::new(("menu-item", k)), Sense::click());
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(r, 0.0, style::faint().gamma_multiply(0.2));
            }
            ui.painter().text(pos2(r.left() + 20.0, r.center().y), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(16.0), rgb(th.text));
            if resp.clicked() {
                chosen = Some(*act);
            }
        }
        match chosen {
            Some(0) => {
                self.play_next(t);
                self.error = Some((tl("次に再生します").to_string(), Instant::now()));
            }
            Some(1) => {
                self.add_to_queue(t);
                self.error = Some((tl("キューに追加しました").to_string(), Instant::now()));
            }
            Some(2) => self.toggle_like(&ctx, t.id),
            Some(3) => {
                self.menu_pick = None;
                self.open_add(&ctx, t);
                return;
            }
            Some(4) => {
                self.nav.close_player();
                self.open_user(&ctx, t.uploader.clone());
            }
            Some(5) => {
                platform::copy_text(&ctx, t.permalink.clone());
                self.error = Some((tl("リンクをコピーしました").to_string(), Instant::now()));
            }
            _ => {
                if outside.clicked() && !sheet.contains(outside.interact_pointer_pos().unwrap_or_default()) {
                    self.menu_pick = None;
                }
                return;
            }
        }
        self.menu_pick = None;
    }

    fn toast(&mut self, ui: &mut egui::Ui, safe: Rect) {
        let Some((msg, at)) = &self.error else { return };
        if at.elapsed().as_secs() > 4 {
            self.error = None;
            return;
        }
        let t = themes::current();
        let galley = ui.painter().layout(msg.clone(), egui::FontId::proportional(14.0), rgb(t.text), safe.width() - 64.0);
        let r = Rect::from_center_size(pos2(safe.center().x, safe.top() + 40.0), galley.size() + Vec2::splat(24.0));
        ui.painter().rect_filled(r, 12.0, rgb(t.menu));
        ui.painter().galley(r.min + Vec2::splat(12.0), galley, rgb(t.text));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
}

