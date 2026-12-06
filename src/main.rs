#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SoundCloud desktop client, no login: search, play full-length tracks, queue.
//!
//! Dev hooks: SC_QUERY (first search), SC_AUTOPLAY=1 (play the first playable hit),
//! SC_SHOT=path.png with SC_SHOT_DELAY=secs (screenshot the window, then quit).

mod api;
mod i18n;
mod update;
mod media;
mod discord;
mod background;
mod download;
mod login;
mod wallpaper;
mod emoji;
mod player;
mod spatial;
mod viz;

use crate::i18n::{tl, tlf};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};

use api::{Api, Card, Comment, FeedItem, Hit, Note, Overview, Page, Playlist, Shelf, Tab, Target, Track, User};
use player::{Player, Song};

// The look: light or one of the dark palettes, the accent colour, and whether accents are a
// two-colour gradient. Set once a frame from the settings (apply_appearance); read anywhere.
static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Which dark palette (index into DARK).
static DARK_I: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xFF5500);
static ACCENT2: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xFF3377);
static GRADIENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A dark palette: page, menus, and the three levels of text.
struct Palette {
    key: &'static str,
    name: &'static str,
    bg: (u8, u8, u8),
    menu: (u8, u8, u8),
    text: (u8, u8, u8),
    dim: (u8, u8, u8),
    faint: (u8, u8, u8),
}

const DARK: [Palette; 4] = [
    // Near-black with a violet cast (the original look).
    Palette { key: "default", name: "デフォルト", bg: (12, 10, 14), menu: (30, 27, 34), text: (242, 240, 245), dim: (178, 172, 186), faint: (130, 124, 140) },
    Palette { key: "midnight", name: "ミッドナイト", bg: (8, 12, 22), menu: (22, 29, 46), text: (236, 241, 250), dim: (165, 177, 200), faint: (116, 129, 154) },
    Palette { key: "mocha", name: "モカ", bg: (17, 13, 11), menu: (38, 31, 27), text: (247, 241, 235), dim: (192, 178, 166), faint: (142, 128, 116) },
    Palette { key: "amoled", name: "AMOLED", bg: (0, 0, 0), menu: (20, 20, 22), text: (245, 245, 245), dim: (170, 170, 174), faint: (120, 120, 126) },
];

/// The accent colours on offer, the first the original SoundCloud-ish orange.
const ACCENTS: [(&str, u32); 8] = [
    ("orange", 0xFF5500),
    ("pink", 0xFF3D8B),
    ("red", 0xEB3241),
    ("violet", 0x965AFF),
    ("blue", 0x2E7BFF),
    ("cyan", 0x00BCD8),
    ("green", 0x1EC86E),
    ("yellow", 0xFFBE0A),
];

fn rgb(c: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}
fn hex_col(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
/// "#ff5500" or "ff5500" → 0xFF5500.
fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}
/// A second colour that sits well beside `c`: the hue turned a little toward pink/violet.
fn auto_second(c: u32) -> u32 {
    let (r, g, b) = (((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let mut h = if d == 0.0 { 0.0 } else if mx == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    let s = if mx == 0.0 { 0.0 } else { d / mx };
    h = (h - 45.0).rem_euclid(360.0);
    let (s, v) = (s.max(0.55), mx.max(0.85));
    let cc = v * s;
    let x = cc * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match (h / 60.0) as u32 {
        0 => (cc, x, 0.0),
        1 => (x, cc, 0.0),
        2 => (0.0, cc, x),
        3 => (0.0, x, cc),
        4 => (x, 0.0, cc),
        _ => (cc, 0.0, x),
    };
    let m = v - cc;
    let q = |f: f32| ((f + m) * 255.0).round() as u32;
    (q(r1) << 16) | (q(g1) << 8) | q(b1)
}

fn light() -> bool {
    LIGHT.load(std::sync::atomic::Ordering::Relaxed)
}
fn dark() -> &'static Palette {
    &DARK[DARK_I.load(std::sync::atomic::Ordering::Relaxed).min(DARK.len() - 1)]
}
/// The accent colour (was always SoundCloud orange).
fn accent() -> Color32 {
    hex_col(ACCENT.load(std::sync::atomic::Ordering::Relaxed))
}
/// The gradient's other end (the accent itself when gradients are off).
fn accent2() -> Color32 {
    if GRADIENT.load(std::sync::atomic::Ordering::Relaxed) { hex_col(ACCENT2.load(std::sync::atomic::Ordering::Relaxed)) } else { accent() }
}
/// The accent, see-through.
fn accent_a(a: u8) -> Color32 {
    let c = accent();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
fn gradient_on() -> bool {
    GRADIENT.load(std::sync::atomic::Ordering::Relaxed)
}
/// A bar filled with the accent: left to right from the accent to the second colour when
/// gradients are on.
fn accent_bar(p: &egui::Painter, r: Rect, round: u8) {
    if !gradient_on() || r.width() < 1.0 {
        p.rect_filled(r, round, accent());
        return;
    }
    let mut m = egui::Mesh::default();
    let (a, b) = (accent(), accent2());
    m.colored_vertex(r.left_top(), a);
    m.colored_vertex(r.right_top(), b);
    m.colored_vertex(r.right_bottom(), b);
    m.colored_vertex(r.left_bottom(), a);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}
/// A disc filled with the accent, the gradient running corner to corner when on.
fn accent_disc(p: &egui::Painter, c: Pos2, rad: f32) {
    if !gradient_on() {
        p.circle_filled(c, rad, accent());
        return;
    }
    let (a, b) = (accent(), accent2());
    let col = |pt: Pos2| lerp_col(a, b, (((pt.x - c.x) + (pt.y - c.y)) / (4.0 * rad) + 0.5).clamp(0.0, 1.0));
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, col(c));
    let n = 48;
    for i in 0..=n {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        let pt = c + vec2(t.cos(), t.sin()) * rad;
        m.colored_vertex(pt, col(pt));
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    p.add(m);
}

fn bg() -> Color32 {
    if light() { Color32::from_rgb(246, 245, 248) } else { rgb(dark().bg) }
}
fn text() -> Color32 {
    if light() { Color32::from_rgb(22, 20, 26) } else { rgb(dark().text) }
}
fn dim() -> Color32 {
    if light() { Color32::from_rgb(86, 82, 96) } else { rgb(dark().dim) }
}
fn faint() -> Color32 {
    if light() { Color32::from_rgb(128, 122, 138) } else { rgb(dark().faint) }
}
/// A see-through tint of the text colour: hovers, lines, chips.
fn ink(a: u8) -> Color32 {
    if light() { Color32::from_black_alpha(a) } else { Color32::from_white_alpha(a) }
}
/// A veil over pictures toward the page colour (black in dark, white in light).
fn shade(a: u8) -> Color32 {
    if light() { Color32::from_white_alpha(a) } else { Color32::from_black_alpha(a) }
}
fn menu_fill() -> Color32 {
    if light() { Color32::WHITE } else { rgb(dark().menu) }
}

enum Msg {
    /// A soundcloud.com link from a description, resolved (or not: then the browser opens it).
    Link { url: String, got: Result<api::Resolved, String> },
    /// Last session's queue, song and place, fetched again at startup.
    Resume { queue: Vec<Track>, index: usize, pos: f64 },
    /// `users`: the artists matching a new search (`None` when appending a page).
    Results { query: String, page: Page, append: bool, users: Option<Vec<User>> },
    ArtistTracks { user_id: u64, tab: Tab, page: Page },
    /// The next page of an artist's tab.
    ArtistMore { user_id: u64, tab: Tab, page: Page },
    ArtistPlaylists { user_id: u64, list: Vec<Playlist> },
    /// A profile's followers or followings.
    ArtistPeople { user_id: u64, tab: Tab, list: Vec<Card> },
    PlaylistTracks { id: u64, tracks: Vec<Track> },
    Error(String),
    Art { url: String, image: egui::ColorImage },
    /// A cover's colours for the visualizer (by its artwork URL).
    Accent { url: String, colors: (Color32, Color32) },
    Loaded { index: usize, song: Arc<Song>, epoch: u64 },
    Comments { id: u64, list: Vec<Comment>, next: Option<String>, append: bool },
    /// The next song in the queue, loaded ahead while this one plays.
    Prefetched { id: u64, song: Arc<Song> },
    LoadFailed { epoch: u64, err: String },
    /// Signed in (or the saved sign-in checked): the account, or why not.
    SignedIn(Result<User, String>),
    /// A library page's tracks (feed, likes, an open playlist).
    Library { lib: Lib, page: Page, append: bool },
    Home(Vec<Shelf>),
    /// An opened card's tracks (by its title, to drop answers for one since left).
    CardTracks { title: String, tracks: Vec<Track> },
    Overview(Overview),
    LibCards { lib: Lib, cards: Vec<Card> },
    Feed { items: Vec<FeedItem>, next: Option<String>, append: bool },
    Wave { url: String, data: Option<Vec<f32>> },
    Notes(Vec<Note>),
    Followed(std::collections::HashSet<u64>),
    /// The search box's suggestions for what was typed.
    Suggest(String, Vec<Hit>, Vec<String>),
    /// An artist's full profile (header picture and all), for their page.
    ArtistInfo(User),
    /// The ids the account liked and reposted.
    Marks(Vec<u64>, Vec<u64>),
    MyLists(Vec<Playlist>),
    /// A short note at the bottom (an action done, or why not).
    Toast(String),
    /// A newer release (or none), from the update check.
    Update(Option<update::Release>),
    /// The update is started: quit so it can take over.
    UpdateGo,
    UpdateFailed(String),
    Station(Vec<Track>),
    /// Songs like the one with this id, for after the queue.
    Related(u64, Vec<Track>),
    /// Play these, from this one.
    PlayList(Vec<Track>, usize),
}

/// The signed-in pages.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lib {
    Feed,
    Overview,
    Likes,
    Playlists,
    Albums,
    Stations,
    Following,
    History,
    Downloads,
}

const LIB_TABS: [(Lib, &str); 8] = [
    (Lib::Overview, "概要"),
    (Lib::Likes, "いいね"),
    (Lib::Playlists, "プレイリスト"),
    (Lib::Albums, "アルバム"),
    (Lib::Stations, "ステーション"),
    (Lib::Following, "フォロー中"),
    (Lib::History, "履歴"),
    (Lib::Downloads, "ダウンロード"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// 100 px, for list rows and small covers.
    Thumb,
    /// 300 px, for the big round photos.
    Medium,
    Big,
    Blur,
}

/// What Now playing shows on its right.
#[derive(Clone, Copy, PartialEq)]
enum NpTab {
    Next,
    About,
    Comments,
}

#[derive(PartialEq)]
enum View {
    Home,
    Search,
    Queue,
    Library(Lib),
}

struct App {
    api: Arc<Api>,
    player: Option<Player>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    query: String,
    /// Suggestions under the search box: for which text, people/playlists/songs, searches.
    sugg: Option<(String, Vec<Hit>, Vec<String>)>,
    sugg_asked: String,
    sugg_typed: f64,
    sugg_open: bool,
    shown_query: String,
    tracks: Vec<Track>,
    next: Option<String>,
    searching: bool,
    error: Option<String>,
    art: HashMap<String, Option<TextureHandle>>,
    queue: Vec<Track>,
    current: Option<usize>,
    song: Option<Arc<Song>>,
    loading: bool,
    epoch: u64,
    paused: bool,
    volume: f64,
    /// The volume last written to disk.
    volume_saved: f64,
    /// Where the bar's seek line is being dragged to (seeks once let go, as ytm-rs).
    seek_drag: Option<f64>,
    /// A card was opened from its play button: play its first song once its songs come in.
    card_autoplay: bool,
    /// Spatial sound for headphones (saved).
    spatial: bool,
    view: View,
    started: Instant,
    autoplay: bool,
    shot: Option<(String, f64, bool)>,
    np_open: bool,
    /// Now playing's right side (up next / about / comments) shown, or folded away.
    np_side: bool,
    /// SC_NOWPLAYING: open Now playing once the autoplayed song is in.
    autoplay_np: bool,
    pulse: f32,
    /// The visualizer on Now playing: its analysis, which style (saved), and when it last ran.
    viz: viz::Viz,
    viz_style: viz::Style,
    viz_at: f64,
    /// Each cover's colours (by artwork URL), and the ones shown now (easing to the song's).
    accents: HashMap<String, (Color32, Color32)>,
    viz_colors: (Color32, Color32),
    users: Vec<User>,
    /// The artist whose uploads the list shows, and the search results to go back to.
    artist: Option<User>,
    saved: Option<(Vec<Track>, Option<String>)>,
    tab: Tab,
    playlists: Vec<Playlist>,
    /// The playlist open in the Playlists tab.
    playlist: Option<Playlist>,
    /// The artist Back left, for Forward.
    forward: Option<User>,
    /// Play the artist's first song once their page is in (Top result's play button).
    play_when_loaded: bool,
    shuffle: bool,
    /// 0 off, 1 the whole queue, 2 this song.
    repeat: u8,
    /// The artist row's scroll: where it is, how far it goes, where an arrow sends it.
    car_x: f32,
    car_max: f32,
    car_to: Option<f32>,
    /// The next song, already loading (or loaded), by track id.
    prefetch: Option<(u64, Arc<Song>)>,
    /// The track id being prefetched, so it isn't asked for twice.
    prefetching: Option<u64>,
    np_tab: NpTab,
    /// The comments shown: whose (track id), them, the next page; and whether loading.
    comments: Option<(u64, Vec<Comment>, Option<String>)>,
    comments_loading: bool,
    /// Your own background image / GIF and its settings (from Tapehouse).
    bg: background::Background,
    /// Settings › theme: 0 match the device, 1 light, 2 dark.
    theme: usize,
    /// Which dark palette (DARK), the accent colour, and the gradient's second colour
    /// (None: picked to suit the accent).
    dark_i: usize,
    accent_v: u32,
    accent2_v: Option<u32>,
    gradient: bool,
    /// What's typed in the colour-code boxes.
    accent_edit: String,
    accent2_edit: String,
    lang: i18n::Lang,
    settings_open: bool,
    update: Option<update::Release>,
    update_open: bool,
    updating: bool,
    update_checked: Option<Instant>,
    /// The signed-in account.
    me: Option<User>,
    /// The sign-in window is open (or the saved sign-in is being checked).
    signing_in: bool,
    account_menu: bool,
    /// Notifications, whether the bell's panel is open, and the newest one seen (saved).
    notes: Vec<Note>,
    notes_open: bool,
    /// The song menu open (its song, and where its ⋮ is), whether its playlists show, when it opened.
    menu: Option<(Track, Pos2)>,
    menu_lists: bool,
    /// The library's Downloads tab.
    downloads: Vec<download::Entry>,
    /// The background's artwork now, the one fading out, and when the fade began.
    bg_shown: Option<TextureHandle>,
    bg_prev: Option<TextureHandle>,
    bg_fade: f64,
    menu_opened: f64,
    liked: std::collections::HashSet<u64>,
    reposted: std::collections::HashSet<u64>,
    marks_loaded: bool,
    /// Now playing's ⋯ menu open (and when it opened), its sleep timer choices out, and
    /// how much of the window buttons' notch its buttons take.
    np_menu: bool,
    np_menu_at: f64,
    sleep_sub: bool,
    np_notch_w: f32,
    /// Full screen (now playing alone over the whole screen, as ytm-rs's), when the pointer
    /// last moved, and the volume before muting from the cover.
    fullscreen: bool,
    /// The window's place before full screen, to go back to; the native window, to find its monitor.
    hwnd: isize,
    /// The media keys and the OS's media overlay (made once the window is there).
    media: Option<media::Media>,
    /// Discord Rich Presence, while it's on (settings), and "hide while paused".
    discord: Option<discord::Presence>,
    discord_on: bool,
    discord_hide_paused: bool,
    /// The mini player: on, its look (false: wide bar, true: square cover), kept on top,
    /// and the big window's place to go back to (and whether it was maximized).
    mini: bool,
    mini_square: bool,
    /// Playback speed (index into SPEEDS), equalizer preset, crossfade (index into XFADES).
    speed_i: usize,
    eq_i: usize,
    xfade_i: usize,
    /// When the queue runs out, carry on with songs like the last one.
    related_on: bool,
    /// The comments' pictures under now playing's waveform.
    wave_comments: bool,
    /// Now playing's waveform seek bar (off: as before).
    wave_on: bool,
    /// The song related songs were last fetched for.
    related_for: Option<u64>,
    /// The next start fades in over this many seconds (a crossfade).
    fade_next: Option<f64>,
    mini_pin: bool,
    mini_back: Option<(Rect, bool)>,
    media_tried: bool,
    /// The sidebar folded to a rail of icons (ytm-rs's ☰), kept for the next launch.
    side_rail: bool,
    /// The open profile's followers or followings (its tabs).
    artist_people: Vec<Card>,
    /// The suggestion picked with ↑↓ (0 is "search for what's typed"), how many rows there
    /// were last frame, and Enter pressed on it.
    sugg_sel: Option<usize>,
    sugg_rows: usize,
    sugg_enter: bool,
    /// The bell is out beside the account (it shows while the pointer's on the account).
    bell_out: bool,
    /// Where to start a song begun from its waveform: (its id, seconds in).
    seek_on_start: Option<(u64, f64)>,
    cover_still: f64,
    muted_from: f64,
    /// The sleep timer: pause at a time, or when this song ends.
    sleep: Option<SleepAt>,
    /// The next song to start paused (the sleep timer stopped at a song's end).
    start_paused: bool,
    /// Last saved: (song id, whole seconds, paused), so it's written only when that changes.
    resume_saved: (u64, u64, bool),
    resume_started: bool,
    /// Restored paused at startup: put in the account's history once it's actually played.
    record_later: Option<Track>,
    /// Who the account follows (fetched when an artist page first opens).
    followed: Option<std::collections::HashSet<u64>>,
    followed_asked: bool,
    my_lists: Option<Vec<Playlist>>,
    toast: Option<(String, Instant)>,
    /// When the notifications, overview and feed were last fetched (asked again only after a while).
    notes_at: Option<Instant>,
    overview_at: Option<Instant>,
    feed_at: Option<Instant>,
    feed_next: Option<String>,
    /// Signed in just now with the button (not restored): Home is asked again, signed in.
    fresh_login: bool,
    notes_seen: String,
    notes_prev_seen: String,
    /// The library page shown: its tracks, next page, whether loading.
    lib_tracks: Vec<Track>,
    lib_next: Option<String>,
    lib_loading: bool,
    lib_cards: Vec<Card>,
    overview: Option<Overview>,
    feed: Vec<FeedItem>,
    feed_reposts: bool,
    waves: HashMap<String, Option<Vec<f32>>>,
    card_loading: bool,
    /// The home page's rows, whether they're loading, and each row's carousel scroll
    /// (where it is, how far it goes, where an arrow sends it).
    home: Vec<Shelf>,
    home_loading: bool,
    home_car: HashMap<String, (f32, f32, Option<f32>)>,
    /// A home playlist opened, and its tracks.
    home_open: Option<Card>,
    home_tracks: Vec<Track>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        setup_style(&cc.egui_ctx);
        load_mark(&cc.egui_ctx);

        let (tx, rx) = unbounded();
        let player = Player::new().map_err(|e| eprintln!("audio: {e}")).ok();
        let query = std::env::var("SC_QUERY").unwrap_or_default();
        let shot = std::env::var("SC_SHOT").ok().map(|p| (p, std::env::var("SC_SHOT_DELAY").ok().and_then(|d| d.parse().ok()).unwrap_or(8.0), false));
        let api = Arc::new(Api::new().expect("http client"));
        emoji::load(api.http.clone());
        let mut app = Self {
            api,
            player,
            tx,
            rx,
            query: query.clone(),
            sugg: None,
            sugg_asked: String::new(),
            sugg_typed: 0.0,
            sugg_open: std::env::var_os("SC_SUGGEST").is_some(),
            shown_query: String::new(),
            tracks: Vec::new(),
            next: None,
            searching: false,
            error: None,
            art: HashMap::new(),
            queue: Vec::new(),
            current: None,
            song: None,
            loading: false,
            epoch: 0,
            paused: false,
            volume: std::fs::read_to_string(volume_path()).ok().and_then(|v| v.trim().parse::<f64>().ok()).map_or(0.8, |v| v.clamp(0.0, 1.0)),
            volume_saved: -1.0,
            seek_drag: None,
            card_autoplay: false,
            view: View::Search,
            started: Instant::now(),
            autoplay: std::env::var("SC_AUTOPLAY").is_ok(),
            shot,
            np_open: false,
            np_side: true,
            autoplay_np: std::env::var("SC_NOWPLAYING").is_ok(),
            pulse: 0.0,
            viz: viz::Viz::default(),
            viz_style: std::env::var("SC_VIZ").ok().or_else(|| std::fs::read_to_string(viz_path()).ok()).map_or(viz::Style::Off, |k| viz::Style::from_key(&k)),
            viz_at: 0.0,
            accents: HashMap::new(),
            viz_colors: (accent(), Color32::WHITE),
            users: Vec::new(),
            artist: None,
            saved: None,
            tab: match std::env::var("SC_TAB").as_deref() {
                Ok("tracks") => Tab::Tracks,
                Ok("reposts") => Tab::Reposts,
                Ok("playlists") => Tab::Playlists,
                Ok("followers") => Tab::Followers,
                Ok("following") => Tab::Following,
                _ => Tab::Top,
            },
            playlists: Vec::new(),
            playlist: None,
            forward: None,
            play_when_loaded: false,
            shuffle: false,
            repeat: 0,
            car_x: 0.0,
            car_max: 0.0,
            car_to: None,
            prefetch: None,
            prefetching: None,
            np_tab: match std::env::var("SC_NPTAB").as_deref() {
                Ok("about") => NpTab::About,
                Ok("comments") => NpTab::Comments,
                _ => NpTab::Next,
            },
            comments: None,
            comments_loading: false,
            me: None,
            signing_in: false,
            account_menu: false,
            notes: Vec::new(),
            spatial: std::fs::read_to_string(spatial_path()).is_ok_and(|s| s.trim() == "on"),
            theme: prefs_get("theme").and_then(|v| ["system", "light", "dark"].iter().position(|x| *x == v)).unwrap_or(0),
            dark_i: prefs_get("dark").and_then(|v| DARK.iter().position(|d| d.key == v)).unwrap_or(0),
            accent_v: prefs_get("accent").and_then(|v| ACCENTS.iter().find(|a| a.0 == v).map(|a| a.1).or_else(|| parse_hex(&v))).unwrap_or(ACCENTS[0].1),
            accent2_v: prefs_get("accent2").and_then(|v| parse_hex(&v)),
            gradient: prefs_get("gradient").is_some_and(|v| v == "on"),
            accent_edit: String::new(),
            accent2_edit: String::new(),
            lang: i18n::Lang::from_code(&prefs_get("lang").unwrap_or_default()),
            settings_open: false,
            update: None,
            update_open: false,
            updating: false,
            update_checked: None,
            notes_open: false,
            menu: None,
            menu_lists: false,
            downloads: Vec::new(),
            bg_shown: None,
            bg_prev: None,
            bg_fade: 0.0,
            menu_opened: 0.0,
            liked: Default::default(),
            reposted: Default::default(),
            marks_loaded: false,
            np_menu: false,
            np_menu_at: 0.0,
            sleep_sub: false,
            np_notch_w: 0.0,
            fullscreen: std::env::var("SC_FULLSCREEN").is_ok(),
            hwnd: 0,
            media: None,
            discord: None,
            discord_on: prefs_get("discord").is_none_or(|v| v != "off"),
            discord_hide_paused: prefs_get("discord_hide_paused").is_some_and(|v| v == "on"),
            mini: false,
            mini_square: prefs_get("mini").is_some_and(|v| v == "square"),
            speed_i: prefs_get("speed").and_then(|v| v.parse().ok()).filter(|i| *i < SPEEDS.len()).unwrap_or(1),
            eq_i: prefs_get("eq").and_then(|v| v.parse().ok()).filter(|i| *i < player::EQ_PRESETS.len()).unwrap_or(0),
            xfade_i: prefs_get("xfade").and_then(|v| v.parse().ok()).filter(|i| *i < XFADES.len()).unwrap_or(0),
            related_on: prefs_get("autoplay").is_none_or(|v| v == "on"),
            wave_on: prefs_get("wave").is_some_and(|v| v == "on"),
            wave_comments: prefs_get("wave_comments").is_none_or(|v| v == "on"),
            related_for: None,
            fade_next: None,
            mini_pin: true,
            mini_back: None,
            media_tried: false,
            seek_on_start: None,
            bell_out: false,
            sugg_sel: None,
            sugg_rows: 0,
            sugg_enter: false,
            artist_people: Vec::new(),
            side_rail: std::fs::read_to_string(login::token_path().with_file_name("sidebar.txt")).is_ok_and(|v| v.trim() == "rail") || std::env::var("SC_RAIL").is_ok(),
            cover_still: 0.0,
            muted_from: 0.0,
            sleep: None,
            start_paused: false,
            resume_saved: (0, 0, false),
            resume_started: false,
            record_later: None,
            followed: None,
            followed_asked: false,
            my_lists: None,
            toast: None,
            notes_at: None,
            overview_at: None,
            feed_at: None,
            feed_next: None,
            fresh_login: false,
            notes_seen: std::fs::read_to_string(notes_seen_path()).unwrap_or_default().trim().to_string(),
            notes_prev_seen: String::new(),
            lib_tracks: Vec::new(),
            lib_next: None,
            lib_loading: false,
            lib_cards: Vec::new(),
            overview: None,
            feed: Vec::new(),
            feed_reposts: true,
            waves: HashMap::new(),
            card_loading: false,
            home: Vec::new(),
            home_loading: false,
            home_car: HashMap::new(),
            home_open: None,
            home_tracks: Vec::new(),
            bg: { let mut b = background::Background::load(); b.open = std::env::var("SC_BGOPEN").is_ok(); b },
        };
        if !query.is_empty() {
            app.search(&cc.egui_ctx, query, None);
        }
        // Home first, as on soundcloud.com (unless a dev hook asked for a search).
        if std::env::var("SC_QUERY").is_err() {
            app.view = View::Home;
        }
        app.load_home(&cc.egui_ctx);
        app.restore_sign_in(&cc.egui_ctx);
        // Earlier downloads into the new folder, off the UI thread.
        std::thread::spawn(download::move_old);
        app
    }

    fn search(&mut self, ctx: &egui::Context, query: String, more: Option<String>) {
        if query.trim().is_empty() {
            return;
        }
        self.searching = true;
        self.error = None;
        self.view = View::Search;
        if more.is_none() {
            self.artist = None;
            self.saved = None;
        }
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let append = more.is_some();
            let (res, users) = match more {
                Some(url) => (api.page(&url), None),
                None => {
                    // Artists alongside: a failure there still shows the songs.
                    let users = std::thread::scope(|sc| {
                        let u = sc.spawn(|| api.search_users(&query).unwrap_or_default());
                        let res = api.search(&query);
                        (res, u.join().unwrap_or_default())
                    });
                    (users.0, Some(users.1))
                }
            };
            let _ = tx.send(match res {
                Ok(page) => Msg::Results { query, page, append, users },
                Err(e) => Msg::Error(tlf(tl("検索できませんでした: {}"), &[&e])),
            });
            ctx.request_repaint();
        });
    }

    fn open_artist(&mut self, ctx: &egui::Context, user: User) {
        if self.artist.is_none() {
            self.saved = Some((self.tracks.clone(), self.next.clone()));
        }
        self.view = View::Search;
        // The rest of them (banner, bio, links, counts), asked every time.
        if user.id != 0 {
            let (api, tx, ctx2, id) = (self.api.clone(), self.tx.clone(), ctx.clone(), user.id);
            std::thread::spawn(move || {
                if let Ok(u) = api.user(id) {
                    let _ = tx.send(Msg::ArtistInfo(u));
                    ctx2.request_repaint();
                }
            });
        }
        // Who's followed may have changed on the site: asked again for this page.
        self.followed_asked = false;
        self.artist = Some(user);
        self.playlists.clear();
        let tab = self.tab;
        self.load_tab(ctx, tab);
    }

    /// Switches the artist page to a tab and loads what it lists.
    fn load_tab(&mut self, ctx: &egui::Context, tab: Tab) {
        let Some(id) = self.artist.as_ref().map(|a| a.id) else { return };
        self.tab = tab;
        self.playlist = None;
        self.artist_people.clear();
        if tab == Tab::About {
            self.searching = false;
            return;
        }
        self.tracks.clear();
        self.next = None;
        self.searching = true;
        self.error = None;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let msg = if tab == Tab::Playlists {
                api.user_playlists(id).map(|list| Msg::ArtistPlaylists { user_id: id, list })
            } else if tab == Tab::Followers {
                api.followers(id, 200).map(|list| Msg::ArtistPeople { user_id: id, tab, list })
            } else if tab == Tab::Following {
                api.following(id, 200).map(|list| Msg::ArtistPeople { user_id: id, tab, list })
            } else {
                api.user_tab(id, tab).map(|page| Msg::ArtistTracks { user_id: id, tab, page })
            };
            let _ = tx.send(msg.unwrap_or_else(|e| Msg::Error(tlf(tl("読み込めませんでした: {}"), &[&e]))));
            ctx.request_repaint();
        });
    }

    fn open_playlist(&mut self, ctx: &egui::Context, pl: Playlist) {
        self.searching = true;
        self.tracks.clear();
        self.next = None;
        let (api, tx, ctx, id) = (self.api.clone(), self.tx.clone(), ctx.clone(), pl.id);
        self.playlist = Some(pl);
        std::thread::spawn(move || {
            let _ = tx.send(match api.playlist_tracks(id) {
                Ok(tracks) => Msg::PlaylistTracks { id, tracks },
                Err(e) => Msg::Error(tlf(tl("プレイリストを読み込めませんでした: {}"), &[&e])),
            });
            ctx.request_repaint();
        });
    }

    fn close_artist(&mut self) {
        self.artist = None;
        if let Some((tracks, next)) = self.saved.take() {
            self.tracks = tracks;
            self.next = next;
        }
        self.searching = false;
    }

    fn art(&mut self, ctx: &egui::Context, url: &Option<String>) -> Option<TextureHandle> {
        self.image(ctx, url.as_deref()?, Kind::Thumb)
    }

    /// A sharper one, for photos drawn large (the small one until it's in).
    fn art_m(&mut self, ctx: &egui::Context, url: &Option<String>) -> Option<TextureHandle> {
        self.image(ctx, url.as_deref()?, Kind::Medium).or_else(|| self.art(ctx, url))
    }

    /// A track's artwork as a list thumbnail, a large cover, or the blurred background.
    fn image(&mut self, ctx: &egui::Context, url: &str, kind: Kind) -> Option<TextureHandle> {
        let key = format!("{kind:?}:{url}");
        if let Some(t) = self.art.get(&key) {
            return t.clone();
        }
        self.art.insert(key.clone(), None);
        let fetch = match kind {
            Kind::Big => url.replace("-t300x300.", "-t500x500.").replace("-large.", "-t500x500."),
            Kind::Thumb => url.replace("-t300x300.", "-large."),
            Kind::Medium | Kind::Blur => url.to_string(),
        };
        let (http, tx, ctx): (reqwest::blocking::Client, _, _) = (self.api.http.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            // Kept on disk by URL, so a cover seen once comes back at once.
            let path = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                fetch.hash(&mut h);
                cache_root().join("art").join(format!("{:016x}", h.finish()))
            };
            let bytes = match std::fs::read(&path) {
                Ok(b) => b,
                Err(_) => {
                    let Ok(b) = http.get(&fetch).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()) else { return };
                    let _ = std::fs::create_dir_all(path.parent().unwrap());
                    let _ = std::fs::write(&path, &b);
                    b.to_vec()
                }
            };
            let Ok(img) = image::load_from_memory(&bytes) else { return };
            let img = match kind {
                Kind::Thumb => img.thumbnail(160, 160).to_rgba8(),
                Kind::Medium => img.thumbnail(320, 320).to_rgba8(),
                Kind::Big => img.to_rgba8(),
                // Small and soft: the texture's own filtering smooths it out when stretched.
                Kind::Blur => {
                    let small = img.thumbnail(48, 48).to_rgba8();
                    let colors = viz::palette(small.pixels().map(|p| p.0));
                    let _ = tx.send(Msg::Accent { url: key.trim_start_matches("Blur:").to_string(), colors });
                    let mut b = image::imageops::blur(&img.thumbnail(48, 48).to_rgba8(), 3.5);
                    // Livelier than the cover: more saturated and a little brighter.
                    for px in b.pixels_mut() {
                        let [r, g, bl, _] = px.0.map(|c| c as f32);
                        let grey = 0.3 * r + 0.59 * g + 0.11 * bl;
                        for (i, c) in [r, g, bl].into_iter().enumerate() {
                            px.0[i] = ((grey + (c - grey) * 1.7) * 1.2).clamp(0.0, 255.0) as u8;
                        }
                    }
                    b
                }
            };
            let image = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
            let _ = tx.send(Msg::Art { url: key, image });
            ctx.request_repaint();
        });
        None
    }

    /// The blurred artwork filling the window, drifting slowly and swelling with the music.
    /// The song's cover, blurred, turned and drifting, over `screen`, with a `shade` of black on top.
    fn paint_art_bg(&self, p: &egui::Painter, screen: Rect, now: f64, shade: u8) {
        p.rect_filled(screen, 0, bg());
        let Some(tex) = self.bg_shown.clone() else { return };
        let fade = (((now - self.bg_fade) / 1.2) as f32).clamp(0.0, 1.0);
        let fade = fade * fade * (3.0 - 2.0 * fade);
        let t = now as f32;
        // Big enough that the turned, drifting square always covers the corners: its
        // inscribed circle has to reach past the window's half-diagonal plus the drift.
        let side = screen.size().length() * (1.35 + self.pulse * 0.2);
        let layers = [(0.0f32, 1.0f32), (2.1, 0.55)];
        let mut sets = vec![];
        if let Some(prev) = self.bg_prev.clone() {
            sets.push((prev, 1.0f32));
        }
        sets.push((tex, fade));
        for (tex, over) in sets {
            for (k, (phase, alpha)) in layers.into_iter().enumerate() {
                let a = t * 0.045 + phase;
                let c = screen.center() + vec2(a.cos() * screen.width() * 0.12, (a * 1.3).sin() * screen.height() * 0.12);
                let r = Rect::from_center_size(c, Vec2::splat(side * (1.0 + k as f32 * 0.25)));
                let mut mesh = egui::Mesh::with_texture(tex.id());
                // The second layer is see-through; the first is solid so the old song is covered once faded in.
                let al = if k == 0 { over } else { alpha * over };
                mesh.add_rect_with_uv(r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha((al * 255.0) as u8));
                mesh.rotate(egui::emath::Rot2::from_angle(a * 0.6 + phase), c);
                p.add(mesh);
            }
        }
        p.rect_filled(screen, 0, crate::shade(shade));
    }

    /// Now playing's sheet: its own backdrop (moving with it), so the page under it doesn't show.
    fn paint_np_backdrop(&mut self, ui: &egui::Ui, sheet: Rect) {
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let p = ui.painter().clone();
        let moved = screen.translate(vec2(0.0, sheet.top() - screen.top()));
        if self.bg.active() {
            p.rect_filled(moved, 0, bg());
            self.bg.paint(&ctx, &p, moved);
            return;
        }
        self.paint_art_bg(&p, moved, ctx.input(|i| i.time), 80);
    }

    fn background(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(screen, 0, bg());
        if self.bg.paint(ctx, &p, screen) {
            return;
        }
        let url = self.current.and_then(|i| self.queue.get(i)).and_then(|t| t.artwork.clone());
        let now = ctx.input(|i| i.time);
        let tex = url.and_then(|u| self.image(ctx, &u, Kind::Blur));
        // A new song's colours fade in over the last one's rather than cutting.
        if tex.as_ref().map(|t| t.id()) != self.bg_shown.as_ref().map(|t| t.id()) && tex.is_some() {
            self.bg_prev = self.bg_shown.take();
            self.bg_shown = tex.clone();
            self.bg_fade = now;
        }
        if self.bg_shown.is_none() { return; }
        let fade = (((now - self.bg_fade) / 1.2) as f32).clamp(0.0, 1.0);
        let fade = fade * fade * (3.0 - 2.0 * fade);
        if fade >= 1.0 {
            self.bg_prev = None;
        } else {
            ctx.request_repaint();
        }
        let level = self.song.as_ref().filter(|_| !self.paused).map_or(0.0, |s| s.level());
        self.pulse += (level - self.pulse) * 0.15;
        // Darker over the lists, for reading (Now playing paints its own, lighter).
        self.paint_art_bg(&p, screen, now, 165);
        if self.song.is_some() && !self.paused {
            // ~30 fps is plenty for the glow; hidden or in the background, only the clock moves.
            let (min, focused) = ctx.input(|i| (i.viewport().minimized.unwrap_or(false), i.viewport().focused.unwrap_or(true)));
            let ms = if min { 1000 } else if focused { 33 } else { 100 };
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        }
    }

    /// Fetches last session's queue again (in the background) to pick up where it stopped.
    fn start_resume(&self, ctx: &egui::Context) {
        let Ok(text) = std::fs::read_to_string(resume_path()) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        let ids: Vec<u64> = v["queue"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).collect()).unwrap_or_default();
        let (Some(id), pos) = (v["id"].as_u64(), v["pos"].as_f64().unwrap_or(0.0)) else { return };
        if ids.is_empty() {
            return;
        }
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Ok(queue) = api.tracks_by_ids(&ids) else { return };
            // By id: a song that's gone shifts the others.
            let Some(index) = queue.iter().position(|t| t.id == id) else { return };
            let _ = tx.send(Msg::Resume { queue, index, pos });
            ctx.request_repaint();
        });
    }

    /// Writes the queue, the song and where it is, when any of that changed.
    fn save_resume(&mut self) {
        let (Some(i), Some(song)) = (self.current, &self.song) else { return };
        let Some(t) = self.queue.get(i) else { return };
        let pos = song.position();
        let key = (t.id, pos as u64, self.paused);
        if key == self.resume_saved {
            return;
        }
        self.resume_saved = key;
        // Up to 200 songs around it (50 behind) is plenty to carry on with.
        let from = i.saturating_sub(50);
        let ids: Vec<u64> = self.queue.iter().skip(from).take(200).map(|t| t.id).collect();
        let v = serde_json::json!({ "queue": ids, "id": t.id, "pos": pos });
        let _ = std::fs::write(resume_path(), v.to_string());
    }

    fn play(&mut self, ctx: &egui::Context, index: usize) {
        if std::env::var("SC_TIMING").is_ok() {
            eprintln!("play #{index} at {:.1}s", self.started.elapsed().as_secs_f64());
        }
        let Some(track) = self.queue.get(index).cloned() else { return };
        if let Some(old) = self.song.take() {
            old.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(p) = &self.player {
            p.stop();
        }
        self.current = Some(index);
        self.paused = false;
        self.fade_next = None;
        self.epoch += 1;
        // Loaded ahead: start it now, no waiting.
        if let Some((_, song)) = self.prefetch.take_if(|(id, _)| *id == track.id) {
            let _ = self.tx.send(Msg::Loaded { index, song, epoch: self.epoch });
            ctx.request_repaint();
            self.loading = true;
            return;
        }
        if let Some((_, old)) = self.prefetch.take() {
            old.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.prefetching = None;
        self.loading = true;
        let (api, tx, ctx, epoch) = (self.api.clone(), self.tx.clone(), ctx.clone(), self.epoch);
        std::thread::spawn(move || {
            let _ = tx.send(match player::load(api, &track) {
                Ok(song) => Msg::Loaded { index, song, epoch },
                Err(e) => Msg::LoadFailed { epoch, err: tlf(tl("「{}」を再生できません: {}"), &[&track.title, &e]) },
            });
            ctx.request_repaint();
        });
    }

    fn play_from_list(&mut self, ctx: &egui::Context, index: usize) {
        self.queue = self.tracks.clone();
        if self.shuffle {
            // The chosen song first, the rest after it in random order.
            let picked = self.queue.remove(index);
            shuffle_vec(&mut self.queue);
            self.queue.insert(0, picked);
            self.play(ctx, 0);
        } else {
            self.play(ctx, index);
        }
    }

    fn skip(&mut self, ctx: &egui::Context, by: isize) {
        if let Some(i) = self.current {
            let n = i as isize + by;
            if n >= 0 && (n as usize) < self.queue.len() {
                self.play(ctx, n as usize);
            }
        }
    }

    fn toggle_pause(&mut self) {
        if self.song.is_none() {
            return;
        }
        self.paused = !self.paused;
        if let Some(p) = &self.player {
            p.set_paused(self.paused);
        }
        if !self.paused {
            if let (Some(t), Some(me)) = (self.record_later.take(), self.me.as_ref().map(|u| u.id)) {
                let api = self.api.clone();
                std::thread::spawn(move || {
                    let _ = api.record_play(&t, me);
                });
            }
        }
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Resume { queue, index, pos } => {
                    // Only if nothing's been started meanwhile.
                    if self.current.is_none() && !self.loading {
                        self.seek_on_start = Some((queue[index].id, pos));
                        self.queue = queue;
                        self.start_paused = true;
                        self.play(ctx, index);
                    }
                }
                Msg::ArtistPeople { user_id, tab, list } => {
                    if self.artist.as_ref().is_some_and(|a| a.id == user_id) && self.tab == tab {
                        self.artist_people = list;
                        self.searching = false;
                    }
                }
                Msg::ArtistPlaylists { user_id, list } => {
                    if self.artist.as_ref().is_some_and(|a| a.id == user_id) && self.tab == Tab::Playlists {
                        self.searching = false;
                        self.playlists = list;
                        if std::env::var("SC_OPEN_PLAYLIST").is_ok() {
                            if let Some(first) = self.playlists.first().cloned() {
                                self.open_playlist(ctx, first);
                            }
                        }
                    }
                }
                Msg::PlaylistTracks { id, tracks } => {
                    if self.playlist.as_ref().is_some_and(|p| p.id == id) {
                        self.searching = false;
                        self.tracks = tracks;
                    }
                }
                Msg::ArtistTracks { user_id, tab, page } => {
                    if self.artist.as_ref().is_some_and(|a| a.id == user_id) && self.tab == tab {
                        self.searching = false;
                        self.tracks = page.tracks;
                        self.next = page.next;
                        if std::mem::take(&mut self.play_when_loaded) {
                            if let Some(i) = self.tracks.iter().position(|t| t.transcoding.is_some()) {
                                self.play_from_list(ctx, i);
                            }
                        }
                    }
                }
                Msg::ArtistMore { user_id, tab, page } => {
                    if self.artist.as_ref().is_some_and(|a| a.id == user_id) && self.tab == tab {
                        self.searching = false;
                        self.tracks.extend(page.tracks);
                        self.next = page.next;
                    }
                }
                Msg::Results { query, page, append, users } => {
                    if std::env::var("SC_TIMING").is_ok() {
                        eprintln!("results: {:.2}s after start", self.started.elapsed().as_secs_f64());
                    }
                    self.searching = false;
                    if let Some(u) = users {
                        self.users = u;
                        // Dev hook: SC_ARTIST=1 opens the first artist found.
                        if std::env::var_os("SC_ARTIST").is_some() && self.artist.is_none() {
                            if let Some(u) = self.users.first().cloned() {
                                self.open_artist(ctx, u);
                            }
                        }
                    }
                    if append {
                        self.tracks.extend(page.tracks);
                    } else {
                        self.tracks = page.tracks;
                        self.shown_query = query;
                    }
                    self.next = page.next;
                    // Dev hook: SC_OPEN_ARTIST=1 opens the first artist found (after the
                    // results are in, which it saves to go back to).
                    if !append && std::env::var("SC_OPEN_ARTIST").is_ok() && self.artist.is_none() {
                        if let Some(first) = self.users.first().cloned() {
                            self.open_artist(ctx, first);
                        }
                    }
                    if self.autoplay {
                        self.autoplay = false;
                        if let Some(i) = self.tracks.iter().position(|t| !t.snipped && t.transcoding.is_some()) {
                            self.play_from_list(ctx, i);
                        }
                    }
                }
                Msg::SignedIn(r) => {
                    self.signing_in = false;
                    match r {
                        Ok(u) => {
                            self.error = None;
                            self.me = Some(u);
                            if std::mem::take(&mut self.fresh_login) {
                                self.home_open = None;
                                self.load_home(ctx);
                            }
                            self.load_notes(ctx);
                            // Dev hook: SC_LIB=feed|overview|likes|playlists|albums|stations|following|history.
                            if let Ok(v) = std::env::var("SC_LIB") {
                                let lib = match v.as_str() {
                                    "feed" => Lib::Feed,
                                    "likes" => Lib::Likes,
                                    "playlists" => Lib::Playlists,
                                    "albums" => Lib::Albums,
                                    "stations" => Lib::Stations,
                                    "following" => Lib::Following,
                                    "history" => Lib::History,
                                    "downloads" => Lib::Downloads,
                                    _ => Lib::Overview,
                                };
                                self.open_library(ctx, lib);
                            }
                        }
                        Err(e) => {
                            self.me = None;
                            if !e.is_empty() {
                                self.error = Some(e);
                            }
                        }
                    }
                }
                Msg::Library { lib, page, append } => {
                    if self.view == View::Library(lib) {
                        self.lib_loading = false;
                        if append {
                            self.lib_tracks.extend(page.tracks);
                        } else {
                            self.lib_tracks = page.tracks;
                            // Dev hook: SC_MENU opens the first song's menu.
                            if std::env::var_os("SC_MENU").is_some() {
                                if let Some(t) = self.lib_tracks.first().cloned() {
                                    self.menu = Some((t, pos2(1230.0, 230.0)));
                                    self.load_marks(ctx);
                                }
                            }
                        }
                        self.lib_next = page.next;
                    }
                }
                Msg::Home(rows) => {
                    self.home_loading = false;
                    self.home = rows;
                    // Dev hook: SC_HOME_OPEN=row,item opens one.
                    if let Some(v) = std::env::var("SC_HOME_OPEN").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))) {
                        if let Some(it) = self.home.get(v.0).and_then(|r| r.items.get(v.1)).cloned() {
                            self.open_card(ctx, it);
                        }
                    }
                }
                Msg::CardTracks { title, tracks } => {
                    if self.home_open.as_ref().is_some_and(|h| h.title == title) {
                        self.card_loading = false;
                        self.home_tracks = tracks;
                        if std::mem::take(&mut self.card_autoplay) && !self.home_tracks.is_empty() {
                            self.queue = self.home_tracks.clone();
                            self.play(ctx, 0);
                        }
                    }
                }
                Msg::Overview(ov) => {
                    if self.view == View::Library(Lib::Overview) {
                        self.lib_loading = false;
                    }
                    self.overview = Some(ov);
                }
                Msg::LibCards { lib, cards } => {
                    if self.view == View::Library(lib) {
                        self.lib_loading = false;
                        self.lib_cards = cards;
                    }
                }
                Msg::Feed { items, next, append } => {
                    if self.view == View::Library(Lib::Feed) {
                        self.lib_loading = false;
                        if append {
                            self.feed.extend(items);
                        } else {
                            self.feed = items;
                        }
                        self.feed_next = next.clone();
                        self.lib_next = next;
                    }
                }
                Msg::Marks(l, rp) => {
                    self.liked = l.into_iter().collect();
                    self.reposted = rp.into_iter().collect();
                }
                Msg::MyLists(v) => self.my_lists = Some(v),
                Msg::Update(mut r) => {
                    // Dev hook: SC_UPDATE_DEMO=<CHANGELOG.md> shows its sections as the notes, dialog open.
                    if let (Some(r), Some(path)) = (r.as_mut(), std::env::var_os("SC_UPDATE_DEMO")) {
                        let log = std::fs::read_to_string(path).unwrap_or_default();
                        r.notes = log.split("\n## v").skip(1).map(|sec| {
                            let (v, body) = sec.split_once('\n').unwrap_or((sec, ""));
                            (v.trim().to_string(), body.to_string())
                        }).collect();
                        self.update_open = true;
                    }
                    self.update = r;
                }
                Msg::UpdateGo => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Msg::UpdateFailed(e) => {
                    self.updating = false;
                    self.toast = Some((tlf(tl("アップデートできませんでした: {}"), &[&e]), Instant::now()));
                }
                Msg::Toast(t) => {
                    // A download done: the Downloads tab, if it's up, shows it at once.
                    if t.starts_with(tl("ダウンロードしました")) {
                        self.downloads = download::all();
                    }
                    self.toast = Some((t, Instant::now()));
                }
                Msg::PlayList(v, at) => {
                    self.toast = None;
                    self.queue = v;
                    self.play(ctx, at);
                }
                Msg::Related(id, v) => {
                    if self.current.and_then(|i| self.queue.get(i)).is_some_and(|t| t.id == id) {
                        let have: std::collections::HashSet<u64> = self.queue.iter().map(|t| t.id).collect();
                        let add: Vec<Track> = v.into_iter().filter(|t| !have.contains(&t.id)).take(30).collect();
                        if !add.is_empty() {
                            self.queue.extend(add);
                            self.toast = Some((tl("似た曲をキューに追加しました").into(), Instant::now()));
                        }
                    }
                }
                Msg::Station(v) => {
                    self.queue = v;
                    self.play(ctx, 0);
                    self.toast = Some((tl("ステーションを再生しています").into(), Instant::now()));
                }
                Msg::ArtistInfo(u) => {
                    if let Some(a) = self.artist.as_mut().filter(|a| a.id == u.id) {
                        *a = u;
                    }
                }
                Msg::Suggest(q, hits, qs) => {
                    self.sugg = Some((q, hits, qs));
                }
                Msg::Followed(f) => {
                    self.followed = Some(f);
                }
                Msg::Notes(n) => {
                    self.notes = n;
                    // Dev hook: SC_NOTES opens the bell's panel.
                    if std::env::var_os("SC_NOTES").is_some() {
                        self.notes_open = true;
                    }
                    if self.notes_open {
                        self.mark_notes_seen();
                    }
                }
                Msg::Wave { url, data } => {
                    self.waves.insert(url, data);
                }
                Msg::Error(e) => {
                    self.lib_loading = false;
                    self.card_loading = false;
                    self.searching = false;
                    self.error = Some(e);
                }
                Msg::Link { url, got } => match got {
                    Ok(api::Resolved::Track(t)) => {
                        let at = self.current.map_or(0, |i| i + 1).min(self.queue.len());
                        self.queue.insert(at, t);
                        self.play(ctx, at);
                    }
                    Ok(api::Resolved::User(u)) => {
                        self.np_open = false;
                        self.open_artist(ctx, u);
                    }
                    Ok(api::Resolved::List(c)) => {
                        self.np_open = false;
                        self.artist = None;
                        self.view = View::Home;
                        self.open_card(ctx, c);
                    }
                    Err(_) => browse(&url),
                },
                Msg::Accent { url, colors } => {
                    self.accents.insert(url, colors);
                }
                Msg::Art { url, image } => {
                    let tex = ctx.load_texture(&url, image, egui::TextureOptions::LINEAR);
                    self.art.insert(url, Some(tex));
                }
                Msg::Loaded { index, song, epoch } if epoch == self.epoch => {
                    if std::env::var("SC_TIMING").is_ok() {
                        eprintln!("playing #{index}: {:.2}s after start", self.started.elapsed().as_secs_f64());
                    }
                    self.loading = false;
                    self.current = Some(index);
                    let held = self.start_paused;
                    if let Some(p) = &self.player {
                        p.set_volume(self.volume);
                        p.set_spatial(self.spatial);
                        p.set_speed(SPEEDS[self.speed_i]);
                        p.set_eq(self.eq_i);
                        match self.fade_next.take() {
                            Some(secs) => p.crossfade(song.clone(), secs),
                            None => p.start(song.clone()),
                        }
                        if self.start_paused {
                            self.start_paused = false;
                            self.paused = true;
                            p.set_paused(true);
                        }
                    }
                    // Dev hooks: SC_SEEK_END=secs jumps near each song's end; SC_MINIMIZE=1 minimizes then.
                    if let Some(left) = std::env::var("SC_SEEK_END").ok().and_then(|v| v.parse::<f64>().ok()) {
                        let total = self.queue.get(index).map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
                        song.seek((total - left).max(0.0));
                        if std::env::var_os("SC_MINIMIZE").is_some() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    }
                    // Into the account's history on soundcloud.com, as the site does.
                    self.record_later = None;
                    if held {
                        // Not played yet: into the history once it is.
                        self.record_later = self.queue.get(index).cloned();
                    } else if let (Some(me), Some(t)) = (self.me.as_ref().map(|u| u.id), self.queue.get(index).cloned()) {
                        let api = self.api.clone();
                        std::thread::spawn(move || {
                            let r = api.record_play(&t, me);
                            if std::env::var("SC_DBG").is_ok() {
                                eprintln!("record_play {}: {r:?}", t.id);
                            }
                        });
                    }
                    // Started from a point on its waveform.
                    if let Some((id, at)) = self.seek_on_start.take() {
                        if self.queue.get(index).is_some_and(|t| t.id == id) {
                            song.seek(at);
                        }
                    }
                    self.song = Some(song);
                    if std::mem::take(&mut self.autoplay_np) {
                        self.np_open = true;
                    }
                }
                Msg::Comments { id, list, next, append } => {
                    self.comments_loading = false;
                    match &mut self.comments {
                        Some((cid, have, n)) if append && *cid == id => {
                            have.extend(list);
                            *n = next;
                        }
                        _ => self.comments = Some((id, list, next)),
                    }
                }
                Msg::Prefetched { id, song } => {
                    let wanted = self.current.and_then(|i| self.queue.get(i + 1)).is_some_and(|t| t.id == id);
                    if wanted && self.prefetching == Some(id) {
                        self.prefetch = Some((id, song));
                    } else {
                        song.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                Msg::LoadFailed { epoch, err } if epoch == self.epoch => {
                    self.loading = false;
                    self.error = Some(err);
                }
                _ => {}
            }
        }
        self.prefetch_next(ctx);
        // The sleep timer's time is up.
        if let Some(SleepAt::At(at)) = self.sleep {
            if Instant::now() >= at {
                self.sleep = None;
                if !self.paused {
                    self.toggle_pause();
                }
                self.toast = Some((tl("スリープタイマーで止めました").into(), Instant::now()));
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
        }
        // Near the end of the queue: songs like the last one, to carry on with.
        if self.related_on && self.repeat == 0 {
            if let (Some(i), Some(song)) = (self.current, &self.song) {
                let t = self.queue.get(i).cloned();
                if let Some(t) = t.filter(|t| i + 1 >= self.queue.len() && self.related_for != Some(t.id) && song.position() > 5.0) {
                    self.related_for = Some(t.id);
                    let (api, tx, c, id) = (self.api.clone(), self.tx.clone(), ctx.clone(), t.id);
                    std::thread::spawn(move || {
                        if let Ok(v) = api.card_tracks(&Target::SystemUrn(format!("soundcloud:system-playlists:track-stations:{id}"))) {
                            let _ = tx.send(Msg::Related(id, v));
                            c.request_repaint();
                        }
                    });
                }
            }
        }
        // Crossfade: the next song starts fading in while this one fades out.
        let secs = XFADES[self.xfade_i];
        if secs > 0.0 && !self.loading && !self.paused && self.repeat != 2 && self.sleep != Some(SleepAt::SongEnd) {
            if let (Some(i), Some(song)) = (self.current, &self.song) {
                let total = self.queue.get(i).map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
                let left = (total - song.position()) / SPEEDS[self.speed_i];
                let next_id = self.queue.get(i + 1).map(|t| t.id);
                if total > secs * 3.0 && song.position() > secs && left <= secs && next_id.is_some() && self.prefetch.as_ref().map(|(id, _)| *id) == next_id {
                    let (_, next) = self.prefetch.take().unwrap();
                    self.song = None;
                    self.current = Some(i + 1);
                    self.epoch += 1;
                    self.fade_next = Some(left.max(0.5));
                    self.loading = true;
                    let _ = self.tx.send(Msg::Loaded { index: i + 1, song: next, epoch: self.epoch });
                    ctx.request_repaint();
                }
            }
        }
        // Next song when this one ends (or stop there, for the sleep timer).
        if self.song.as_ref().is_some_and(|s| s.ended()) && !self.loading && self.sleep == Some(SleepAt::SongEnd) {
            // The next one is readied but held, so play picks up there.
            self.sleep = None;
            self.start_paused = true;
            self.toast = Some((tl("スリープタイマーで止めました").into(), Instant::now()));
        }
        if self.song.as_ref().is_some_and(|s| s.ended()) && !self.loading {
            self.song = None;
            match (self.repeat, self.current) {
                (2, Some(i)) => self.play(ctx, i),
                (1, Some(i)) if i + 1 >= self.queue.len() => self.play(ctx, 0),
                _ => self.skip(ctx, 1),
            }
        }
    }

    // ---- The shell, laid out like ytm-rs: sidebar, a top bar with the search pill,
    // pages of sections, a slim player bar with the seek line along its top edge. ----

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        window_drag(ui, Rect::from_min_size(rect.min, vec2(rect.width(), 62.0)), "side-drag");
        let p = ui.painter().with_clip_rect(rect);
        // Labels fade over the first two thirds of folding (and back in late), as ytm-rs's.
        let t = self.side_collapse(ui.ctx());
        let a = ((1.0 - t) * 1.5 - 0.5).clamp(0.0, 1.0);
        let mut pt = p.clone();
        pt.set_opacity(a);
        // ☰: folds the sidebar to its icons and back.
        let mb = Rect::from_center_size(pos2(rect.left() + 32.0, rect.top() + 34.0), vec2(40.0, 32.0));
        let mr = ui.interact(mb, egui::Id::unique("side-menu"), Sense::click());
        let h = ui.ctx().animate_bool_with_time(mr.id.with("h"), mr.hovered(), 0.15);
        p.circle_filled(mb.center(), 18.0, ink((0.08 * h * 255.0) as u8));
        let mc = lerp_col(dim(), text(), h);
        for dy in [-5.5, 0.0, 5.5] {
            let y = mb.center().y + dy;
            p.line_segment([pos2(mb.center().x - 8.0, y), pos2(mb.center().x + 8.0, y)], Stroke::new(1.8, mc));
        }
        if mr.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if mr.clicked() {
            self.side_rail = !self.side_rail;
            let _ = std::fs::write(login::token_path().with_file_name("sidebar.txt"), if self.side_rail { "rail" } else { "full" });
        }
        let logo = Rect::from_center_size(pos2(mb.right() + 25.0, rect.top() + 34.0), vec2(36.0, 21.0));
        if a > 0.0 {
            if let Some(tex) = LOGO.get() {
                pt.image(tex.id(), logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            emoji::text(&pt, pos2(logo.right() + 9.0, logo.center().y), egui::Align2::LEFT_CENTER, "SoundPuff", bold(19.0), text());
        }

        let mut y = rect.top() + 72.0;
        for (view, label) in [(View::Home, tl("ホーム")), (View::Search, tl("検索")), (View::Queue, tl("再生キュー"))] {
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
            let resp = ui.interact(r, ui.scope_id().with(("nav", label)), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(label) } else { resp };
            let active = self.view == view;
            if active {
                p.rect_filled(r, CornerRadius::same(8), ink(22));
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(8), ink(10));
            }
            let col = if active || resp.hovered() { text() } else { dim() };
            let ic = pos2(r.left() + 22.0, r.center().y);
            match view {
                View::Search => icon_search(&p, ic, col),
                View::Queue => icon_queue(&p, ic, col),
                View::Library(_) => {}
                View::Home => icon_home(&p, ic, col),
            }
            emoji::text(&pt, pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.5), col);
            if view == View::Queue && !self.queue.is_empty() {
                emoji::text(&pt, pos2(r.right() - 12.0, r.center().y), egui::Align2::RIGHT_CENTER, self.queue.len().to_string(), FontId::proportional(12.0), faint());
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if view == View::Home {
                    self.home_open = None;
                }
                self.view = view;
            }
            y += 42.0;
        }
        // Background settings (a window, not a page).
        {
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
            let resp = ui.interact(r, ui.scope_id().with("nav-bg"), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(tl("背景")) } else { resp };
            if resp.hovered() || self.bg.open {
                p.rect_filled(r, CornerRadius::same(8), ink(if self.bg.open { 22 } else { 10 }));
            }
            let col = if resp.hovered() || self.bg.open { text() } else { dim() };
            background::icon(&p, pos2(r.left() + 22.0, r.center().y), col);
            emoji::text(&pt, pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, tl("背景"), FontId::proportional(14.5), col);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.bg.open = true;
                self.bg.note = None;
            }
            y += 42.0;
        }
        // Settings: language and theme.
        {
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
            let resp = ui.interact(r, ui.scope_id().with("nav-settings"), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(tl("設定")) } else { resp };
            if resp.hovered() || self.settings_open {
                p.rect_filled(r, CornerRadius::same(8), ink(if self.settings_open { 22 } else { 10 }));
            }
            let col = if resp.hovered() || self.settings_open { text() } else { dim() };
            gear(&p, pos2(r.left() + 22.0, r.center().y), col);
            emoji::text(&pt, pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, tl("設定"), FontId::proportional(14.5), col);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.settings_open = true;
            }
            y += 42.0;
        }
        // A newer version: a highlighted entry until it's installed.
        if let Some(r) = &self.update {
            let r_rect = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
            let label = tlf(tl("アップデート v{}"), &[&r.version]);
            let resp = ui.interact(r_rect, ui.scope_id().with("nav-update"), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(label.clone()) } else { resp };
            p.rect_filled(r_rect, CornerRadius::same(8), accent_a(if resp.hovered() { 60 } else { 38 }));
            let c = pos2(r_rect.left() + 22.0, r_rect.center().y);
            p.circle_filled(c, 8.0, accent());
            p.line_segment([c + vec2(0.0, -4.0), c + vec2(0.0, 3.5)], Stroke::new(1.8, Color32::WHITE));
            p.line(vec![c + vec2(-3.5, 0.5), c + vec2(0.0, 4.0), c + vec2(3.5, 0.5)], Stroke::new(1.8, Color32::WHITE));
            emoji::text(&pt, pos2(r_rect.left() + 46.0, r_rect.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.5), text());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.update_open = true;
            }
            y += 42.0;
        }
        y += 12.0;
        p.line_segment([pos2(rect.left() + 18.0, y), pos2(rect.right() - 18.0, y)], Stroke::new(1.0, ink(22)));
        y += 18.0;
        if self.me.is_some() {
            emoji::text(&pt, pos2(rect.left() + 20.0, y), egui::Align2::LEFT_TOP, tl("ライブラリ"), bold(11.5), faint());
            // Folded, the heading goes and its room with it (as ytm-rs and soundcloud.com).
            y += 24.0 * (1.0 - t);
            let ctx = ui.ctx().clone();
            for (lib, label) in [(Lib::Feed, tl("フィード")), (Lib::Overview, tl("ライブラリ"))] {
                let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
                let resp = ui.interact(r, ui.scope_id().with(("lib-nav", label)), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(label) } else { resp };
                let active = match self.view {
                    View::Library(Lib::Feed) => lib == Lib::Feed,
                    View::Library(_) => lib == Lib::Overview,
                    _ => false,
                };
                if active {
                    p.rect_filled(r, CornerRadius::same(8), ink(22));
                } else if resp.hovered() {
                    p.rect_filled(r, CornerRadius::same(8), ink(10));
                }
                let col = if active || resp.hovered() { text() } else { dim() };
                let ic = pos2(r.left() + 22.0, r.center().y);
                match lib {
                    Lib::Feed => icon_feed(&p, ic, col),
                    _ => icon_library(&p, ic, col),
                }
                emoji::text(&pt, pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.5), col);
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.open_library(&ctx, lib);
                }
                y += 42.0;
            }
        } else {
            // Signed out: the library is the downloads alone.
            emoji::text(&pt, pos2(rect.left() + 20.0, y), egui::Align2::LEFT_TOP, tl("ライブラリ"), bold(11.5), faint());
            y += 24.0 * (1.0 - t);
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 38.0));
            let resp = ui.interact(r, ui.scope_id().with("lib-nav-signed-out"), Sense::click());
            let resp = if self.side_rail { resp.on_hover_text(tl("ライブラリ")) } else { resp };
            let active = matches!(self.view, View::Library(_));
            if active {
                p.rect_filled(r, CornerRadius::same(8), ink(22));
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(8), ink(10));
            }
            let col = if active || resp.hovered() { text() } else { dim() };
            icon_library(&p, pos2(r.left() + 22.0, r.center().y), col);
            emoji::text(&pt, pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, tl("ライブラリ"), FontId::proportional(14.5), col);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                let ctx = ui.ctx().clone();
                self.open_library(&ctx, Lib::Downloads);
            }
            y += 54.0;
        }
        if self.me.is_none() && a > 0.0 {
            // Signed out: what signing in adds, and the button for it.
            emoji::text(&p, pos2(rect.left() + 20.0, y), egui::Align2::LEFT_TOP, tl("ログインすると"), bold(13.0), text());
            emoji::text(&p, pos2(rect.left() + 20.0, y + 22.0), egui::Align2::LEFT_TOP, tl("フィード・いいね・プレイリストが"), FontId::proportional(12.0), dim());
            emoji::text(&p, pos2(rect.left() + 20.0, y + 40.0), egui::Align2::LEFT_TOP, tl("見られるようになります"), FontId::proportional(12.0), dim());
            let b = Rect::from_min_size(pos2(rect.left() + 20.0, y + 68.0), vec2(112.0, 34.0));
            let resp = ui.interact(b, ui.scope_id().with("sign-in"), Sense::click());
            p.rect_filled(b, CornerRadius::same(17), if resp.hovered() { lerp_col(accent(), Color32::WHITE, 0.15) } else { accent() });
            p.text(b.center(), egui::Align2::CENTER_CENTER, if self.signing_in { tl("ログイン中…") } else { tl("ログイン") }, bold(13.5), Color32::WHITE);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                let ctx = ui.ctx().clone();
                self.sign_in(&ctx);
            }
        }
    }

    /// How folded the sidebar is, 0 (open) to 1 (icons only), eased both ways (ytm-rs).
    fn side_collapse(&self, ctx: &egui::Context) -> f32 {
        let t = ctx.animate_bool_with_time(egui::Id::unique("sidebar-collapse"), self.side_rail, 0.28);
        t * t * (3.0 - 2.0 * t)
    }

    fn can_back(&self) -> bool {
        (self.view == View::Search && (self.artist.is_some() || self.playlist.is_some())) || (matches!(self.view, View::Home | View::Library(_)) && self.home_open.is_some())
    }

    fn go_back(&mut self) {
        if self.home_open.is_some() && matches!(self.view, View::Home | View::Library(_)) {
            self.home_open = None;
            self.card_loading = false;
            return;
        }
        if self.playlist.is_some() {
            self.playlist = None;
            self.tracks.clear();
        } else if let Some(a) = self.artist.clone() {
            self.forward = Some(a);
            self.close_artist();
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
        // Its empty space moves the window (there's no title bar); what's on it is above.
        window_drag(ui, bar, "top-drag");
        let p = ui.painter().clone();
        let cy = bar.center().y;

        // Back and forward
        for (k, dir) in [(0, -1.0f32), (1, 1.0)] {
            let c = pos2(bar.left() + 30.0 + k as f32 * 32.0, cy);
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), ui.scope_id().with(("nav-arrow", k)), Sense::click());
            let enabled = if dir < 0.0 { self.can_back() } else { self.forward.is_some() };
            if enabled && resp.hovered() {
                p.circle_filled(c, 15.0, ink(16));
            }
            chevron(&p, c, vec2(dir, 0.0), 5.0, if enabled { text() } else { ink(60) });
            if enabled && resp.clicked() {
                if dir < 0.0 {
                    self.go_back();
                } else if let Some(u) = self.forward.take() {
                    self.open_artist(&ctx, u);
                }
            }
        }

        // The search pill
        let w = (bar.width() - 170.0).clamp(220.0, 480.0);
        let pill = Rect::from_min_size(pos2(bar.left() + 88.0, cy - 18.0), vec2(w, 36.0));
        let id = egui::Id::unique("search-field");
        let focused = ctx.memory(|m| m.has_focus(id));
        p.rect_filled(pill, CornerRadius::same(18), ink(if focused { 30 } else { 20 }));
        if focused {
            p.rect_stroke(pill, CornerRadius::same(18), Stroke::new(1.0, ink(60)), egui::StrokeKind::Inside);
        }
        icon_search(&p, pos2(pill.left() + 20.0, cy), dim());
        let field = Rect::from_min_max(pos2(pill.left() + 38.0, pill.top()), pos2(pill.right() - 14.0, pill.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
        // ↑↓ move through the suggestions (taken before the field sees them).
        if focused && self.sugg_open && self.sugg_rows > 0 {
            let (down, up) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)));
            let n = self.sugg_rows;
            if down {
                self.sugg_sel = Some(self.sugg_sel.map_or(0, |k| (k + 1) % n));
            }
            if up {
                self.sugg_sel = match self.sugg_sel {
                    None | Some(0) => Some(n - 1),
                    Some(k) => Some(k - 1),
                };
            }
        }
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id(id)
            .hint_text(tl("曲、アーティスト、ジャンルを検索"))
            .font(FontId::proportional(14.5))
            .frame(egui::Frame::NONE)
            .margin(vec2(0.0, 0.0))
            .min_size(vec2(field.width(), 36.0))
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(field.width());
        let resp = child.add(edit);
        let now = ui.input(|i| i.time);
        if resp.changed() {
            self.sugg_typed = now;
            self.sugg_open = true;
            self.sugg_sel = None;
        }
        if resp.gained_focus() {
            self.sugg_open = true;
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.sugg_open && self.sugg_sel.is_some() {
            // Enter on a picked suggestion: the popup acts on it this frame.
            self.sugg_enter = true;
        } else if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = self.query.clone();
            self.sugg_open = false;
            self.search(&ctx, q, None);
        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.sugg_open = false;
            self.sugg_sel = None;
        }
        // Suggestions: asked once typing pauses (0.3 s), once per text.
        let typed = self.query.trim().to_string();
        if self.sugg_open && !typed.is_empty() && typed != self.sugg_asked {
            let wait = 0.3 - (now - self.sugg_typed);
            if wait <= 0.0 {
                self.sugg_asked = typed.clone();
                let (api, tx, c, typed) = (self.api.clone(), self.tx.clone(), ctx.clone(), typed.clone());
                std::thread::spawn(move || {
                    if let Ok((hits, qs)) = api.suggest(&typed) {
                        let _ = tx.send(Msg::Suggest(typed, hits, qs));
                        c.request_repaint();
                    }
                });
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }
        if self.sugg_open && !typed.is_empty() {
            self.suggest_popup(ui, pill);
        }
        if self.searching {
            spinner(&p, pos2(pill.right() + 22.0, cy), ui.input(|i| i.time) as f32);
            ctx.request_repaint();
        }

        // The account: its photo when signed in, a guest's (like ytm-rs's) when not.
        // The account (and the bell) sit in the window buttons' notch, as ytm-rs's.
        // While now playing is up, the notch is its own.
        if self.np_open {
            return;
        }
        let n = notch_ui(ui);
        let ar = notch_slot(&ctx, 0);
        let av = ar.center();
        let resp = n.interact(ar, egui::Id::unique("notch-account"), Sense::click());
        let np = n.painter().clone();
        let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        notch_highlight(&np, ar, h, resp.is_pointer_button_down_on());
        let photo = self.me.as_ref().and_then(|u| u.avatar.clone()).and_then(|u| self.image(&ctx, &u, Kind::Thumb));
        match (&self.me, photo) {
            (Some(_), Some(t)) => {
                round_image(&np, &t, av, 11.0);
            }
            (Some(u), None) => {
                np.circle_filled(av, 11.0, accent());
                np.text(av, egui::Align2::CENTER_CENTER, u.name.chars().next().unwrap_or('?').to_uppercase().to_string(), bold(11.0), Color32::WHITE);
            }
            _ => {
                np.circle_filled(av, 11.0, ink(26));
                icon_person(&np, av, if resp.hovered() { text() } else { dim() });
            }
        }
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if self.signing_in {
            spinner(&p, pos2(bar.right() - CHROME_W - 20.0, cy), ui.input(|i| i.time) as f32);
            ctx.request_repaint();
        }
        if resp.clicked() {
            if self.me.is_some() {
                self.account_menu = !self.account_menu;
            } else {
                self.sign_in(&ctx);
            }
        }
        if self.account_menu {
            self.account_popup(ui, av);
        }
        // The bell, left of the avatar, with a dot for anything new: it slides out while the
        // pointer's on the account (or the bell), and stays while its panel's open.
        let new_notes = self.notes.first().is_some_and(|n| n.at > self.notes_seen);
        if self.me.is_some() {
            let zone = if self.bell_out { ar.union(notch_slot(&ctx, 1)).expand(4.0) } else { ar };
            self.bell_out = self.notes_open || ctx.pointer_hover_pos().is_some_and(|m| zone.contains(m));
            let t = ctx.animate_bool_with_time(egui::Id::unique("bell-out"), self.bell_out, 0.18);
            let t = t * t * (3.0 - 2.0 * t);
            if t < 0.5 && new_notes {
                np.circle_filled(av + vec2(8.0, -8.0), 3.5, accent());
            }
            if t <= 0.0 {
                return;
            }
            if t < 1.0 {
                ctx.request_repaint();
            }
            let brr = notch_slot(&ctx, 1).translate(vec2((1.0 - t) * (NOTCH_BUTTON.x + NOTCH_GAP), 0.0));
            let mut np = np.clone();
            np.set_opacity(t);
            np.set_clip_rect(Rect::from_min_max(pos2(notch_slot(&ctx, 1).left() + (1.0 - t) * (NOTCH_BUTTON.x + NOTCH_GAP), 0.0), pos2(ar.left(), ctx.content_rect().bottom())));
            let bc = brr.center();
            let br = n.interact(brr, egui::Id::unique("notch-bell"), Sense::click());
            let h = ctx.animate_bool_with_time(br.id.with("h"), br.hovered() || self.notes_open, 0.12);
            notch_highlight(&np, brr, h, br.is_pointer_button_down_on());
            if br.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            icon_bell(&np, bc, lerp_col(dim(), text(), h));
            if new_notes {
                np.circle_filled(bc + vec2(6.0, -6.0), 3.5, accent());
            }
            if br.clicked() {
                self.notes_open = !self.notes_open;
                self.account_menu = false;
                if self.notes_open {
                    self.mark_notes_seen();
                    if self.notes_at.is_none_or(|t| t.elapsed().as_secs() > 60) {
                        self.load_notes(&ctx);
                    }
                }
            }
            if self.notes_open {
                self.notes_popup(ui, bc);
            }
        }
    }

    fn load_notes(&mut self, ctx: &egui::Context) {
        self.notes_at = Some(Instant::now());
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Ok(n) = api.notifications() {
                let _ = tx.send(Msg::Notes(n));
                ctx.request_repaint();
            }
        });
    }

    fn mark_notes_seen(&mut self) {
        if let Some(n) = self.notes.first() {
            if n.at != self.notes_seen {
                self.notes_prev_seen = self.notes_seen.clone();
            }
            self.notes_seen = n.at.clone();
            let _ = std::fs::write(notes_seen_path(), &self.notes_seen);
        }
    }

    /// The bell's panel: who followed, liked, reposted or commented, newest first.
    fn notes_popup(&mut self, ui: &mut egui::Ui, bell: Pos2) {
        let ctx = ui.ctx().clone();
        let notes = self.notes.clone();
        let mut open_user = None;
        let area = egui::Area::new(egui::Id::unique("notes-menu")).order(egui::Order::Foreground).fixed_pos(pos2(bell.x - 330.0, bell.y + 24.0));
        let inner = area.show(&ctx, |ui| {
            egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, ink(20))).inner_margin(12).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(110) }).show(ui, |ui| {
                ui.set_width(340.0);
                let (h, _) = ui.allocate_exact_size(vec2(340.0, 30.0), Sense::hover());
                ui.painter().text(pos2(h.left() + 4.0, h.center().y), egui::Align2::LEFT_CENTER, tl("お知らせ"), bold(15.0), text());
                egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                    if notes.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new(tl("お知らせはありません")).color(dim()));
                    }
                    for (i, n) in notes.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(340.0, 56.0), Sense::click());
                        let p = ui.painter().clone();
                        if resp.hovered() {
                            p.rect_filled(r, CornerRadius::same(8), ink(12));
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let c = pos2(r.left() + 24.0, r.center().y);
                        match n.user.avatar.clone().and_then(|u| self.image(&ctx, &u, Kind::Thumb)) {
                            Some(t) => round_image(&p, &t, c, 18.0),
                            None => {
                                p.circle_filled(c, 18.0, ink(30));
                            }
                        }
                        let verb = match n.kind.as_str() {
                            "affiliation" => "があなたをフォローしました",
                            "track-like" | "playlist-like" => tl("がいいねしました"),
                            "track-repost" | "playlist-repost" => tl("がリポストしました"),
                            "comment" => "がコメントしました",
                            _ => tl("からのお知らせ"),
                        };
                        let x = r.left() + 52.0;
                        let nr = emoji::text(&p, pos2(x, r.top() + 17.0), egui::Align2::LEFT_CENTER, elide(&n.user.name, 140.0, 13.0), bold(13.0), text());
                        p.text(pos2(nr.right() + 1.0, r.top() + 17.0), egui::Align2::LEFT_CENTER, verb, FontId::proportional(12.5), dim());
                        let line = if n.what.is_empty() { ago(&n.at) } else { format!("{}　·　{}", n.what, ago(&n.at)) };
                        emoji::text(&p, pos2(x, r.top() + 38.0), egui::Align2::LEFT_CENTER, elide(&line, 280.0, 12.0), FontId::proportional(12.0), faint());
                        if n.at > self.notes_seen_before(i) {
                            p.circle_filled(pos2(r.right() - 10.0, r.center().y), 3.5, accent());
                        }
                        if resp.clicked() {
                            open_user = Some(n.user.clone());
                        }
                    }
                });
            })
        });
        if let Some(u) = open_user {
            self.notes_open = false;
            self.open_artist(&ctx, u);
        } else if ui.input(|i| i.pointer.any_click()) && !inner.response.hovered() && !ui.rect_contains_pointer(Rect::from_center_size(bell, Vec2::splat(34.0))) {
            self.notes_open = false;
        }
    }

    /// Notes are marked seen when the panel opens; this keeps the ones new then dotted while it stays open.
    fn notes_seen_before(&self, _i: usize) -> String {
        self.notes_prev_seen.clone()
    }

    fn load_home(&mut self, ctx: &egui::Context) {
        self.home_loading = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(match api.home() {
                Ok(rows) => Msg::Home(rows),
                Err(e) => Msg::Error(tlf(tl("ホームを読み込めませんでした: {}"), &[&e])),
            });
            ctx.request_repaint();
        });
    }

    /// Opens a card: a person's page, or a list's tracks (shown over Home / Library).
    fn open_card(&mut self, ctx: &egui::Context, c: Card) {
        if let Target::User(u) = &c.target {
            self.open_artist(ctx, u.clone());
            return;
        }
        self.home_open = Some(c.clone());
        self.home_tracks.clear();
        self.card_loading = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(match api.card_tracks(&c.target) {
                Ok(tracks) => Msg::CardTracks { title: c.title.clone(), tracks },
                Err(e) => Msg::Error(tlf(tl("「{}」を読み込めませんでした: {}"), &[&c.title, &e])),
            });
            ctx.request_repaint();
        });
    }

    /// Home, like soundcloud.com/discover: rows of cards; one opened shows its tracks.
    fn home_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(c) = self.home_open.clone() {
            self.card_list(ui, c);
            return;
        }
        let rows = self.home.clone();
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("home").auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            let (h, _) = ui.allocate_exact_size(vec2(full, 58.0), Sense::hover());
            emoji::text(ui.painter(), pos2(h.left() + PAD, h.center().y), egui::Align2::LEFT_CENTER, tl("トラックとプレイリストを見つけよう"), bold(28.0), text());
            if rows.is_empty() && self.home_loading {
                let (r, _) = ui.allocate_exact_size(vec2(full, 80.0), Sense::hover());
                spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                ctx.request_repaint();
            }
            for (k, row) in rows.iter().enumerate() {
                ui.add_space(6.0);
                if let (Some(i), _) = self.card_row(ui, &format!("home{k}"), &home_title(&row.title), &row.desc, &row.items, false) {
                    open = row.items.get(i).cloned();
                }
                ui.add_space(14.0);
            }
            ui.add_space(20.0);
        });
        if let Some(c) = open {
            self.open_card(&ctx, c);
        }
    }

    /// A titled row of cards scrolling sideways with ‹ › (and "すべて見る" if asked):
    /// the index clicked, and whether See all was.
    fn card_row(&mut self, ui: &mut egui::Ui, key: &str, title: &str, desc: &str, cards: &[Card], see_all: bool) -> (Option<usize>, bool) {
        let ctx = ui.ctx().clone();
        let mut picked = None;
        let mut all = false;
        let (x, max, _) = self.home_car.get(key).copied().unwrap_or((0.0, 0.0, None));
        let head_h = if desc.is_empty() { 44.0 } else { 62.0 };
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), head_h), Sense::hover());
        let p = ui.painter().clone();
        let ty = head.top() + 22.0;
        Self::heading(&p, pos2(head.left() + PAD, ty), title);
        if !desc.is_empty() {
            emoji::text(&p, pos2(head.left() + PAD, ty + 24.0), egui::Align2::LEFT_CENTER, elide(desc, head.width() - 2.0 * PAD - 200.0, 12.5), FontId::proportional(12.5), dim());
        }
        let view_w = head.width();
        let mut right = head.right() - PAD;
        for (j, dir) in [(1, 1.0f32), (0, -1.0)] {
            let c = pos2(right - 12.0, ty);
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), ui.scope_id().with((key, "car", j)), Sense::click());
            let enabled = if dir < 0.0 { x > 1.0 } else { x < max - 1.0 };
            if enabled && resp.hovered() {
                p.circle_filled(c, 15.0, ink(16));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            chevron(&p, c, vec2(dir, 0.0), 5.0, if enabled { text() } else { ink(50) });
            if enabled && resp.clicked() {
                self.home_car.entry(key.to_string()).or_default().2 = Some((x + dir * view_w * 0.8).clamp(0.0, max));
            }
            right -= 34.0;
        }
        if see_all {
            let font = FontId::proportional(13.0);
            let w = p.layout_no_wrap(tl("すべて見る").into(), font.clone(), dim()).size().x;
            let r = Rect::from_min_max(pos2(right - w - 6.0, ty - 12.0), pos2(right + 2.0, ty + 12.0));
            let resp = ui.interact(r, ui.scope_id().with((key, "all")), Sense::click());
            p.text(pos2(r.right() - 4.0, ty), egui::Align2::RIGHT_CENTER, tl("すべて見る"), font, if resp.hovered() { text() } else { dim() });
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            all = resp.clicked();
        }
        let mut sa = egui::ScrollArea::horizontal().id_salt(("row", key.to_string())).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(to) = self.home_car.get_mut(key).and_then(|c| c.2.take()) {
            sa = sa.horizontal_scroll_offset(to);
        }
        let out = sa.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                ui.add_space(PAD - 18.0);
                for (i, c) in cards.iter().enumerate() {
                    if self.card_tile(ui, 172.0, c).clicked() {
                        picked = Some(i);
                    }
                }
                ui.add_space(PAD - 18.0);
            });
        });
        let e = self.home_car.entry(key.to_string()).or_default();
        e.0 = out.state.clamped_offset().x;
        e.1 = (out.content_size.x - out.inner_rect.width()).max(0.0);
        (picked, all)
    }

    /// One card: a square cover (round for a person), its title and line under it.
    fn card_tile(&mut self, ui: &mut egui::Ui, size: f32, c: &Card) -> egui::Response {
        let ctx = ui.ctx().clone();
        let (rect, resp) = ui.allocate_exact_size(vec2(size, size + 50.0), Sense::click());
        let p = ui.painter().clone();
        let cover = Rect::from_min_size(rect.min, Vec2::splat(size));
        let tex = self.art_m(&ctx, &c.artwork);
        let round = c.round();
        draw_art_rounded(&p, cover, tex.as_ref(), if round { (size / 2.0).min(255.0) as u8 } else { 8 });
        let pc = cover.right_bottom() - vec2(28.0, 28.0);
        if resp.clicked() {
            // On the play button: open it and play it. Anywhere else: just open it.
            self.card_autoplay = !round && resp.interact_pointer_pos().is_some_and(|m| m.distance(pc) <= 21.0);
        }
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if round {
                p.circle_filled(cover.center(), size / 2.0, Color32::from_black_alpha(60));
            } else {
                // Darken, and a play button in the corner, as the site does.
                p.rect_filled(cover, CornerRadius::same(8), Color32::from_black_alpha(70));
                let on = resp.hover_pos().is_some_and(|m| m.distance(pc) <= 21.0);
                accent_disc(&p, pc, if on { 21.0 } else { 19.0 });
                play_triangle(&p, pc, 6.5, Color32::WHITE);
            }
        }
        let (anchor, x) = if round { (egui::Align2::CENTER_CENTER, cover.center().x) } else { (egui::Align2::LEFT_CENTER, rect.left()) };
        emoji::text(&p, pos2(x, cover.bottom() + 16.0), anchor, elide(&c.title, size - 4.0, 14.0), FontId::proportional(14.0), text());
        emoji::text(&p, pos2(x, cover.bottom() + 36.0), anchor, elide(&c.sub, size - 4.0, 12.0), FontId::proportional(12.0), dim());
        resp
    }

    /// Cards in a grid filling the width; the one clicked.
    fn card_grid(&mut self, ui: &mut egui::Ui, cards: &[Card]) -> Option<usize> {
        let w = ui.available_width() - 2.0 * PAD;
        let gap = 18.0;
        let cols = ((w + gap) / (172.0 + gap)).floor().max(2.0) as usize;
        let size = (w - gap * (cols - 1) as f32) / cols as f32;
        let mut picked = None;
        for (r, row) in cards.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space(PAD - gap);
                for (k, c) in row.iter().enumerate() {
                    if self.card_tile(ui, size, c).clicked() {
                        picked = Some(r * cols + k);
                    }
                }
            });
            ui.add_space(14.0);
        }
        picked
    }

    /// An opened card: its cover and title, Play all, the tracks.
    fn card_list(&mut self, ui: &mut egui::Ui, it: Card) {
        let ctx = ui.ctx().clone();
        let tracks = self.home_tracks.clone();
        let mut play = None;
        egui::ScrollArea::vertical().id_salt("card-list").auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            let (h, _) = ui.allocate_exact_size(vec2(full, 176.0), Sense::hover());
            let p = ui.painter().clone();
            let cover = Rect::from_min_size(pos2(h.left() + PAD, h.top() + 16.0), Vec2::splat(140.0));
            let tex = self.art_m(&ctx, &it.artwork);
            draw_art_rounded(&p, cover, tex.as_ref(), 8);
            let tx = cover.right() + 22.0;
            emoji::text(&p, pos2(tx, cover.top() + 22.0), egui::Align2::LEFT_CENTER, tl("プレイリスト"), FontId::proportional(12.5), dim());
            emoji::text(&p, pos2(tx, cover.top() + 56.0), egui::Align2::LEFT_CENTER, elide(&it.title, full - tx - PAD, 28.0), bold(28.0), text());
            let info = if tracks.is_empty() { it.sub.clone() } else { tlf(tl("{}　·　{} 曲"), &[&it.sub, &tracks.len()]) };
            emoji::text(&p, pos2(tx, cover.top() + 88.0), egui::Align2::LEFT_CENTER, elide(&info, full - tx - PAD, 13.0), FontId::proportional(13.0), dim());
            if !tracks.is_empty() && self.play_all_button(ui, Rect::from_min_size(pos2(tx, cover.bottom() - 36.0), vec2(118.0, 36.0)), "card-play") {
                play = Some(0);
            }
            for (i, t) in tracks.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
                let r = Rect::from_min_max(pos2(r.left() + PAD - 8.0, r.top() + 2.0), pos2(r.right() - PAD + 8.0, r.bottom() - 2.0));
                if self.song_row(ui, r, t, ("card-t", i), Some(i), true).clicked() {
                    play = Some(i);
                }
            }
            if self.card_loading {
                let (r, _) = ui.allocate_exact_size(vec2(full, 60.0), Sense::hover());
                spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                ctx.request_repaint();
            }
            ui.add_space(24.0);
        });
        if let Some(i) = play {
            self.queue = self.home_tracks.clone();
            self.play(&ctx, i);
        }
    }

    /// A white "すべて再生" pill; true when clicked.
    fn play_all_button(&mut self, ui: &mut egui::Ui, r: Rect, salt: &str) -> bool {
        let resp = ui.interact(r, ui.scope_id().with(salt), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(18), if resp.hovered() { faint() } else { text() });
        play_triangle(p, pos2(r.left() + 24.0, r.center().y), 6.5, bg());
        p.text(pos2(r.left() + 40.0, r.center().y), egui::Align2::LEFT_CENTER, tl("すべて再生"), bold(13.0), bg());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }

    /// Opens soundcloud.com's sign-in window (another process) and waits for it off the UI thread.
    fn sign_in(&mut self, ctx: &egui::Context) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        self.fresh_login = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = match login::sign_in() {
                Ok(Some(token)) => {
                    api.set_token(Some(token.clone()));
                    match api.me() {
                        Ok(u) => {
                            let _ = std::fs::create_dir_all(cache_root());
                            let _ = std::fs::write(login::token_path(), token);
                            Ok(u)
                        }
                        Err(e) => {
                            api.set_token(None);
                            Err(tlf(tl("ログインできませんでした: {}"), &[&e]))
                        }
                    }
                }
                Ok(None) => Err(String::new()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Msg::SignedIn(r));
            ctx.request_repaint();
        });
    }

    /// The saved sign-in from last time, checked against the API.
    fn restore_sign_in(&mut self, ctx: &egui::Context) {
        let Some(token) = std::fs::read_to_string(login::token_path()).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else { return };
        self.api.set_token(Some(token));
        self.signing_in = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = api.me().map_err(|e| {
                // Refused: the sign-in ran out. Anything else (offline): keep it for next time.
                if e.to_string().contains("401") {
                    api.set_token(None);
                    let _ = std::fs::remove_file(login::token_path());
                    tl("ログインの有効期限が切れました。もう一度ログインしてください").to_string()
                } else {
                    String::new()
                }
            });
            let _ = tx.send(Msg::SignedIn(r));
            ctx.request_repaint();
        });
    }

    fn sign_out(&mut self) {
        self.api.set_token(None);
        self.me = None;
        self.notes.clear();
        self.liked.clear();
        self.reposted.clear();
        self.marks_loaded = false;
        self.my_lists = None;
        self.menu = None;
        self.notes_open = false;
        self.notes_at = None;
        self.overview = None;
        self.overview_at = None;
        self.feed.clear();
        self.feed_at = None;
        self.feed_next = None;
        self.account_menu = false;
        let _ = std::fs::remove_file(login::token_path());
        // The sign-in window's cookies too, so the next sign-in asks again.
        let _ = std::fs::remove_dir_all(login::profile_dir());
        if matches!(self.view, View::Library(_)) {
            self.view = View::Search;
        }
    }

    /// The menu under the avatar: who's signed in, and Sign out.
    /// The list under the search box: search for it, then people/playlists/songs, then others' searches.
    fn suggest_popup(&mut self, ui: &mut egui::Ui, pill: Rect) {
        let ctx = ui.ctx().clone();
        let typed = self.query.trim().to_string();
        let (hits, qs) = match &self.sugg {
            // The last answer stays up while the next is on its way.
            Some((_, h, q)) => (h.clone(), q.clone()),
            None => (vec![], vec![]),
        };
        enum Pick {
            Search(String),
            Hit(Hit),
        }
        let mut pick = None;
        let w = pill.width();
        let sel = self.sugg_sel;
        let enter = std::mem::take(&mut self.sugg_enter);
        let mut idx = 0usize;
        let area = egui::Area::new(egui::Id::unique("search-suggest")).order(egui::Order::Foreground).fixed_pos(pos2(pill.left(), pill.bottom() + 6.0));
        let inner = area.show(&ctx, |ui| {
            egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, ink(20))).inner_margin(6).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(110) }).show(ui, |ui| {
                ui.set_width(w - 12.0);
                // A row; the one picked with ↑↓ lit, and Enter on it counts as a click.
                let mut row = |ui: &mut egui::Ui, h: f32| {
                    let (r, resp) = ui.allocate_exact_size(vec2(w - 12.0, h), Sense::click());
                    let me = idx;
                    idx += 1;
                    let picked = sel == Some(me);
                    if picked {
                        ui.painter().rect_filled(r, CornerRadius::same(8), ink(24));
                        ui.scroll_to_rect(r, None);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(8), ink(14));
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    (r, resp.clicked() || (picked && enter))
                };
                let (r, resp) = row(ui, 36.0);
                emoji::text(ui.painter(), pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, elide(&tlf(tl("「{}」を検索"), &[&typed]), w - 40.0, 13.5), bold(13.5), text());
                if resp {
                    pick = Some(Pick::Search(typed.clone()));
                }
                for h in &hits {
                    let (title, art, round, kind) = match h {
                        Hit::Card(c) => (c.title.clone(), c.artwork.clone(), c.round(), if c.round() { tl("ユーザー") } else { tl("プレイリスト") }),
                        Hit::Track(t) => (format!("{} - {}", t.title, t.artist), t.artwork.clone(), false, tl("曲")),
                    };
                    let (r, resp) = row(ui, 48.0);
                    let p = ui.painter().clone();
                    let a = Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), Vec2::splat(36.0));
                    let tex = self.art(&ctx, &art);
                    draw_art_rounded(&p, a, tex.as_ref(), if round { 18 } else { 4 });
                    emoji::text(&p, pos2(a.right() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, elide(&title, w - 150.0, 13.5), bold(13.5), text());
                    p.text(pos2(r.right() - 12.0, r.center().y), egui::Align2::RIGHT_CENTER, kind, FontId::proportional(11.5), faint());
                    if resp {
                        pick = Some(Pick::Hit(h.clone()));
                    }
                }
                for q in &qs {
                    let (r, resp) = row(ui, 32.0);
                    icon_search(ui.painter(), pos2(r.left() + 18.0, r.center().y), faint());
                    emoji::text(ui.painter(), pos2(r.left() + 36.0, r.center().y), egui::Align2::LEFT_CENTER, elide(q, w - 60.0, 13.5), FontId::proportional(13.5), text());
                    if resp {
                        pick = Some(Pick::Search(q.clone()));
                    }
                }
            })
        });
        self.sugg_rows = idx;
        if enter && pick.is_none() {
            // Enter with nothing under it: search for what's typed.
            pick = Some(Pick::Search(typed.clone()));
        }
        if pick.is_some() {
            self.sugg_sel = None;
        }
        match pick {
            Some(Pick::Search(q)) => {
                self.sugg_open = false;
                self.query = q.clone();
                self.sugg_asked = q.clone();
                self.search(&ctx, q, None);
            }
            Some(Pick::Hit(Hit::Card(c))) => {
                self.sugg_open = false;
                self.np_open = false;
                if !c.round() {
                    self.view = View::Home;
                }
                self.open_card(&ctx, c);
            }
            Some(Pick::Hit(Hit::Track(t))) => {
                self.sugg_open = false;
                self.queue = vec![t];
                self.play(&ctx, 0);
            }
            None => {
                if ui.input(|i| i.pointer.any_click()) && !inner.response.hovered() && !ui.rect_contains_pointer(pill) {
                    self.sugg_open = false;
                }
            }
        }
    }

    fn account_popup(&mut self, ui: &mut egui::Ui, av: Pos2) {
        let Some(me) = self.me.clone() else { return };
        let area = egui::Area::new(egui::Id::unique("account-menu")).order(egui::Order::Foreground).fixed_pos(pos2(av.x - 230.0, av.y + 24.0));
        let inner = area.show(ui.ctx(), |ui| {
            egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, ink(20))).inner_margin(14).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(110) }).show(ui, |ui| {
                ui.set_width(220.0);
                let (r, prof) = ui.allocate_exact_size(vec2(220.0, 46.0), Sense::click());
                let p = ui.painter().clone();
                if prof.hovered() {
                    p.rect_filled(r.expand(4.0), CornerRadius::same(8), ink(14));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let c = pos2(r.left() + 22.0, r.center().y);
                match me.avatar.clone().and_then(|u| self.image(ui.ctx(), &u, Kind::Thumb)) {
                    Some(t) => round_image(&p, &t, c, 21.0),
                    None => {
                        accent_disc(&p, c, 21.0);
                    }
                }
                emoji::text(&p, pos2(r.left() + 54.0, r.center().y - 8.0), egui::Align2::LEFT_CENTER, elide(&me.name, 160.0, 14.0), bold(14.0), text());
                emoji::text(&p, pos2(r.left() + 54.0, r.center().y + 11.0), egui::Align2::LEFT_CENTER, tlf(tl("フォロワー {}"), &[&fmt_count(me.followers)]), FontId::proportional(11.5), faint());
                ui.add_space(10.0);
                let (line, _) = ui.allocate_exact_size(vec2(220.0, 1.0), Sense::hover());
                ui.painter().rect_filled(line, 0, ink(16));
                ui.add_space(6.0);
                let (b, resp) = ui.allocate_exact_size(vec2(220.0, 34.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(b, CornerRadius::same(8), ink(14));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(pos2(b.left() + 10.0, b.center().y), egui::Align2::LEFT_CENTER, tl("ログアウト"), FontId::proportional(13.5), text());
                (resp.clicked(), prof.clicked())
            })
        });
        let (out, profile) = inner.inner.inner;
        if profile {
            // Their own page, as anyone's.
            self.account_menu = false;
            self.np_open = false;
            let ctx = ui.ctx().clone();
            self.open_artist(&ctx, me);
        } else if out {
            self.sign_out();
        } else if ui.input(|i| i.pointer.any_click()) && !inner.response.hovered() && !ui.rect_contains_pointer(Rect::from_center_size(av, Vec2::splat(34.0))) {
            self.account_menu = false;
        }
    }

    /// Opens a library page (or the feed), loading it.
    fn open_library(&mut self, ctx: &egui::Context, lib: Lib) {
        self.view = View::Library(lib);
        self.home_open = None;
        self.lib_tracks.clear();
        self.lib_cards.clear();
        self.lib_next = None;
        self.lib_loading = true;
        // Fetched a moment ago: show what's here rather than asking again.
        let fresh = |t: Option<Instant>| t.is_some_and(|t| t.elapsed().as_secs() < 180);
        if (lib == Lib::Overview && self.overview.is_some() && fresh(self.overview_at)) || (lib == Lib::Feed && !self.feed.is_empty() && fresh(self.feed_at)) {
            self.lib_loading = false;
            if lib == Lib::Feed {
                self.lib_next = self.feed_next.clone();
            }
            return;
        }
        match lib {
            Lib::Overview => self.overview_at = Some(Instant::now()),
            Lib::Feed => self.feed_at = Some(Instant::now()),
            _ => {}
        }
        if lib == Lib::Downloads {
            self.downloads = download::all();
            self.lib_loading = false;
            return;
        }
        let Some(me) = self.me.clone() else { return };
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let msg = match lib {
                Lib::Downloads => unreachable!(),
                Lib::Feed => api.feed(None).map(|(items, next)| Msg::Feed { items, next, append: false }),
                Lib::Overview => api.overview(me.id).map(Msg::Overview),
                Lib::Likes => api.likes(me.id).map(|page| Msg::Library { lib, page, append: false }),
                Lib::History => api.history().map(|tracks| Msg::Library { lib, page: Page { tracks, next: None }, append: false }),
                Lib::Playlists => api.library_lists(0).map(|cards| Msg::LibCards { lib, cards }),
                Lib::Albums => api.library_lists(1).map(|cards| Msg::LibCards { lib, cards }),
                Lib::Stations => api.library_lists(2).map(|cards| Msg::LibCards { lib, cards }),
                Lib::Following => api.following(me.id, 200).map(|cards| Msg::LibCards { lib, cards }),
            };
            let _ = tx.send(msg.unwrap_or_else(|e| Msg::Error(tlf(tl("読み込めませんでした: {}"), &[&e]))));
            ctx.request_repaint();
        });
    }

    fn library_more(&mut self, ctx: &egui::Context, lib: Lib) {
        let Some(next) = self.lib_next.take() else { return };
        self.lib_loading = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let msg = if lib == Lib::Feed {
                api.feed(Some(&next)).map(|(items, next)| Msg::Feed { items, next, append: true })
            } else {
                api.page(&next).map(|page| Msg::Library { lib, page, append: true })
            };
            let _ = tx.send(msg.unwrap_or_else(|e| Msg::Error(tlf(tl("読み込めませんでした: {}"), &[&e]))));
            ctx.request_repaint();
        });
    }

    /// The library (soundcloud.com/you/library): tabs, and the overview's rows or one tab's list.
    fn library_page(&mut self, ui: &mut egui::Ui, lib: Lib) {
        if lib == Lib::Feed {
            self.feed_page(ui);
            return;
        }
        if let Some(c) = self.home_open.clone() {
            self.card_list(ui, c);
            return;
        }
        let ctx = ui.ctx().clone();
        let mut play = None;
        let mut open: Option<Card> = None;
        let mut tab = None;
        let mut more = false;
        let mut play_likes = None;
        let mut play_dl: Option<usize> = None;
        let tracks = self.lib_tracks.clone();
        let cards = self.lib_cards.clone();
        let ov = self.overview.clone();
        egui::ScrollArea::vertical().id_salt(("lib", lib as u8)).auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            let (h, _) = ui.allocate_exact_size(vec2(full, 92.0), Sense::hover());
            let p = ui.painter().clone();
            emoji::text(&p, pos2(h.left() + PAD, h.top() + 28.0), egui::Align2::LEFT_CENTER, tl("ライブラリ"), bold(28.0), text());
            // Tabs, the active one underlined in orange.
            let mut x = h.left() + PAD;
            let ty = h.top() + 72.0;
            let signed_in = self.me.is_some();
            for (k, (t, label)) in LIB_TABS.iter().enumerate().filter(|(_, (t, _))| signed_in || *t == Lib::Downloads) {
                let label = &tl(label);
                let font = FontId::proportional(14.5);
                let w = p.layout_no_wrap(label.to_string(), font.clone(), text()).size().x;
                let r = Rect::from_min_max(pos2(x - 4.0, ty - 16.0), pos2(x + w + 4.0, ty + 18.0));
                let resp = ui.interact(r, ui.scope_id().with(("lib-tab", k)), Sense::click());
                let on = *t == lib;
                p.text(pos2(x, ty), egui::Align2::LEFT_CENTER, *label, if on { bold(14.5) } else { font }, if on || resp.hovered() { text() } else { dim() });
                if on {
                    p.rect_filled(Rect::from_min_max(pos2(x, ty + 14.0), pos2(x + w, ty + 16.0)), 0, accent());
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && !on {
                    tab = Some(*t);
                }
                x += w + 26.0;
            }
            p.rect_filled(Rect::from_min_max(pos2(h.left() + PAD, ty + 16.0), pos2(h.right() - PAD, ty + 17.0)), 0, ink(18));
            ui.add_space(14.0);
            match lib {
                Lib::Overview => {
                    if let Some(ov) = &ov {
                        let like_cards: Vec<Card> = ov.likes.iter().map(|t| Card { title: t.title.clone(), sub: t.artist.clone(), artwork: t.artwork.clone(), target: Target::System(vec![t.id]) }).collect();
                        let rows: [(&str, &Vec<Card>, Option<Lib>); 6] = [
                            (tl("最近再生した"), &ov.recent, None),
                            (tl("いいね"), &like_cards, Some(Lib::Likes)),
                            (tl("プレイリスト"), &ov.playlists, Some(Lib::Playlists)),
                            (tl("アルバム"), &ov.albums, Some(Lib::Albums)),
                            (tl("お気に入りのステーション"), &ov.stations, Some(Lib::Stations)),
                            (tl("フォロー中"), &ov.following, Some(Lib::Following)),
                        ];
                        for (title, list, all) in rows {
                            if list.is_empty() {
                                continue;
                            }
                            let (picked, see) = self.card_row(ui, &format!("lib-{title}"), title, "", list, all.is_some());
                            if see {
                                tab = all;
                            }
                            if let Some(i) = picked {
                                if all == Some(Lib::Likes) {
                                    play_likes = Some(i);
                                } else {
                                    open = list.get(i).cloned();
                                }
                            }
                            ui.add_space(14.0);
                        }
                    }
                }
                Lib::Likes | Lib::History => {
                    if !tracks.is_empty() {
                        let (r, _) = ui.allocate_exact_size(vec2(full, 48.0), Sense::hover());
                        if self.play_all_button(ui, Rect::from_min_size(pos2(r.left() + PAD, r.top() + 4.0), vec2(118.0, 36.0)), "lib-play") {
                            play = Some(0);
                        }
                    }
                    for (i, t) in tracks.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
                        let r = Rect::from_min_max(pos2(r.left() + PAD - 8.0, r.top() + 2.0), pos2(r.right() - PAD + 8.0, r.bottom() - 2.0));
                        if self.song_row(ui, r, t, ("lib", i), Some(i), true).clicked() {
                            play = Some(i);
                        }
                    }
                    if tracks.is_empty() && !self.lib_loading {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD);
                            ui.label(RichText::new(if lib == Lib::Likes { tl("いいねした曲はまだありません") } else { tl("再生履歴はまだありません") }).color(dim()));
                        });
                    }
                    if self.lib_next.is_some() && !self.lib_loading && ui.clip_rect().bottom() > ui.cursor().top() - 200.0 {
                        more = true;
                    }
                }
                Lib::Downloads => {
                    let list = self.downloads.clone();
                    {
                        let (r, _) = ui.allocate_exact_size(vec2(full, 48.0), Sense::hover());
                        let b = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 4.0), vec2(150.0, 36.0));
                        let resp = ui.interact(b, ui.scope_id().with("dl-folder"), Sense::click());
                        ui.painter().rect_filled(b, CornerRadius::same(18), ink(if resp.hovered() { 40 } else { 26 }));
                        ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, tl("フォルダを開く"), bold(13.0), text());
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            browse(download::folder());
                        }
                    }
                    for (i, e) in list.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(full, 56.0), Sense::hover());
                        let r = Rect::from_min_max(pos2(r.left() + PAD - 8.0, r.top() + 2.0), pos2(r.right() - PAD + 8.0, r.bottom() - 2.0));
                        let resp = ui.interact(r, ui.scope_id().with(("dl", i)), Sense::click());
                        let p = ui.painter().clone();
                        if resp.hovered() {
                            p.rect_filled(r, CornerRadius::same(6), ink(12));
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let art = Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 20.0), vec2(40.0, 40.0));
                        let tex = self.art(&ctx, &e.artwork);
                        draw_art_rounded(&p, art, tex.as_ref(), 4);
                        if resp.hovered() {
                            p.rect_filled(art, CornerRadius::same(4), Color32::from_black_alpha(120));
                            play_triangle(&p, art.center(), 7.0, Color32::WHITE);
                        }
                        let tx = art.right() + 14.0;
                        let tw = r.width() - 420.0;
                        emoji::text(&p, pos2(tx, r.center().y - 9.0), egui::Align2::LEFT_CENTER, elide(&e.title, tw, 14.0), FontId::proportional(14.0), text());
                        emoji::text(&p, pos2(tx, r.center().y + 10.0), egui::Align2::LEFT_CENTER, elide(&e.artist, tw, 12.5), FontId::proportional(12.5), dim());
                        let file = e.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                        emoji::text(&p, pos2(r.right() - 120.0, r.center().y), egui::Align2::RIGHT_CENTER, elide(&file, 260.0, 12.0), FontId::proportional(12.0), faint());
                        // Show the file in Explorer.
                        let fc = pos2(r.right() - 24.0, r.center().y);
                        let fr = ui.interact(Rect::from_center_size(fc, Vec2::splat(30.0)), ui.scope_id().with(("dl-show", i)), Sense::click());
                        if fr.hovered() {
                            p.circle_filled(fc, 15.0, ink(22));
                        }
                        glyph_icon(&p, fc, "open", if fr.hovered() { text() } else { dim() });
                        if fr.clicked() {
                            reveal(&e.path);
                        } else if resp.clicked() {
                            play_dl = Some(i);
                        }
                    }
                    if list.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD);
                            ui.label(RichText::new(tl("まだダウンロードした曲はありません。曲の「⋮」→「ダウンロード」で保存できます")).color(dim()));
                        });
                    }
                }
                _ => {
                    if let Some(i) = self.card_grid(ui, &cards) {
                        open = cards.get(i).cloned();
                    }
                    if cards.is_empty() && !self.lib_loading {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD);
                            ui.label(RichText::new(tl("まだ何もありません")).color(dim()));
                        });
                    }
                }
            }
            if self.lib_loading {
                let (r, _) = ui.allocate_exact_size(vec2(full, 48.0), Sense::hover());
                spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                ctx.request_repaint();
            }
            ui.add_space(24.0);
        });
        if let Some(t) = tab {
            self.open_library(&ctx, t);
            return;
        }
        if let Some(c) = open {
            self.open_card(&ctx, c);
        }
        // A download plays from SoundCloud, with the others after it.
        // A file with no song behind it (found in the folder) opens in the system's player.
        if let Some(e) = play_dl.and_then(|i| self.downloads.get(i)).filter(|e| e.id == 0) {
            browse(&e.path);
            play_dl = None;
        }
        if let Some(i) = play_dl {
            let want = self.downloads[i].id;
            let ids: Vec<u64> = self.downloads.iter().map(|e| e.id).filter(|id| *id != 0).collect();
            let i = ids.iter().position(|id| *id == want).unwrap_or(0);
            self.toast = Some((tl("読み込んでいます…").into(), Instant::now()));
            let (api, tx, c) = (self.api.clone(), self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(match api.card_tracks(&Target::System(ids.clone())) {
                    Ok(v) => {
                        let at = v.iter().position(|t| t.id == ids[i]).unwrap_or(0);
                        Msg::PlayList(v, at)
                    }
                    Err(e) => Msg::Toast(tlf(tl("再生できませんでした: {}"), &[&e])),
                });
                c.request_repaint();
            });
        }
        if let (Some(i), Some(ov)) = (play_likes, &self.overview) {
            self.queue = ov.likes.clone();
            self.play(&ctx, i);
        }
        if more {
            self.library_more(&ctx, lib);
        }
        if let Some(i) = play {
            self.queue = self.lib_tracks.clone();
            self.play(&ctx, i);
        }
    }

    /// A track's waveform (0..1 heights), fetched once.
    fn wave(&mut self, ctx: &egui::Context, url: &str) -> Option<Vec<f32>> {
        if let Some(w) = self.waves.get(url) {
            return w.clone();
        }
        self.waves.insert(url.to_string(), None);
        let (api, tx, ctx, url) = (self.api.clone(), self.tx.clone(), ctx.clone(), url.to_string());
        std::thread::spawn(move || {
            let data = api.waveform(&url, 180).ok();
            let _ = tx.send(Msg::Wave { url, data });
            ctx.request_repaint();
        });
        None
    }

    /// The feed, as soundcloud.com/feed: who posted or reposted, the cover, a waveform.
    fn feed_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let items: Vec<FeedItem> = self.feed.iter().filter(|f| self.feed_reposts || !f.repost).cloned().collect();
        let now = self.current.and_then(|i| self.queue.get(i)).map(|t| t.id);
        let pos = self.song.as_ref().map_or(0.0, |s| s.position() as f32);
        let mut play = None;
        let mut pause = false;
        let mut more = false;
        let mut flip = false;
        let mut open_user: Option<User> = None;
        egui::ScrollArea::vertical().id_salt("feed").auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            let (h, _) = ui.allocate_exact_size(vec2(full, 84.0), Sense::hover());
            let p = ui.painter().clone();
            emoji::text(&p, pos2(h.left() + PAD, h.top() + 28.0), egui::Align2::LEFT_CENTER, tl("フィード"), bold(28.0), text());
            emoji::text(&p, pos2(h.left() + PAD, h.top() + 60.0), egui::Align2::LEFT_CENTER, tl("フォロー中の人の新しい投稿"), FontId::proportional(13.0), dim());
            // The Reposts switch.
            let sw = Rect::from_min_size(pos2(h.right() - PAD - 38.0, h.top() + 18.0), vec2(38.0, 22.0));
            let resp = ui.interact(sw.expand2(vec2(80.0, 4.0)), ui.scope_id().with("feed-rp"), Sense::click());
            p.rect_filled(sw, CornerRadius::same(11), if self.feed_reposts { accent() } else { ink(40) });
            p.circle_filled(pos2(if self.feed_reposts { sw.right() - 11.0 } else { sw.left() + 11.0 }, sw.center().y), 8.0, Color32::WHITE);
            p.text(pos2(sw.left() - 10.0, sw.center().y), egui::Align2::RIGHT_CENTER, tl("リポスト"), FontId::proportional(13.0), dim());
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            flip = resp.clicked();
            for (i, it) in items.iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(vec2(full, 214.0), Sense::hover());
                let p = ui.painter().clone();
                let left = row.left() + PAD;
                // Who, and when.
                let ac = pos2(left + 13.0, row.top() + 16.0);
                match it.by_avatar.clone().and_then(|u| self.image(&ctx, &u, Kind::Thumb)) {
                    Some(t) => round_image(&p, &t, ac, 13.0),
                    None => {
                        p.circle_filled(ac, 13.0, ink(30));
                    }
                }
                let verb = if it.repost { tl("がリポストしました") } else { tl("が曲を投稿しました") };
                let r = emoji::text(&p, pos2(left + 34.0, ac.y), egui::Align2::LEFT_CENTER, elide(&it.by, 260.0, 13.0), bold(13.0), text());
                // Their photo and name go to their page.
                let who = ui.interact(Rect::from_min_max(pos2(left, ac.y - 13.0), pos2(r.right(), ac.y + 13.0)), ui.scope_id().with(("feed-by", i)), Sense::click());
                if who.hovered() {
                    p.line_segment([pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0, text()));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if who.clicked() {
                    open_user = Some(it.by_user.clone());
                }
                let r = p.text(pos2(r.right() + 2.0, ac.y), egui::Align2::LEFT_CENTER, verb, FontId::proportional(13.0), dim());
                p.text(pos2(r.right() + 10.0, ac.y), egui::Align2::LEFT_CENTER, ago(&it.at), FontId::proportional(12.0), faint());
                let act = self.wave_card(ui, row, row.top() + 40.0, &it.track, ("feed", i), now, pos, None);
                if act.0 {
                    play = Some(i);
                }
                pause |= act.1;
                if act.2.is_some() {
                    open_user = act.2;
                }
            }
            if items.is_empty() && !self.lib_loading {
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    ui.label(RichText::new(tl("フィードに投稿がありません。アーティストをフォローすると、ここに新しい曲が届きます")).color(dim()));
                });
            }
            if self.lib_next.is_some() && !self.lib_loading && ui.clip_rect().bottom() > ui.cursor().top() - 300.0 {
                more = true;
            }
            if self.lib_loading {
                let (r, _) = ui.allocate_exact_size(vec2(full, 48.0), Sense::hover());
                spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                ctx.request_repaint();
            }
            ui.add_space(24.0);
        });
        if let Some(u) = open_user.filter(|u| u.id != 0) {
            self.open_artist(ui.ctx(), u);
        }
        if flip {
            self.feed_reposts = !self.feed_reposts;
        }
        if pause {
            self.toggle_pause();
        }
        if let Some(i) = play {
            self.queue = items.iter().map(|f| f.track.clone()).collect();
            self.play(&ctx, i);
        }
        if more {
            self.library_more(&ctx, Lib::Feed);
        }
    }

    /// One song as soundcloud.com lists it (feed, profiles, search): the cover, a round play
    /// button, artist and title, the genre, the waveform orange as far as it's played, and the
    /// counts. `ago` puts when it was posted top right. Says (play it, pause, open this user).
    #[allow(clippy::too_many_arguments)]
    fn wave_card(&mut self, ui: &mut egui::Ui, row: Rect, art_top: f32, t: &Track, salt: (&str, usize), now: Option<u64>, pos: f32, ago_at: Option<&str>) -> (bool, bool, Option<User>) {
        let ctx = ui.ctx().clone();
        let (mut play, mut pause, mut open_user) = (false, false, None);
        self.load_marks(&ctx);
        let p = ui.painter().clone();
        let left = row.left() + PAD;
        // The cover with a play button.
        let art = Rect::from_min_size(pos2(left, art_top), Vec2::splat(150.0));
        let tex = self.art_m(&ctx, &t.artwork);
        draw_art_rounded(&p, art, tex.as_ref(), 4);
        // The cover: plays it (if it isn't already) and opens Now playing.
        let cr = ui.interact(art, ui.scope_id().with((salt.0, "art", salt.1)), Sense::click());
        if cr.hovered() {
            p.rect_filled(art, CornerRadius::same(4), Color32::from_black_alpha(40));
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if cr.clicked() {
            if now != Some(t.id) {
                play = true;
            } else if self.paused {
                self.toggle_pause();
            }
            self.np_open = true;
        }
        let bx = art.right() + 18.0;
        let pc = pos2(bx + 22.0, art.top() + 22.0);
        let pr = ui.interact(Rect::from_center_size(pc, Vec2::splat(44.0)), ui.scope_id().with((salt.0, "play", salt.1)), Sense::click());
        let playing = now == Some(t.id) && !self.paused;
        p.circle_filled(pc, 22.0, if pr.hovered() { faint() } else { text() });
        if playing {
            for dx in [-4.5f32, 4.5] {
                p.rect_filled(Rect::from_center_size(pc + vec2(dx, 0.0), vec2(4.5, 15.0)), 1, bg());
            }
        } else {
            play_triangle(&p, pc, 8.0, bg());
        }
        if pr.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if pr.clicked() {
            if now == Some(t.id) {
                pause = true;
            } else {
                play = true;
            }
        }
        // Artist and title, the genre on the right.
        let tx = pc.x + 34.0;
        let right = row.right() - PAD;
        let ar = emoji::text(&p, pos2(tx, pc.y - 10.0), egui::Align2::LEFT_CENTER, elide(&t.artist, right - tx - 140.0, 12.5), FontId::proportional(12.5), dim());
        let aresp = ui.interact(ar, ui.scope_id().with((salt.0, "feed-artist", salt.1)), Sense::click());
        if aresp.hovered() {
            p.line_segment([pos2(ar.left(), ar.bottom()), pos2(ar.right(), ar.bottom())], Stroke::new(1.0, dim()));
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if aresp.clicked() {
            open_user = Some(t.uploader.clone());
        }
        let tr = emoji::text(&p, pos2(tx, pc.y + 10.0), egui::Align2::LEFT_CENTER, elide(&t.title, right - tx - 140.0, 15.0), bold(15.0), text());
        let tresp = ui.interact(tr, ui.scope_id().with((salt.0, "feed-t", salt.1)), Sense::click());
        if tresp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if tresp.clicked() {
            play = true;
        }
        if !t.genre.is_empty() {
            let g = format!("# {}", t.genre);
            let gw = p.layout_no_wrap(g.clone(), FontId::proportional(12.0), text()).size().x;
            let gr = Rect::from_min_size(pos2(right - gw - 20.0, pc.y + 2.0 - 12.0 + if ago_at.is_some() { 14.0 } else { 0.0 }), vec2(gw + 20.0, 24.0));
            p.rect_filled(gr, CornerRadius::same(12), ink(22));
            p.text(gr.center(), egui::Align2::CENTER_CENTER, g, FontId::proportional(12.0), text());
        }
        // The waveform, orange as far as it's played.
        let wr = Rect::from_min_max(pos2(bx, art.top() + 58.0), pos2(right, art.top() + 118.0));
        let dur = (t.duration_ms as f32 / 1000.0).max(1.0);
        // Clicking or dragging along it moves there (as soundcloud.com); in a song that isn't
        // playing, it starts there.
        let wresp = ui.interact(wr, ui.scope_id().with((salt.0, "feed-w", salt.1)), Sense::click_and_drag());
        if wresp.hovered() || wresp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let mut frac = if now == Some(t.id) { (pos / dur).clamp(0.0, 1.0) } else { 0.0 };
        if let Some(m) = wresp.interact_pointer_pos().filter(|_| wresp.clicked() || wresp.dragged() || wresp.drag_stopped()) {
            let f = ((m.x - wr.left()) / wr.width()).clamp(0.0, 1.0);
            if now == Some(t.id) {
                frac = f;
                if let Some(sg) = &self.song {
                    sg.seek((f * dur) as f64);
                }
            } else if wresp.clicked() || wresp.drag_stopped() {
                play = true;
                self.seek_on_start = Some((t.id, (f * dur) as f64));
            }
        }
        // Where the pointer is, a faint mark (as the site's hover).
        let hover_x = wresp.hover_pos().map(|m| m.x);
        let mid = wr.top() + wr.height() * 0.72;
        let data = t.waveform.clone().and_then(|u| self.wave(&ctx, &u));
        let n = (wr.width() / 3.0) as usize;
        for k in 0..n {
            let x = wr.left() + k as f32 * 3.0;
            let v = data.as_ref().map_or(0.08, |d| d[(k * d.len() / n.max(1)).min(d.len() - 1)]).max(0.04);
            let on = (k as f32 / n as f32) < frac;
            let col = if on { accent() } else { ink(150) };
            let refl = if on { accent_a(90) } else { ink(50) };
            p.rect_filled(Rect::from_min_max(pos2(x, mid - v * (mid - wr.top())), pos2(x + 2.0, mid)), 0, col);
            p.rect_filled(Rect::from_min_max(pos2(x, mid + 1.0), pos2(x + 2.0, mid + 1.0 + v * (wr.bottom() - mid))), 0, refl);
        }
        if let Some(hx) = hover_x {
            p.rect_filled(Rect::from_min_max(pos2(hx - 0.5, wr.top()), pos2(hx + 0.5, wr.bottom())), 0, ink(140));
        }
        let len = fmt_time(dur as f64);
        let lw = p.layout_no_wrap(len.clone(), FontId::proportional(11.0), text()).size().x;
        let lr = Rect::from_min_size(pos2(wr.right() - lw - 8.0, mid - 16.0), vec2(lw + 8.0, 15.0));
        p.rect_filled(lr, 2, Color32::from_black_alpha(170));
        p.text(lr.center(), egui::Align2::CENTER_CENTER, len, FontId::proportional(11.0), dim());
        // soundcloud.com's buttons under the waveform: like and repost with their counts,
        // share, copy the link, and ⋯ (the song's menu); plays and comments at the right.
        let by = art.bottom() - 15.0;
        let mut x = bx;
        let liked = self.liked.contains(&t.id);
        let reposted = self.reposted.contains(&t.id);
        let font = bold(13.0);
        let mut picked: Option<&str> = None;
        let buttons: [(&str, Option<u64>, bool); 4] = [("like", Some(t.likes), liked), ("repost", Some(t.reposts), reposted), ("copy", None, false), ("more", None, false)];
        for (key, count, on) in buttons {
            let label = count.filter(|n| *n > 0).map(fmt_count);
            let tw = label.as_ref().map_or(0.0, |l| p.layout_no_wrap(l.clone(), font.clone(), text()).size().x);
            let w = if label.is_some() { 32.0 + tw + 10.0 } else { 40.0 };
            let r = Rect::from_min_size(pos2(x, by), vec2(w, 30.0));
            let resp = ui.interact(r, ui.scope_id().with((salt.0, key, salt.1)), Sense::click());
            let menu_open = key == "more" && self.menu.as_ref().is_some_and(|(m, _)| m.id == t.id);
            p.rect_filled(r, CornerRadius::same(4), ink(if resp.hovered() || menu_open { 30 } else { 16 }));
            let col = if on || (key == "more" && menu_open) { accent() } else { text() };
            let ic = pos2(if label.is_some() { r.left() + 17.0 } else { r.center().x }, r.center().y);
            match key {
                "like" => {
                    if on {
                        heart_filled(&p, ic, col);
                    } else {
                        icon_heart_small(&p, ic, col);
                    }
                }
                "repost" => icon_repost(&p, ic, col),
                "copy" => icon_copy(&p, ic, col),
                _ => {
                    for dx in [-5.0, 0.0, 5.0] {
                        p.circle_filled(ic + vec2(dx, 0.0), 1.6, col);
                    }
                }
            }
            if let Some(l) = label {
                p.text(pos2(r.left() + 30.0, r.center().y), egui::Align2::LEFT_CENTER, l, font.clone(), col);
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                picked = Some(key);
                if key == "more" {
                    if menu_open {
                        self.menu = None;
                    } else {
                        self.menu = Some((t.clone(), pos2(r.center().x, r.bottom())));
                        self.menu_lists = false;
                        self.menu_opened = ui.input(|i| i.time);
                        self.load_marks(&ctx);
                    }
                }
            }
            x += w + 10.0;
        }
        match picked {
            Some("like") => self.track_action(&ctx, t.clone(), if liked { "いいねを取り消す" } else { "いいね" }),
            Some("repost") => self.track_action(&ctx, t.clone(), if reposted { "リポストを取り消す" } else { "リポスト" }),
            Some("copy") => self.track_action(&ctx, t.clone(), "リンクをコピー"),
            _ => {}
        }
        // Plays and comments.
        let cy = by + 15.0;
        let mut rx = right;
        if t.comments > 0 {
            let r = p.text(pos2(rx, cy), egui::Align2::RIGHT_CENTER, fmt_count(t.comments), FontId::proportional(12.5), dim());
            icon_comment(&p, pos2(r.left() - 10.0, cy), dim());
            rx = r.left() - 26.0;
        }
        let r = p.text(pos2(rx, cy), egui::Align2::RIGHT_CENTER, fmt_count(t.plays), FontId::proportional(12.5), dim());
        play_triangle(&p, pos2(r.left() - 9.0, cy), 4.5, dim());
        p.rect_filled(Rect::from_min_max(pos2(left, row.bottom() - 1.0), pos2(right, row.bottom())), 0, ink(10));
        if let Some(at) = ago_at.filter(|a| !a.is_empty()) {
            p.text(pos2(row.right() - PAD, art_top - 2.0), egui::Align2::RIGHT_TOP, ago(at), FontId::proportional(12.0), faint());
        }
        (play, pause, open_user)
    }

    /// The ⋮ button at a row's right end; opens the song's menu there.
    fn dots_button(&mut self, ui: &mut egui::Ui, c: Pos2, t: &Track, salt: impl std::hash::Hash + std::fmt::Debug, show: bool) {
        let open = self.menu.as_ref().is_some_and(|(m, _)| m.id == t.id);
        let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), ui.scope_id().with(("dots", salt)), Sense::click());
        if !(show || open || resp.hovered()) {
            return;
        }
        let p = ui.painter();
        if resp.hovered() || open {
            p.circle_filled(c, 15.0, ink(22));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        for dy in [-5.0, 0.0, 5.0] {
            p.circle_filled(c + vec2(0.0, dy), 1.7, text());
        }
        if resp.clicked() {
            if open {
                self.menu = None;
            } else {
                self.menu = Some((t.clone(), c));
                self.menu_lists = false;
                self.menu_opened = ui.input(|i| i.time);
                self.load_marks(ui.ctx());
            }
        }
    }

    /// One of a song's actions, from its ⋯ menu or now playing's.
    /// Downloading is only offered where SoundCloud's own site offers it: the uploader allows
    /// it, or it's the signed-in account's own upload.
    fn can_download(&self, t: &Track) -> bool {
        !t.permalink.is_empty() && (t.downloadable || self.me.as_ref().is_some_and(|m| m.id != 0 && m.id == t.uploader.id))
    }

    fn track_action(&mut self, ctx: &egui::Context, t: Track, label: &str) {
        let ctx2 = ctx.clone();
        let liked = self.liked.contains(&t.id);
        let reposted = self.reposted.contains(&t.id);
        let me = self.me.as_ref().map_or(0, |u| u.id);
        let id = t.id;
        let label = i18n::source(label);
        match label {
            "いいね" | "いいねを取り消す" => {
                let on = !liked;
                self.open_on_site(&t.permalink, if on { tl("いいね") } else { tl("いいねの取り消し") });
            }
            "リポスト" | "リポストを取り消す" => {
                let on = !reposted;
                self.open_on_site(&t.permalink, if on { tl("リポスト") } else { tl("リポストの取り消し") });
            }
            "プレイリストに追加" => {
                self.open_on_site(&t.permalink, tl("プレイリストへの追加"));
            }
            "リンクをコピー" => {
                ctx2.copy_text(t.permalink.clone());
                self.toast = Some((tl("リンクをコピーしました").into(), Instant::now()));
            }
            "ダウンロード" if self.can_download(&t) => {
                let dir = download::folder();
                let tr = t.clone();
                self.toast = Some((tl("ダウンロードしています…").into(), Instant::now()));
                let (api, tx, c) = (self.api.clone(), self.tx.clone(), ctx2.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Toast(match download::track(&api.http, &tr.permalink, api.token(), &dir) {
                        Ok(p) => {
                            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                            download::remember(download::Entry { id: tr.id, title: tr.title.clone(), artist: tr.artist.clone(), artwork: tr.artwork.clone(), path: p.clone(), at });
                            tlf(tl("ダウンロードしました: {}"), &[&p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())])
                        }
                        Err(e) => tlf(tl("ダウンロードできませんでした: {}"), &[&e]),
                    }));
                    c.request_repaint();
                });
            }
            "次に再生" => {
                let at = self.current.map_or(self.queue.len(), |i| i + 1).min(self.queue.len());
                self.queue.insert(at, t.clone());
                if self.current.is_none() {
                    self.play(&ctx2, at);
                } else {
                    self.toast = Some((tl("次に再生します").into(), Instant::now()));
                }
            }
            "再生キューに追加" => {
                self.queue.push(t.clone());
                if self.current.is_none() {
                    let n = self.queue.len() - 1;
                    self.play(&ctx2, n);
                } else {
                    self.toast = Some((tl("再生キューに追加しました").into(), Instant::now()));
                }
            }
            "ステーションを開始" => {
                self.toast = Some((tl("ステーションを読み込んでいます…").into(), Instant::now()));
                let (api, tx, c) = (self.api.clone(), self.tx.clone(), ctx2.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(match api.card_tracks(&Target::SystemUrn(format!("soundcloud:system-playlists:track-stations:{id}"))) {
                        Ok(v) if !v.is_empty() => Msg::Station(v),
                        Ok(_) => Msg::Toast(tl("この曲のステーションはありません").into()),
                        Err(e) => Msg::Toast(tlf(tl("ステーションを開けませんでした: {}"), &[&e])),
                    });
                    c.request_repaint();
                });
            }
            "アーティストへ移動" => self.open_artist(&ctx2, t.uploader.clone()),
            _ => {}
        }
        let _ = me;
    }

    /// Which tracks the account liked and reposted, fetched once (when a menu first opens).
    fn load_marks(&mut self, ctx: &egui::Context) {
        if self.me.is_none() || self.marks_loaded {
            return;
        }
        self.marks_loaded = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Ok((l, r)) = api.liked_reposted() {
                let _ = tx.send(Msg::Marks(l, r));
                ctx.request_repaint();
            }
        });
    }

    /// Runs one of the menu's actions off the UI thread; `done` is said when it worked.
    fn act(&mut self, ctx: &egui::Context, done: String, f: impl FnOnce(&Api) -> anyhow::Result<()> + Send + 'static) {
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(match f(&api) {
                Ok(()) => Msg::Toast(done),
                Err(e) => Msg::Toast(tlf(tl("できませんでした: {}"), &[&e])),
            });
            ctx.request_repaint();
        });
    }

    /// Likes, reposts and playlist edits are refused to anything but a browser (SoundCloud's
    /// bot check), so these open the song's page in the browser to be done there.
/// Language and theme as set, for this frame: the colours and egui's own look follow.
    fn apply_appearance(&mut self, ctx: &egui::Context) {
        i18n::set(self.lang);
        let want = match self.theme {
            1 => true,
            2 => false,
            _ => ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Light),
        };
        use std::sync::atomic::Ordering::Relaxed;
        let second = self.accent2_v.unwrap_or_else(|| auto_second(self.accent_v));
        let changed = want != light()
            || DARK_I.load(Relaxed) != self.dark_i
            || ACCENT.load(Relaxed) != self.accent_v
            || ACCENT2.load(Relaxed) != second
            || GRADIENT.load(Relaxed) != self.gradient;
        if changed {
            LIGHT.store(want, Relaxed);
            DARK_I.store(self.dark_i, Relaxed);
            ACCENT.store(self.accent_v, Relaxed);
            ACCENT2.store(second, Relaxed);
            GRADIENT.store(self.gradient, Relaxed);
            set_visuals(ctx);
        }
    }

    fn save_prefs(&self) {
        let theme = ["system", "light", "dark"][self.theme.min(2)];
        let onoff = |b: bool| if b { "on" } else { "off" };
        let accent = ACCENTS.iter().find(|a| a.1 == self.accent_v).map_or_else(|| format!("#{:06x}", self.accent_v), |a| a.0.to_string());
        let accent2 = self.accent2_v.map_or_else(|| "auto".to_string(), |v| format!("#{v:06x}"));
        let look = format!("dark={}\naccent={accent}\naccent2={accent2}\ngradient={}\n", DARK[self.dark_i.min(DARK.len() - 1)].key, onoff(self.gradient));
        let _ = std::fs::write(prefs_path(), look + &format!("theme={theme}\nlang={}\ndiscord={}\ndiscord_hide_paused={}\nmini={}\nspeed={}\neq={}\nxfade={}\nautoplay={}\nwave_comments={}\nwave={}\n", self.lang.code(), onoff(self.discord_on), onoff(self.discord_hide_paused), if self.mini_square { "square" } else { "wide" }, self.speed_i, self.eq_i, self.xfade_i, onoff(self.related_on), onoff(self.wave_comments), onoff(self.wave_on)));
    }

    /// The dark palettes, the accent colour and the gradient, in settings. True if changed.
    fn look_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let hand = |ui: &egui::Ui, r: &egui::Response| {
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        };
        // Dark palettes: a small picture of each.
        ui.add_space(16.0);
        ui.label(RichText::new(tl("ダークテーマの色")).size(14.0).color(dim()));
        ui.add_space(6.0);
        let (row, _) = ui.allocate_exact_size(vec2(420.0, 74.0), Sense::hover());
        let gap = 8.0;
        let w = (row.width() - gap * (DARK.len() as f32 - 1.0)) / DARK.len() as f32;
        for (i, d) in DARK.iter().enumerate() {
            let card = Rect::from_min_size(pos2(row.left() + i as f32 * (w + gap), row.top()), vec2(w, 52.0));
            let resp = ui.interact(card, ui.id().with(("dark-card", i)), Sense::click());
            hand(ui, &resp);
            let p = ui.painter();
            p.rect_filled(card, 10, rgb(d.bg));
            // a menu, two lines of text and an accent bar, in that palette
            let menu = Rect::from_min_size(card.min + vec2(8.0, 8.0), vec2(w * 0.42, 36.0));
            p.rect_filled(menu, 5, rgb(d.menu));
            p.rect_filled(Rect::from_min_size(menu.min + vec2(w * 0.48, 4.0), vec2(w * 0.36, 4.0)), 2, rgb(d.text));
            p.rect_filled(Rect::from_min_size(menu.min + vec2(w * 0.48, 13.0), vec2(w * 0.26, 4.0)), 2, rgb(d.dim));
            accent_bar(p, Rect::from_min_size(menu.min + vec2(w * 0.48, 26.0), vec2(w * 0.36, 3.0)), 1);
            let on = self.dark_i == i;
            let stroke = if on { Stroke::new(2.0, accent()) } else if resp.hovered() { Stroke::new(1.0, ink(90)) } else { Stroke::new(1.0, ink(30)) };
            p.rect_stroke(card, 10, stroke, egui::StrokeKind::Inside);
            p.text(pos2(card.center().x, card.bottom() + 12.0), egui::Align2::CENTER_CENTER, tl(d.name), FontId::proportional(12.0), if on { text() } else { dim() });
            if resp.clicked() && !on {
                self.dark_i = i;
                changed = true;
            }
        }
        // Accent colours, and one of your own.
        ui.add_space(14.0);
        ui.label(RichText::new(tl("アクセントカラー")).size(14.0).color(dim()));
        ui.add_space(6.0);
        let preset = ACCENTS.iter().position(|a| a.1 == self.accent_v);
        let (row, _) = ui.allocate_exact_size(vec2(420.0, 34.0), Sense::hover());
        let n = ACCENTS.len() + 1;
        let step = row.width() / n as f32;
        for i in 0..n {
            let c = pos2(row.left() + step * (i as f32 + 0.5), row.center().y);
            let hit = Rect::from_center_size(c, vec2(32.0, 32.0));
            let custom = i == ACCENTS.len();
            let tip = if custom { tl("好きな色") } else { tl(["オレンジ", "ピンク", "レッド", "バイオレット", "ブルー", "シアン", "グリーン", "イエロー"][i]) };
            let resp = ui.interact(hit, ui.id().with(("accent", i)), Sense::click()).on_hover_text(tip);
            hand(ui, &resp);
            let p = ui.painter();
            let on = if custom { preset.is_none() } else { preset == Some(i) };
            if custom {
                // a colour wheel
                let k = 12;
                for j in 0..k {
                    let a0 = j as f32 / k as f32 * std::f32::consts::TAU;
                    let a1 = (j + 1) as f32 / k as f32 * std::f32::consts::TAU;
                    let col = egui::ecolor::Hsva::new(j as f32 / k as f32, 0.85, 1.0, 1.0);
                    p.add(egui::Shape::convex_polygon(vec![c, c + vec2(a0.cos(), a0.sin()) * 12.0, c + vec2(a1.cos(), a1.sin()) * 12.0], Color32::from(col), Stroke::NONE));
                }
                if on {
                    p.circle_filled(c, 6.0, accent());
                }
            } else {
                p.circle_filled(c, 12.0, hex_col(ACCENTS[i].1));
            }
            if on {
                p.circle_stroke(c, 15.5, Stroke::new(2.0, text()));
            } else if resp.hovered() {
                p.circle_stroke(c, 15.5, Stroke::new(1.0, ink(90)));
            }
            if resp.clicked() {
                if custom {
                    if preset.is_some() {
                        self.accent_edit = format!("#{:06x}", self.accent_v);
                    }
                } else if !on {
                    self.accent_v = ACCENTS[i].1;
                    changed = true;
                }
            }
        }
        if preset.is_none() || !self.accent_edit.is_empty() {
            changed |= colour_code(ui, tl("カラーコード"), &mut self.accent_edit, &mut |v| self.accent_v = v.unwrap_or(self.accent_v));
            if ACCENTS.iter().any(|a| a.1 == self.accent_v) && parse_hex(&self.accent_edit) != Some(self.accent_v) {
                self.accent_edit.clear();
            }
        }
        // The gradient.
        ui.add_space(8.0);
        changed |= background::toggle(ui, tl("グラデーション"), tl("再生バーやボタンを2色のグラデーションにします"), &mut self.gradient, true);
        if self.gradient {
            if self.accent2_edit.is_empty() {
                if let Some(v) = self.accent2_v {
                    self.accent2_edit = format!("#{v:06x}");
                }
            }
            let mut v2 = self.accent2_v;
            let typed = colour_code(ui, tl("2色目（空欄なら自動）"), &mut self.accent2_edit, &mut |v| v2 = v);
            if typed {
                self.accent2_v = v2;
                changed = true;
            }
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(420.0, 8.0), Sense::hover());
            accent_bar(ui.painter(), r, 4);
        }
        changed
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("settings-dialog"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(24)).stroke(Stroke::new(1.0, ink(16))));
        let mut changed = false;
        let resp = modal.show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(tl("設定")).font(bold(22.0)).color(text()));
            let max_h = (ctx.content_rect().height() - 190.0).max(200.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(420.0);
            ui.add_space(18.0);
            ui.label(RichText::new(tl("テーマ")).size(14.0).color(dim()));
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(420.0, 34.0), Sense::hover());
            let mut th = self.theme;
            if background::segmented(ui, r, &[tl("デバイスに合わせる"), tl("ライト"), tl("ダーク")], &mut th, "set-theme") {
                self.theme = th;
                changed = true;
            }
            changed |= self.look_settings(ui);
            ui.add_space(18.0);
            ui.label(RichText::new(tl("言語")).size(14.0).color(dim()));
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(420.0, 34.0), Sense::hover());
            let mut li = i18n::Lang::ALL.iter().position(|l| *l == self.lang).unwrap_or(0);
            let labels: Vec<&str> = i18n::Lang::ALL.iter().map(|l| l.label()).collect();
            if background::segmented(ui, r, &labels, &mut li, "set-lang") {
                self.lang = i18n::Lang::ALL[li];
                changed = true;
            }
            ui.add_space(18.0);
            ui.label(RichText::new("Discord").size(14.0).color(dim()));
            ui.add_space(2.0);
            changed |= background::toggle(ui, tl("Discord に表示する"), tl("再生中の曲を Discord のプロフィールに出します"), &mut self.discord_on, true);
            changed |= background::toggle(ui, tl("一時停止中は表示を消す"), tl("止めている間は Discord に何も出しません"), &mut self.discord_hide_paused, self.discord_on);
            ui.add_space(18.0);
            ui.label(RichText::new(tl("ミニプレイヤー")).size(14.0).color(dim()));
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(420.0, 34.0), Sense::hover());
            let mut mi = self.mini_square as usize;
            if background::segmented(ui, r, &[tl("横長"), tl("正方形")], &mut mi, "set-mini") {
                self.mini_square = mi == 1;
                changed = true;
                if self.mini {
                    self.set_mini(ctx, true);
                }
            }
            ui.add_space(10.0);
            self.mini_preview(ui);
            });
            ui.add_space(22.0);
            // At the right edge, under the rows above.
            ui.allocate_ui_with_layout(vec2(420.0, 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill_button(ui, tl("完了"), true).clicked() {
                    self.settings_open = false;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let r = ui.add(egui::Label::new(RichText::new(tl("デバッグ情報をコピー")).size(12.5).color(dim()).underline()).sense(Sense::click()));
                    if r.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if r.on_hover_text(tl("表示がおかしいときに、これを送ってください")).clicked() {
                        ctx.copy_text(debug_info(self.hwnd, ctx));
                        self.toast = Some((tl("デバッグ情報をコピーしました").into(), Instant::now()));
                    }
                });
            });
        });
        if resp.should_close() {
            self.settings_open = false;
        }
        if changed {
            self.save_prefs();
            self.apply_appearance(ctx);
        }
    }

fn update_dialog(&mut self, ctx: &egui::Context) {
        if !self.update_open {
            return;
        }
        let Some(r) = self.update.clone() else { return };
        let version = r.version.clone();
        let modal = egui::Modal::new(egui::Id::unique("update-dialog"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(24)).stroke(Stroke::new(1.0, ink(16))));
        let resp = modal.show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(tlf(tl("SoundPuff v{} があります"), &[&r.version])).font(bold(20.0)).color(text()));
            ui.add_space(4.0);
            ui.label(RichText::new(tlf(tl("今のバージョン: v{}"), &[&update::current()])).size(13.0).color(dim()));
            // What's new: each version's points, newest first.
            let lang = crate::i18n::code();
            let groups: Vec<(String, Vec<String>)> = r.notes.iter().map(|(v, n)| (v.clone(), update::points(n, lang))).filter(|(_, p)| !p.is_empty()).collect();
            if !groups.is_empty() {
                ui.add_space(16.0);
                egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, (v, pts)) in groups.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(12.0);
                        }
                        let head = if i == 0 { tlf(tl("v{} の新しいところ"), &[v]) } else { format!("v{v}") };
                        ui.label(RichText::new(head).font(bold(13.0)).color(accent()));
                        ui.add_space(6.0);
                        for p in pts {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (dot, _) = ui.allocate_exact_size(vec2(6.0, 19.0), Sense::hover());
                                ui.painter().circle_filled(pos2(dot.center().x, dot.top() + 10.0), 3.0, accent());
                                ui.add(egui::Label::new(RichText::new(p).size(13.5).color(text())).wrap());
                            });
                            ui.add_space(4.0);
                        }
                    }
                });
            }
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                if self.updating {
                    let (sr, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    spinner(ui.painter(), sr.center(), ui.input(|i| i.time) as f32);
                    ui.label(RichText::new(tl("ダウンロードしています…")).color(dim()));
                    ui.ctx().request_repaint();
                } else {
                    if pill_button(ui, tl("再起動して更新"), true).clicked() {
                        self.updating = true;
                        let (http, tx, ctx) = (self.api.http.clone(), self.tx.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(match update::install(&http, &r) {
                                Ok(()) => Msg::UpdateGo,
                                Err(e) => {
                                    let _ = std::fs::write(cache_root().join("update-error.txt"), format!("{e:?}"));
                                    Msg::UpdateFailed(e.to_string())
                                }
                            });
                            ctx.request_repaint();
                        });
                    }
                    ui.add_space(8.0);
                    if pill_button(ui, tl("あとで"), false).clicked() {
                        self.update_open = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let l = ui.add(egui::Label::new(RichText::new(tl("GitHub で詳しく見る ↗")).size(12.0).color(dim())).sense(Sense::click()));
                        if l.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if l.clicked() {
                            browse(&format!("{}/tag/v{}", update::RELEASES, version));
                        }
                    });
                }
            });
        });
        if resp.should_close() && !self.updating {
            self.update_open = false;
        }
    }

    /// A link from a description: soundcloud.com's (a song, a person, a playlist) opens here
    /// in the app; anything else in the default browser.
    fn open_link(&mut self, ctx: &egui::Context, url: String) {
        let host = url.split("://").nth(1).unwrap_or(&url).split('/').next().unwrap_or("").to_ascii_lowercase();
        let ours = host == "soundcloud.com" || host.ends_with(".soundcloud.com") && host != "api.soundcloud.com" || host == "snd.sc";
        let path_ok = url.split("://").nth(1).unwrap_or("").splitn(2, '/').nth(1).is_some_and(|p| !p.trim_matches('/').is_empty());
        if !ours || !path_ok {
            browse(&url);
            return;
        }
        self.toast = Some((tl("リンクを開いています…").into(), Instant::now()));
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let got = api.resolve(&url).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Link { url, got });
            ctx.request_repaint();
        });
    }

    fn open_on_site(&mut self, url: &str, what: &str) {
        if url.is_empty() {
            return;
        }
        browse(url);
        self.toast = Some((tlf(tl("ブラウザで曲のページを開きました。そこで{}してください"), &[&what]), Instant::now()));
    }

    // ---- Now playing's buttons in the notches (ytm-rs's notch_header / header_extras /
    // options_menu): ⌄ in its own at the top left, ⋯ in the window buttons', and the tabs
    // and full screen sliding out beside it when the pointer comes near. ----

    fn np_notch(&mut self, ui: &mut egui::Ui, track: &Track) {
        let ctx = ui.ctx().clone();
        let s = ctx.content_rect();
        let mut n = notch_ui(ui);
        let p = n.painter().clone();
        let fs = self.fullscreen;
        // ⌄ closes now playing (and leaves full screen).
        let cr = if fs { Rect::from_center_size(pos2(s.left() + 51.0, s.top() + 41.0), Vec2::splat(34.0)) } else { Rect::from_min_size(pos2(s.left() + NOTCH_PAD_EDGE, s.top() + NOTCH_TOP), NOTCH_BUTTON) };
        let close = n.interact(cr, egui::Id::unique("np-notch-close"), Sense::click());
        let h = ctx.animate_bool_with_time(close.id.with("h"), close.hovered(), 0.12);
        if fs {
            if h > 0.0 {
                p.circle_filled(cr.center(), 17.0, ink((0.12 * h * 255.0) as u8));
            }
        } else {
            notch_highlight(&p, cr, h, close.is_pointer_button_down_on());
        }
        chevron(&p, cr.center(), vec2(0.0, 1.0), 4.5, lerp_col(dim(), text(), h));
        if close.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if close.clicked() {
            self.np_open = false;
            if fs {
                self.set_fullscreen(&ctx, false);
            }
        }

        // The ⋯ button, just inside the line (in full screen, a round one in the corner).
        let line_x = s.right() - NOTCH_PAD_EDGE - BUTTONS_W - NOTCH_SEP;
        let dots = if fs { Rect::from_center_size(pos2(s.right() - 50.0, s.top() + 41.0), Vec2::splat(34.0)) } else { Rect::from_min_size(pos2(line_x - NOTCH_BUTTON.x, s.top() + NOTCH_TOP), NOTCH_BUTTON) };
        // Their full width, and where the pointer brings them out, as last frame.
        let state = egui::Id::unique("np-notch-extras");
        let (full_w, near, shown) = ctx.data(|d| d.get_temp::<(f32, Rect, f32)>(state)).unwrap_or((260.0, Rect::NOTHING, 0.0));
        let hovered = ctx.pointer_hover_pos().is_some_and(|q| near.contains(q));
        // Dev hook: SC_NPEXTRAS=1 keeps them out (SC_NPEXTRAS=menu opens the ⋯ menu too).
        let dev = std::env::var("SC_NPEXTRAS").ok();
        if dev.as_deref() == Some("menu") && !self.np_menu && ctx.input(|i| i.time) > 6.0 && self.np_menu_at == 0.0 {
            self.np_menu = true;
            self.np_menu_at = ctx.input(|i| i.time);
        }
        let want = hovered || self.np_menu || dev.is_some();
        // The notch makes room first and they fade in once it has; going, they fade out
        // first and then it closes up.
        let t = ctx.animate_bool_with_time(egui::Id::unique("np-extras-t"), want || shown > 0.0, 0.16);
        let shown = ctx.animate_bool_with_time(egui::Id::unique("np-extras-shown"), want && t >= 1.0, 0.12);
        const GAP: f32 = 6.0;
        let shown_w = if t > 0.0 { GAP + full_w * t } else { 0.0 };
        self.np_notch_w = NOTCH_BUTTON.x + shown_w;

        let dr = n.interact(dots, egui::Id::unique("np-notch-dots"), Sense::click());
        let h = ctx.animate_bool_with_time(dr.id.with("h"), dr.hovered() || self.np_menu, 0.12);
        if fs {
            p.circle_filled(dots.center(), 17.0, ink(((0.09 + 0.07 * h) * 255.0) as u8));
        } else {
            notch_highlight(&p, dots, h, dr.is_pointer_button_down_on() || self.np_menu);
        }
        let (dg, dd) = if fs { (6.0, 1.9) } else { (5.0, 1.5) };
        for dx in [-dg, 0.0, dg] {
            p.circle_filled(dots.center() + vec2(dx, 0.0), dd, ink(((0.75 + 0.25 * h) * 255.0) as u8));
        }
        if dr.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if dr.clicked() {
            self.np_menu = !self.np_menu;
            self.np_menu_at = ctx.input(|i| i.time);
            self.sleep_sub = false;
            if self.np_menu {
                self.load_marks(&ctx);
            }
        }

        // The tabs and full screen, right to left from the ⋯: full screen, Comments, About, Up next.
        let right = dots.left() - if fs { 8.0 } else { GAP };
        let band = if fs { Rect::from_center_size(dots.center(), vec2(dots.width(), 30.0)) } else { dots };
        let slot = Rect::from_min_max(pos2(right - full_w * t, band.top()), pos2(right, band.bottom()));
        let mut x = right;
        if t > 0.0 {
            let mut e = n.new_child(egui::UiBuilder::new().max_rect(s));
            e.set_clip_rect(slot.intersect(s));
            e.multiply_opacity(shown);
            let ep = e.painter().clone();
            // Full screen.
            let fr = Rect::from_min_max(pos2(x - NOTCH_BUTTON.x, band.top()), pos2(x, band.bottom()));
            let f = e.interact(fr, egui::Id::unique("np-notch-fs"), Sense::click());
            let fh = ctx.animate_bool_with_time(f.id.with("h"), f.hovered(), 0.12);
            notch_highlight(&ep, fr, fh * shown, f.is_pointer_button_down_on());
            icon_expand(&ep, fr.center(), fs, lerp_col(dim(), text(), fh));
            if f.hovered() && shown > 0.5 {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if f.clicked() && shown > 0.5 {
                self.set_fullscreen(&ctx, !fs);
            }
            x -= NOTCH_BUTTON.x + 2.0;
            let comments = if track.comments > 0 { tlf(tl("コメント {}"), &[&fmt_count(track.comments)]) } else { tl("コメント").into() };
            for (tab, label) in [(NpTab::Comments, comments.as_str()), (NpTab::About, tl("概要")), (NpTab::Next, tl("次に再生"))] {
                let font = bold(12.5);
                let w = ep.layout_no_wrap(label.to_string(), font.clone(), text()).size().x + 22.0;
                let r = Rect::from_min_max(pos2(x - w, band.top()), pos2(x, band.bottom()));
                let resp = e.interact(r, egui::Id::unique(("np-notch-chip", label.chars().next())), Sense::click());
                let selected = self.np_side && self.np_tab == tab;
                let ch = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
                let cs = ctx.animate_bool_with_time(resp.id.with("s"), selected, 0.2);
                let fill = lerp_col(ink(((0.12 + 0.06 * ch) * 255.0) as u8), text(), cs);
                ep.rect_filled(r, if fs { 15 } else { 7 }, fill);
                emoji::text(&ep, r.center(), egui::Align2::CENTER_CENTER, label, font, lerp_col(text(), Color32::from_gray(15), cs));
                if resp.hovered() && shown > 0.5 {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                // Clicking the one showing again folds the side away, leaving the cover.
                if resp.clicked() && shown > 0.5 {
                    if selected {
                        self.np_side = false;
                    } else {
                        self.np_tab = tab;
                        self.np_side = true;
                    }
                }
                x -= w + 4.0;
            }
        }
        let measured = right - (x + 4.0);
        let full_w = if t > 0.0 { measured } else { full_w };
        // Around the ⋯ and all of them, out or not, and a little below the notch.
        let near = Rect::from_min_max(pos2(dots.left() - GAP - full_w - 16.0, s.top()), pos2(dots.right() + 4.0, dots.bottom() + 24.0));
        ctx.data_mut(|d| d.insert_temp(state, (full_w, near, shown)));
        if t > 0.0 && t < 1.0 || shown > 0.0 && shown < 1.0 {
            ctx.request_repaint();
        }
        if self.np_menu {
            self.np_options(&ctx, dots, track);
        }
    }

    /// The ⋯ menu: the song's first actions as icons, the sleep timer, then the rest.
    fn np_options(&mut self, ctx: &egui::Context, dots: Rect, t: &Track) {
        let screen = ctx.content_rect();
        let w = 300.0;
        let pos = pos2((dots.right() + 14.0 - w).min(screen.right() - w - 8.0), dots.bottom() + 8.0);
        let liked = self.liked.contains(&t.id);
        let reposted = self.reposted.contains(&t.id);
        let mut pick: Option<&str> = None;
        let mut sleep_row = Rect::NOTHING;
        let frame = egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, ink(20))).inner_margin(8).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(120) });
        let left_txt = self.sleep_label();
        let inner = egui::Area::new(egui::Id::unique("np-options")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(w - 16.0);
                let iw = w - 16.0;
                // The icons.
                let mut icons: Vec<(&str, &str, &str)> = Vec::new();
                if self.me.is_some() {
                    icons.push((if liked { "♥" } else { "♡" }, if liked { tl("いいねを取り消す") } else { tl("いいね") }, "like"));
                    icons.push(("⟲", if reposted { tl("リポストを取り消す") } else { tl("リポスト") }, "repost"));
                    icons.push(("＋", tl("プレイリストに追加"), "list"));
                }
                icons.push(("↗", tl("リンクをコピー"), "link"));
                if self.can_download(t) {
                    icons.push(("↓", tl("ダウンロード"), "dl"));
                }
                let (row, _) = ui.allocate_exact_size(vec2(iw, 40.0), Sense::hover());
                let step = iw / icons.len() as f32;
                for (k, (g, tip, _)) in icons.iter().enumerate() {
                    let r = Rect::from_center_size(pos2(row.left() + step * (k as f32 + 0.5), row.center().y), vec2(36.0, 34.0));
                    let resp = ui.interact(r, egui::Id::unique(("np-opt-icon", k)), Sense::click()).on_hover_text(*tip);
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 8, ink(18));
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let col = if *g == "♥" { accent() } else { text() };
                    glyph_icon(ui.painter(), r.center(), g, col);
                    if resp.clicked() {
                        pick = Some(tip);
                    }
                }
                divider(ui, iw);
                // The sleep timer, its choices beside the menu.
                let (r, resp) = ui.allocate_exact_size(vec2(iw, 36.0), Sense::click());
                sleep_row = r;
                if resp.hovered() || self.sleep_sub {
                    ui.painter().rect_filled(r, 8, ink(14));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, tl("スリープタイマー"), FontId::proportional(13.5), text());
                ui.painter().text(pos2(r.right() - 28.0, r.center().y), egui::Align2::RIGHT_CENTER, &left_txt, FontId::proportional(12.5), dim());
                chevron(ui.painter(), pos2(r.right() - 14.0, r.center().y), vec2(1.0, 0.0), 3.5, dim());
                if resp.hovered() || resp.clicked() {
                    self.sleep_sub = true;
                }
                divider(ui, iw);
                // The visualizer: off, or which style.
                let (r, _) = ui.allocate_exact_size(vec2(iw, 26.0), Sense::hover());
                ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, tl("ビジュアライザー"), FontId::proportional(13.5), text());
                ui.painter().text(pos2(r.right() - 10.0, r.center().y), egui::Align2::RIGHT_CENTER, tl("V で切替"), FontId::proportional(11.5), dim());
                let (row, _) = ui.allocate_exact_size(vec2(iw, 34.0), Sense::hover());
                let n = viz::Style::ALL.len() as f32;
                let cw = (row.width() - 8.0) / n;
                for (k, st) in viz::Style::ALL.into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(row.left() + 4.0 + cw * k as f32, row.top() + 3.0), vec2(cw - 4.0, 28.0));
                    let resp = ui.interact(r, egui::Id::unique(("np-viz", k)), Sense::click());
                    let on = self.viz_style == st;
                    if on {
                        ui.painter().rect_filled(r, 14, accent());
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 14, ink(22));
                    } else {
                        ui.painter().rect_filled(r, 14, ink(9));
                    }
                    if resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, st.label(), FontId::proportional(12.0), if on { Color32::WHITE } else { text() });
                    if resp.clicked() {
                        self.set_viz(st);
                    }
                }
                ui.add_space(4.0);
                divider(ui, iw);
                // Sound: speed, equalizer, crossfade, and two switches.
                let mut sound_changed = false;
                let speed_name = match self.speed_i { 0 => tl("スロー"), 3 => tl("ナイトコア"), _ => "" };
                menu_head(ui, iw, tl("再生速度"), speed_name);
                if let Some(k) = menu_pills(ui, iw, &["0.8x", "1.0x", "1.1x", "1.25x", "1.5x"], self.speed_i, "np-speed") {
                    self.speed_i = k;
                    sound_changed = true;
                }
                menu_head(ui, iw, tl("イコライザー"), "");
                if let Some(k) = menu_pills(ui, iw, &[tl("フラット"), tl("低音"), tl("ボーカル"), tl("高音"), tl("ドンシャリ")], self.eq_i, "np-eq") {
                    self.eq_i = k;
                    sound_changed = true;
                }
                menu_head(ui, iw, tl("クロスフェード"), "");
                if let Some(k) = menu_pills(ui, iw, &[tl("オフ"), tl("3秒"), tl("6秒"), tl("10秒")], self.xfade_i, "np-xfade") {
                    self.xfade_i = k;
                    sound_changed = true;
                }
                ui.add_space(4.0);
                sound_changed |= menu_switch(ui, iw, tl("似た曲を自動で流す"), &mut self.related_on, "np-related");
                sound_changed |= menu_switch(ui, iw, tl("波形を表示"), &mut self.wave_on, "np-wave");
                if self.wave_on {
                    sound_changed |= menu_switch(ui, iw, tl("波形にコメントを表示"), &mut self.wave_comments, "np-wcom");
                }
                if sound_changed {
                    if let Some(p) = &self.player {
                        p.set_speed(SPEEDS[self.speed_i]);
                        p.set_eq(self.eq_i);
                    }
                    self.save_prefs();
                }
                divider(ui, iw);
                for (g, label) in [("⏭", tl("次に再生")), ("≡", tl("再生キューに追加")), ("◉", tl("ステーションを開始"))] {
                    if menu_row(ui, iw, g, label) {
                        pick = Some(label);
                    }
                }
                divider(ui, iw);
                if menu_row(ui, iw, "☺", tl("アーティストへ移動")) {
                    pick = Some(tl("アーティストへ移動"));
                }
            });
        });
        let menu_rect = inner.response.rect;
        // The sleep timer's choices.
        let mut sub_rect = Rect::NOTHING;
        if self.sleep_sub {
            let sw = 200.0;
            let sx = if menu_rect.left() - sw - 6.0 > screen.left() { menu_rect.left() - sw - 6.0 } else { menu_rect.right() + 6.0 };
            let mut choice: Option<Option<Sleep>> = None;
            let cur = self.sleep;
            let sub = egui::Area::new(egui::Id::unique("np-sleep")).order(egui::Order::Tooltip).fixed_pos(pos2(sx, sleep_row.top() - 8.0)).show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(sw - 16.0);
                    let opts: [(String, Option<Sleep>); 6] = [
                        (tl("オフ").into(), None),
                        (tl("15分").into(), Some(Sleep::Minutes(15))),
                        (tl("30分").into(), Some(Sleep::Minutes(30))),
                        (tl("45分").into(), Some(Sleep::Minutes(45))),
                        (tl("60分").into(), Some(Sleep::Minutes(60))),
                        (tl("曲の終わりまで").into(), Some(Sleep::SongEnd)),
                    ];
                    for (k, (label, v)) in opts.into_iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(sw - 16.0, 34.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 8, ink(14));
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let on = match (&v, &cur) {
                            (None, None) => true,
                            (Some(Sleep::SongEnd), Some(SleepAt::SongEnd)) => true,
                            _ => false,
                        };
                        if on {
                            ui.painter().text(pos2(r.left() + 14.0, r.center().y), egui::Align2::CENTER_CENTER, "✓", FontId::proportional(13.0), accent());
                        }
                        ui.painter().text(pos2(r.left() + 30.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), text());
                        if resp.clicked() {
                            choice = Some(v);
                        }
                        let _ = k;
                    }
                });
            });
            sub_rect = sub.response.rect;
            if let Some(v) = choice {
                self.sleep = v.map(|v| match v {
                    Sleep::Minutes(m) => SleepAt::At(Instant::now() + std::time::Duration::from_secs(m * 60)),
                    Sleep::SongEnd => SleepAt::SongEnd,
                });
                self.toast = Some((match self.sleep {
                    None => tl("スリープタイマーをオフにしました").into(),
                    Some(SleepAt::SongEnd) => tl("この曲の終わりで止めます").into(),
                    Some(SleepAt::At(_)) => tlf(tl("{}後に止めます"), &[&self.sleep_label()]),
                }, Instant::now()));
                self.np_menu = false;
                self.sleep_sub = false;
                return;
            }
            // It closes once the pointer goes back over the other rows.
            if ctx.pointer_hover_pos().is_some_and(|q| menu_rect.contains(q) && !sleep_row.expand(2.0).contains(q)) {
                self.sleep_sub = false;
            }
        }
        if let Some(label) = pick {
            self.np_menu = false;
            self.sleep_sub = false;
            if label == tl("アーティストへ移動") {
                self.np_open = false;
            }
            self.track_action(ctx, t.clone(), label);
        } else if ctx.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape))
            && ctx.input(|i| i.time) - self.np_menu_at > 0.1
            && !ctx.pointer_hover_pos().is_some_and(|q| menu_rect.contains(q) || sub_rect.contains(q) || dots.contains(q))
        {
            self.np_menu = false;
            self.sleep_sub = false;
        }
    }

    /// Full screen on or off (the window over the whole screen, now playing alone in it).
    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        // As ytm-rs: the window put over its monitor by hand, one pixel taller than it. The
        // OS's full screen (or a window exactly the monitor's size) is taken by the graphics
        // driver for a game's exclusive full screen, and NVIDIA's overlay puts up its toast.
        if !win_fullscreen(self.hwnd, on) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        }
        ctx.request_repaint();
    }

    /// Full screen's cover as the player, while the pointer's on it (ytm-rs's cover_player):
    /// the seek bar, then shuffle, previous, play, next and repeat along its bottom, and the
    /// volume up its right edge. It goes once the pointer has rested a moment; while paused it
    /// stays. Otherwise a hairline along the bottom shows how far in the song is.
    fn cover_player(&mut self, ui: &mut egui::Ui, track: &Track, art: Rect, hit: &egui::Response) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let side = art.width();
        let s = (side / 520.0).clamp(0.75, 1.2);
        let c = art.center();
        let r = side / 2.0;
        let row_y = art.bottom() - 44.0 * s;
        let seek_y = row_y - 50.0 * s;
        let label_y = seek_y - 16.0 * s;
        let seek_w = r - 30.0 * s;
        let seek_hit = Rect::from_center_size(pos2(c.x, seek_y), vec2(seek_w * 2.0, 24.0));
        let (vol_x, vol_top, vol_h) = (art.right() - 32.0 * s, c.y - side * 0.26, side * 0.38);
        let mute_at = pos2(vol_x, (vol_top + vol_h + 22.0 * s).min(label_y - 32.0 * s));
        let bar = Rect::from_min_max(pos2(vol_x - 16.0 * s, vol_top), pos2(vol_x + 16.0 * s, mute_at.y - 22.0 * s));
        let disc = |px: f32| px + 22.0;
        let gap = (66.0 * s).min((r - disc(20.0 * s) / 2.0 - 4.0) / 2.0);
        let row = Rect::from_center_size(pos2(c.x, row_y), vec2(gap * 4.0, 0.0)).expand(disc(36.0 * s) / 2.0 + 4.0);
        let vol_id = egui::Id::unique("np-cover-volume");

        // Up while the pointer moves over the cover, and while it's on a control, dragging,
        // a menu's open, or nothing's playing.
        let pointer = ctx.pointer_hover_pos();
        let over = hit.hovered() || pointer.is_some_and(|p| art.contains(p));
        let on_controls = pointer.is_some_and(|p| row.contains(p) || seek_hit.expand(8.0).contains(p) || bar.expand(8.0).contains(p) || p.distance(mute_at) < disc(17.0 * s) / 2.0 + 4.0);
        let dragging = ctx.is_being_dragged(vol_id) || ctx.is_being_dragged(egui::Id::unique("np-cover-seek"));
        let moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || !i.events.is_empty());
        if moved {
            self.cover_still = now;
        }
        let busy = on_controls || dragging || self.np_menu || self.paused;
        let quiet = !busy && now - self.cover_still > 2.5;
        let shown = ctx.animate_bool_with_time(egui::Id::unique("np-cover-player"), (over || dragging) && !quiet, 0.4);
        let shown = shown * shown * (3.0 - 2.0 * shown);
        if over && !quiet {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if over {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        let p = ui.painter().clone();
        // Dimmed just enough for the white controls: from nothing at the top to most at the row.
        if shown > 0.01 {
            let mut mesh = egui::Mesh::default();
            let (top, bot) = (Color32::from_black_alpha(0), Color32::from_black_alpha((0.42 * shown * 255.0) as u8));
            mesh.colored_vertex(art.left_top(), top);
            mesh.colored_vertex(art.right_top(), top);
            mesh.colored_vertex(art.left_bottom(), bot);
            mesh.colored_vertex(art.right_bottom(), bot);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 2, 3);
            p.add(mesh);
        }
        let (pos, _buffered, total) = match &self.song {
            Some(sg) => (sg.position() as f32, sg.buffered() as f32, track.duration_ms as f32 / 1000.0),
            None => (0.0, 0.0, track.duration_ms as f32 / 1000.0),
        };
        // Always, how far in: a hairline along the bottom that rises into the seek bar as
        // the controls come up, and settles back as they go.
        let morphing = shown < 0.99 && total > 0.0;
        if morphing {
            let rest_y = art.bottom() - 12.0 * s;
            let rest_w = r - 14.0 * s;
            let y = egui::lerp(rest_y..=seek_y, shown);
            let w = egui::lerp(rest_w..=seek_w, shown);
            let thick = egui::lerp(2.0..=3.0, shown);
            let line = Rect::from_center_size(pos2(c.x, y), vec2(w * 2.0, thick));
            p.rect_filled(line.expand(1.0), thick / 2.0 + 1.0, Color32::from_black_alpha((0.3 * (1.0 - shown) * 255.0) as u8));
            p.rect_filled(line, thick / 2.0, ink((0.25 * shown * 255.0) as u8));
            let filled = Rect::from_min_size(line.min, vec2(line.width() * (pos / total).clamp(0.0, 1.0), thick));
            p.rect_filled(filled, thick / 2.0, ink((egui::lerp(0.9..=1.0, shown) * 255.0) as u8));
        }
        if shown <= 0.01 {
            return;
        }
        let a = |x: f32| ((x * shown).clamp(0.0, 1.0) * 255.0) as u8;
        let white = |x: f32| ink(a(x));
        // The seek bar, the time so far and the song's length above its ends.
        if total > 0.0 {
            let font = bold(12.0 * s);
            p.text(pos2(seek_hit.left(), label_y), egui::Align2::LEFT_CENTER, fmt_time(pos as f64), font.clone(), white(0.75));
            p.text(pos2(seek_hit.right(), label_y), egui::Align2::RIGHT_CENTER, fmt_time(total as f64), font, white(0.75));
            let sr = ui.interact(seek_hit, egui::Id::unique("np-cover-seek"), Sense::click_and_drag());
            let mut at = pos;
            if let Some(m) = sr.interact_pointer_pos().filter(|_| sr.dragged() || sr.clicked()) {
                at = ((m.x - seek_hit.left()) / seek_hit.width()).clamp(0.0, 1.0) * total;
                if let Some(sg) = &self.song {
                    sg.seek(at as f64);
                }
            }
            if !morphing {
                let hot = sr.hovered() || sr.dragged();
                let thick = if hot { 5.0 } else { 3.0 };
                let line = Rect::from_center_size(pos2(c.x, seek_y), vec2(seek_w * 2.0, thick));
                p.rect_filled(line, thick / 2.0, white(0.25));
                let fx = line.left() + line.width() * (at / total).clamp(0.0, 1.0);
                p.rect_filled(Rect::from_min_max(line.min, pos2(fx, line.bottom())), thick / 2.0, white(1.0));
                if hot {
                    p.circle_filled(pos2(fx, seek_y), 7.0, white(1.0));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }
        // Shuffle, previous, play, next and repeat.
        let at = |k: f32| pos2(c.x + gap * k, row_y);
        let glyph = |ui: &egui::Ui, c: Pos2, px: f32, key: &str| {
            let d = px + 22.0;
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(d)), egui::Id::unique(("np-cover-btn", key)), Sense::click());
            let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
            if h > 0.0 {
                ui.painter().circle_filled(c, d / 2.0, ink(((0.14 * h * shown) * 255.0) as u8));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            resp
        };
        let shuf = glyph(ui, at(-2.0), 20.0 * s, "shuffle");
        let prev = glyph(ui, at(-1.0), 26.0 * s, "prev");
        let play = glyph(ui, at(0.0), 36.0 * s, "play");
        let next = glyph(ui, at(1.0), 26.0 * s, "next");
        let rep = glyph(ui, at(2.0), 20.0 * s, "repeat");
        icon_shuffle(&p, at(-2.0), white(if self.shuffle { 1.0 } else { 0.6 }));
        skip_icon(&p, at(-1.0), false, white(1.0));
        skip_icon(&p, at(1.0), true, white(1.0));
        icon_repeat(&p, at(2.0), white(if self.repeat > 0 { 1.0 } else { 0.6 }), self.repeat == 2);
        if self.repeat > 0 {
            p.circle_filled(at(2.0) + vec2(0.0, 19.0 * s), 2.0, white(1.0));
        }
        if self.shuffle {
            p.circle_filled(at(-2.0) + vec2(0.0, 19.0 * s), 2.0, white(1.0));
        }
        let pc = at(0.0);
        if self.song.is_some() && !self.paused {
            for dx in [-6.0f32, 6.0] {
                p.rect_filled(Rect::from_center_size(pc + vec2(dx * s, 0.0), vec2(6.0 * s, 24.0 * s)), 2, white(1.0));
            }
        } else {
            play_triangle(&p, pc, 13.0 * s, white(1.0));
        }
        let ctx2 = ctx.clone();
        if shuf.clicked() {
            self.toggle_shuffle();
        }
        if rep.clicked() {
            self.repeat = (self.repeat + 1) % 3;
        }
        if prev.clicked() {
            match &self.song {
                Some(sg) if sg.position() > 3.0 => sg.seek(0.0),
                _ => self.skip(&ctx2, -1),
            }
        }
        if next.clicked() {
            self.skip(&ctx2, 1);
        }
        if play.clicked() {
            self.toggle_pause();
        }
        // The volume: a slim bar that widens inwards under the pointer, filled from the bottom.
        let vol = self.volume as f32;
        let vresp = ui.interact(bar, vol_id, Sense::click_and_drag());
        let lit = ctx.animate_bool_with_time(vol_id.with("h"), vresp.hovered() || vresp.dragged(), 0.15);
        let w = (6.0 + 5.0 * lit) * s;
        let outer = vol_x + 3.0 * s;
        let track_r = Rect::from_min_max(pos2(outer - w, bar.top()), pos2(outer, bar.bottom()));
        p.rect_filled(track_r.expand(1.0), w / 2.0 + 1.0, Color32::from_black_alpha(a(0.2)));
        p.rect_filled(track_r, w / 2.0, white(0.28));
        let fill = Rect::from_min_max(pos2(track_r.left(), track_r.bottom() - track_r.height() * vol), track_r.max);
        p.rect_filled(fill, w / 2.0, white(1.0));
        if lit > 0.0 {
            let y = fill.top().clamp(track_r.top() + 8.0, track_r.bottom() - 8.0);
            p.text(pos2(track_r.left() - 10.0 * s, y), egui::Align2::RIGHT_CENTER, format!("{}%", (vol * 100.0).round()), bold(12.0 * s), white(lit));
        }
        if vresp.hovered() || vresp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let mut set = None;
        if let Some(m) = vresp.interact_pointer_pos().filter(|_| vresp.dragged() || vresp.clicked()) {
            set = Some(((track_r.bottom() - m.y) / track_r.height()).clamp(0.0, 1.0));
        }
        let mute = glyph(ui, mute_at, 17.0 * s, "mute");
        speaker_icon(&p, mute_at, white(1.0));
        if mute.clicked() {
            if vol > 0.0 {
                self.muted_from = self.volume;
                set = Some(0.0);
            } else {
                set = Some(if self.muted_from > 0.0 { self.muted_from as f32 } else { 0.8 });
            }
        }
        if vresp.hovered() || mute.hovered() {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                set = Some((vol + scroll / 600.0).clamp(0.0, 1.0));
            }
        }
        if let Some(v) = set {
            self.volume = v as f64;
            if let Some(pl) = &self.player {
                pl.set_volume(self.volume);
            }
        }
    }

    /// What's left on the sleep timer, as the menu shows it.
    fn sleep_label(&self) -> String {
        match self.sleep {
            None => tl("オフ").into(),
            Some(SleepAt::SongEnd) => tl("曲の終わり").into(),
            Some(SleepAt::At(at)) => tlf(tl("{}分"), &[&at.saturating_duration_since(Instant::now()).as_secs().div_ceil(60)]),
        }
    }

    /// The song menu (like soundcloud.com's ⋯), and the short notes actions leave.
    fn track_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some((msg, at)) = &self.toast {
            let age = at.elapsed().as_secs_f32();
            if age > 3.0 {
                self.toast = None;
            } else {
                let screen = ctx.content_rect();
                let font = FontId::proportional(13.5);
                let w = emoji::width(ui.painter(), msg, font.clone()) + 36.0;
                let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 110.0), vec2(w, 38.0));
                let layer = egui::Painter::new(ctx.clone(), egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("toast")), screen);
                let a = ((3.0 - age) * 4.0).clamp(0.0, 1.0);
                layer.rect_filled(r, CornerRadius::same(19), Color32::from_rgba_unmultiplied(40, 37, 46, (240.0 * a) as u8));
                emoji::text(&layer, r.center(), egui::Align2::CENTER_CENTER, msg, font, Color32::from_white_alpha((255.0 * a) as u8));
                ctx.request_repaint();
            }
        }
        let Some((t, at)) = self.menu.clone() else { return };
        let signed = self.me.clone();
        let liked = self.liked.contains(&t.id);
        let reposted = self.reposted.contains(&t.id);
        // (label, icon, enabled, separator before)
        let mut items: Vec<(&str, &str, bool, bool)> = Vec::new();
        if signed.is_some() {
            items.push((if liked { tl("いいねを取り消す") } else { tl("いいね") }, if liked { "♥" } else { "♡" }, true, false));
            items.push((if reposted { tl("リポストを取り消す") } else { tl("リポスト") }, "⟲", true, false));
            items.push((tl("プレイリストに追加"), "＋", true, false));
        }
        items.push((tl("リンクをコピー"), "↗", !t.permalink.is_empty(), false));
        items.push((tl("ダウンロード"), "↓", self.can_download(&t), false));
        items.push((tl("次に再生"), "⏭", true, true));
        items.push((tl("再生キューに追加"), "≡", true, false));
        items.push((tl("ステーションを開始"), "◉", true, false));
        items.push((tl("アーティストへ移動"), "☺", t.uploader.id != 0, true));
        let mut picked = None;
        let mut pick_list = None;
        let screen = ctx.content_rect();
        let h = items.len() as f32 * 38.0 + items.iter().filter(|i| i.3).count() as f32 * 9.0 + 16.0;
        let x = (at.x - 250.0).clamp(screen.left() + 8.0, screen.right() - 268.0);
        let y = if at.y + 18.0 + h > screen.bottom() - 8.0 { (at.y - 18.0 - h).max(screen.top() + 8.0) } else { at.y + 18.0 };
        let frame = egui::Frame::NONE.fill(menu_fill()).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, ink(20))).inner_margin(8).shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(120) });
        let inner = egui::Area::new(egui::Id::unique("track-menu")).order(egui::Order::Foreground).fixed_pos(pos2(x, y)).show(&ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(250.0);
                for (k, (label, icon, on, sep)) in items.iter().enumerate() {
                    if *sep {
                        let (l, _) = ui.allocate_exact_size(vec2(250.0, 9.0), Sense::hover());
                        ui.painter().rect_filled(Rect::from_min_max(pos2(l.left() + 6.0, l.center().y), pos2(l.right() - 6.0, l.center().y + 1.0)), 0, ink(18));
                    }
                    let (r, resp) = ui.allocate_exact_size(vec2(250.0, 38.0), if *on { Sense::click() } else { Sense::hover() });
                    let p = ui.painter();
                    if *on && resp.hovered() {
                        p.rect_filled(r, CornerRadius::same(8), ink(14));
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let col = if *on { text() } else { faint() };
                    let icol = if *icon == "♥" { accent() } else { col };
                    glyph_icon(p, pos2(r.left() + 20.0, r.center().y), icon, icol);
                    p.text(pos2(r.left() + 42.0, r.center().y), egui::Align2::LEFT_CENTER, *label, FontId::proportional(13.5), col);
                    if resp.clicked() {
                        picked = Some(k);
                    }
                }
            });
        });
        // The account's playlists, beside the menu.
        let mut lists_rect = Rect::NOTHING;
        if self.menu_lists {
            let lists = self.my_lists.clone();
            let lx = if inner.response.rect.right() + 250.0 < screen.right() { inner.response.rect.right() + 6.0 } else { inner.response.rect.left() - 256.0 };
            let li = egui::Area::new(egui::Id::unique("track-menu-lists")).order(egui::Order::Foreground).fixed_pos(pos2(lx, inner.response.rect.top())).show(&ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(234.0);
                    match &lists {
                        None => {
                            let (r, _) = ui.allocate_exact_size(vec2(234.0, 40.0), Sense::hover());
                            spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                            ui.ctx().request_repaint();
                        }
                        Some(v) if v.is_empty() => {
                            ui.label(RichText::new(tl("プレイリストがありません")).color(dim()));
                        }
                        Some(v) => {
                            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                for pl in v {
                                    let (r, resp) = ui.allocate_exact_size(vec2(234.0, 34.0), Sense::click());
                                    if resp.hovered() {
                                        ui.painter().rect_filled(r, CornerRadius::same(8), ink(14));
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    emoji::text(ui.painter(), pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, elide(&pl.title, 210.0, 13.5), FontId::proportional(13.5), text());
                                    if resp.clicked() {
                                        pick_list = Some(pl.clone());
                                    }
                                }
                            });
                        }
                    }
                });
            });
            lists_rect = li.response.rect;
        }
        let ctx2 = ctx.clone();
        if let Some(k) = picked {
            let (label, ..) = items[k];
            let me = signed.as_ref().map_or(0, |u| u.id);
            let _ = me;
            self.track_action(&ctx2, t.clone(), label);
            self.menu = None;
        } else if let Some(pl) = pick_list {
            let (pid, id, title) = (pl.id, t.id, pl.title.clone());
            self.act(&ctx2, tlf(tl("「{}」に追加しました"), &[&title]), move |a| a.add_to_playlist(pid, id));
            self.menu = None;
        } else if ctx.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape))
            && ctx.input(|i| i.time) - self.menu_opened > 0.1
            && !inner.response.hovered()
            && !ctx.pointer_hover_pos().is_some_and(|p| lists_rect.contains(p) || Rect::from_center_size(at, Vec2::splat(30.0)).contains(p))
        {
            self.menu = None;
        }
    }

    fn heading(p: &egui::Painter, at: Pos2, text: &str) {
        emoji::text(&p, at, egui::Align2::LEFT_CENTER, text, bold(21.0), crate::text());
    }

    /// One song as a row: cover, title and artist, then plays and length on the right.
    /// `wide` adds the genre as a middle column when there is room.
    fn song_row(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, salt: (&str, usize), num: Option<usize>, wide: bool) -> egui::Response {
        let ctx = ui.ctx().clone();
        let resp = ui.interact(r, ui.scope_id().with(salt), Sense::click());
        let p = ui.painter().clone();
        let playing = self.current.and_then(|i| self.queue.get(i)).is_some_and(|c| c.id == t.id);
        if playing {
            p.rect_filled(r, CornerRadius::same(6), ink(20));
        } else if resp.hovered() {
            p.rect_filled(r, CornerRadius::same(6), ink(12));
        }
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let cy = r.center().y;
        let mut x = r.left() + 8.0;
        if let Some(n) = num {
            emoji::text(&p, pos2(x + 10.0, cy), egui::Align2::CENTER_CENTER, (n + 1).to_string(), FontId::proportional(13.0), faint());
            x += 30.0;
        }
        let art = Rect::from_min_size(pos2(x, cy - 20.0), vec2(40.0, 40.0));
        let tex = self.art(&ctx, &t.artwork);
        draw_art_rounded(&p, art, tex.as_ref(), 4);
        if playing {
            p.rect_filled(art, CornerRadius::same(4), Color32::from_black_alpha(140));
            eq_bars(&p, Rect::from_center_size(art.center() + vec2(1.0, 0.0), vec2(14.0, 14.0)), ui.input(|i| i.time), !self.paused && self.song.is_some());
        } else if resp.hovered() {
            p.rect_filled(art, CornerRadius::same(4), Color32::from_black_alpha(120));
            play_triangle(&p, art.center(), 7.0, Color32::WHITE);
        }
        let tx = art.right() + 14.0;
        let mid = r.left() + r.width() * 0.55;
        let show_genre = wide && r.width() > 760.0 && !t.genre.is_empty();
        let text_right = if show_genre { mid - 20.0 } else { r.right() - 240.0 };
        let tw = (text_right - tx).max(60.0);
        let title_col = if playing { accent() } else { text() };
        emoji::text(&p, pos2(tx, cy - 9.0), egui::Align2::LEFT_CENTER, elide(&t.title, tw, 14.0), FontId::proportional(14.0), title_col);
        let mut sub = t.artist.clone();
        if t.snipped {
            sub = tlf(tl("{}  ·  試聴のみ"), &[&sub]);
        }
        emoji::text(&p, pos2(tx, cy + 10.0), egui::Align2::LEFT_CENTER, elide(&sub, tw, 12.5), FontId::proportional(12.5), dim());
        // The artist's name goes to their page.
        if t.uploader.id != 0 {
            let aw = emoji::width(&p, &elide(&t.artist, tw, 12.5), FontId::proportional(12.5)).min(tw);
            let ar = Rect::from_min_size(pos2(tx, cy + 2.0), vec2(aw, 16.0));
            let ah = ui.interact(ar, ui.scope_id().with(("row-artist", salt.0, salt.1)), Sense::click());
            if ah.hovered() {
                p.line_segment([pos2(ar.left(), ar.bottom() - 1.0), pos2(ar.right(), ar.bottom() - 1.0)], Stroke::new(1.0, dim()));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if ah.clicked() {
                self.np_open = false;
                self.open_artist(&ctx, t.uploader.clone());
            }
        }
        if show_genre {
            emoji::text(&p, pos2(mid, cy), egui::Align2::LEFT_CENTER, elide(&t.genre, 180.0, 13.0), FontId::proportional(13.0), dim());
        }
        let menu_here = self.menu.as_ref().is_some_and(|(m, _)| m.id == t.id);
        self.dots_button(ui, pos2(r.right() - 18.0, cy), t, (salt.0, salt.1, t.id), resp.hovered() || menu_here);
        // ♥: always on a liked song, on hover otherwise (as ytm-rs); a click likes or unlikes.
        if self.me.is_some() {
            self.load_marks(&ctx);
            let hc = pos2(r.right() - 92.0, cy);
            let hr = ui.interact(Rect::from_center_size(hc, Vec2::splat(28.0)), ui.scope_id().with(("row-like", salt.0, salt.1)), Sense::click());
            let liked = self.liked.contains(&t.id);
            if liked || resp.hovered() || hr.hovered() {
                if hr.hovered() {
                    p.circle_filled(hc, 14.0, ink(20));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                glyph_icon(&p, hc, if liked { "♥" } else { "♡" }, if liked { accent() } else if hr.hovered() { text() } else { dim() });
            }
            if hr.clicked() {
                let on = !liked;
                self.open_on_site(&t.permalink, if on { tl("いいね") } else { tl("いいねの取り消し") });
            }
        }
        if t.plays > 0 {
            emoji::text(&p, pos2(r.right() - 128.0, cy), egui::Align2::RIGHT_CENTER, tlf(tl("{} 回再生"), &[&fmt_count(t.plays)]), FontId::proportional(12.5), dim());
        }
        emoji::text(&p, pos2(r.right() - 46.0, cy), egui::Align2::RIGHT_CENTER, fmt_time(t.duration_ms as f64 / 1000.0), FontId::proportional(12.5), dim());
        resp
    }

    /// Search results: Top result and the first songs side by side, then artists in a
    /// row you page through with arrows, then the rest of the songs.
    fn search_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut play = None;
        let mut open_user = None;
        let mut play_user = None;
        let mut more = false;
        let mut pause = false;
        let tracks = self.tracks.clone();
        let now = self.current.and_then(|i| self.queue.get(i)).map(|t| t.id);
        let pos = self.song.as_ref().map_or(0.0, |s| s.position() as f32);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            if tracks.is_empty() && self.users.is_empty() {
                if !self.searching {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new(if self.shown_query.is_empty() { tl("上の検索欄から探せます") } else { tl("見つかりませんでした") }).color(dim())));
                }
                return;
            }
            // Top result | Songs
            let (row, _) = ui.allocate_exact_size(vec2(full, 248.0), Sense::hover());
            let p = ui.painter().clone();
            let top_w = ((full - 2.0 * PAD) * 0.38).clamp(260.0, 420.0);
            Self::heading(&p, pos2(row.left() + PAD, row.top() + 20.0), tl("トップの結果"));
            let card = Rect::from_min_size(pos2(row.left() + PAD, row.top() + 44.0), vec2(top_w, 196.0));
            let card_resp = ui.interact(card, ui.scope_id().with("top-card"), Sense::click());
            p.rect_filled(card, CornerRadius::same(10), ink(if card_resp.hovered() { 22 } else { 14 }));
            let play_c = pos2(card.right() - 38.0, card.bottom() - 38.0);
            let play_resp = ui.interact(Rect::from_center_size(play_c, Vec2::splat(44.0)), ui.scope_id().with("top-play"), Sense::click());
            if let Some(u) = self.users.first().cloned() {
                let photo = Rect::from_min_size(card.min + vec2(18.0, 18.0), Vec2::splat(92.0));
                let tex = self.art_m(&ctx, &u.avatar);
                draw_art_rounded(&p, photo, tex.as_ref(), 46);
                emoji::text(&p, pos2(card.left() + 18.0, card.bottom() - 52.0), egui::Align2::LEFT_CENTER, elide(&u.name, top_w - 100.0, 24.0), bold(24.0), text());
                emoji::text(&p, pos2(card.left() + 18.0, card.bottom() - 26.0), egui::Align2::LEFT_CENTER, tlf(tl("アーティスト  ·  フォロワー {}"), &[&fmt_count(u.followers)]), FontId::proportional(13.0), dim());
                if play_resp.clicked() {
                    play_user = Some(u);
                } else if card_resp.clicked() {
                    open_user = Some(u);
                }
            } else if let Some(t) = tracks.first() {
                let cover = Rect::from_min_size(card.min + vec2(18.0, 18.0), Vec2::splat(92.0));
                let tex = self.art(&ctx, &t.artwork);
                draw_art_rounded(&p, cover, tex.as_ref(), 6);
                emoji::text(&p, pos2(card.left() + 18.0, card.bottom() - 52.0), egui::Align2::LEFT_CENTER, elide(&t.title, top_w - 100.0, 24.0), bold(24.0), text());
                emoji::text(&p, pos2(card.left() + 18.0, card.bottom() - 26.0), egui::Align2::LEFT_CENTER, tlf(tl("曲  ·  {}"), &[&t.artist]), FontId::proportional(13.0), dim());
                if play_resp.clicked() || card_resp.clicked() {
                    play = Some(0);
                }
            }
            if card_resp.hovered() || play_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            p.circle_filled(play_c, 22.0, if play_resp.hovered() { Color32::WHITE } else { text() });
            play_triangle(&p, play_c, 8.0, bg());

            let songs_x = card.right() + 24.0;
            Self::heading(&p, pos2(songs_x, row.top() + 20.0), tl("曲"));
            for (i, t) in tracks.iter().take(4).enumerate() {
                let r = Rect::from_min_size(pos2(songs_x, card.top() + i as f32 * 49.0), vec2(row.right() - PAD - songs_x, 48.0));
                if self.song_row(ui, r, t, ("top-song", i), None, false).clicked() {
                    play = Some(i);
                }
            }

            if !self.users.is_empty() {
                ui.add_space(14.0);
                if let Some(u) = self.artist_carousel(ui) {
                    open_user = Some(u);
                }
            }

            if tracks.len() > 4 {
                ui.add_space(10.0);
                let (h, _) = ui.allocate_exact_size(vec2(full, 44.0), Sense::hover());
                Self::heading(ui.painter(), pos2(h.left() + PAD, h.center().y), tl("その他の曲"));
                for (i, t) in tracks.iter().enumerate().skip(4) {
                    let (r, _) = ui.allocate_exact_size(vec2(full, 186.0), Sense::hover());
                    let act = self.wave_card(ui, r, r.top() + 16.0, t, ("song", i), now, pos, Some(&t.created));
                    if act.0 {
                        play = Some(i);
                    }
                    pause |= act.1;
                    if act.2.is_some() {
                        open_user = act.2;
                    }
                }
            }
            if self.next.is_some() {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    more = pill_button(ui, if self.searching { tl("読み込み中…") } else { tl("もっと見る") }, false).clicked() && !self.searching;
                });
            }
            ui.add_space(24.0);
        });
        if pause {
            self.toggle_pause();
        }
        if let Some(i) = play {
            self.play_from_list(&ctx, i);
        }
        if let Some(u) = play_user {
            self.play_when_loaded = true;
            self.open_artist(&ctx, u);
        } else if let Some(u) = open_user {
            self.open_artist(&ctx, u);
        }
        if more {
            let (q, n) = (self.shown_query.clone(), self.next.clone());
            self.search(&ctx, q, n);
        }
    }

    /// The artists a search found, in a row of round photos with arrows to page it.
    fn artist_carousel(&mut self, ui: &mut egui::Ui) -> Option<User> {
        let ctx = ui.ctx().clone();
        let mut picked = None;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter().clone();
        Self::heading(&p, pos2(head.left() + PAD, head.center().y), tl("アーティスト"));
        let view_w = head.width();
        for (k, dir) in [(0, -1.0f32), (1, 1.0)] {
            let c = pos2(head.right() - PAD - 12.0 - (1 - k) as f32 * 34.0, head.center().y);
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), ui.scope_id().with(("car", k)), Sense::click());
            let enabled = if dir < 0.0 { self.car_x > 1.0 } else { self.car_x < self.car_max - 1.0 };
            if enabled && resp.hovered() {
                p.circle_filled(c, 15.0, ink(16));
            }
            chevron(&p, c, vec2(dir, 0.0), 5.0, if enabled { text() } else { ink(50) });
            if enabled && resp.clicked() {
                self.car_to = Some((self.car_x + dir * view_w * 0.8).clamp(0.0, self.car_max));
            }
        }
        let users = self.users.clone();
        let mut sa = egui::ScrollArea::horizontal().id_salt("artists").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(x) = self.car_to.take() {
            sa = sa.horizontal_scroll_offset(x);
        }
        let out = sa.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.add_space(PAD - 16.0);
                for u in &users {
                    let (rect, resp) = ui.allocate_exact_size(vec2(156.0, 206.0), Sense::click());
                    let p = ui.painter();
                    let photo = Rect::from_min_size(rect.min, Vec2::splat(156.0));
                    let tex = self.art_m(&ctx, &u.avatar);
                    draw_art_rounded(p, photo, tex.as_ref(), 78);
                    if resp.hovered() {
                        p.circle_filled(photo.center(), 78.0, Color32::from_black_alpha(60));
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if u.verified {
                        let c = photo.right_bottom() - vec2(18.0, 18.0);
                        p.circle_filled(c, 11.0, accent());
                        p.line(vec![c + vec2(-5.0, 0.0), c + vec2(-1.5, 3.5), c + vec2(5.0, -3.5)], Stroke::new(2.0, Color32::WHITE));
                    }
                    emoji::text(&p, pos2(rect.left(), photo.bottom() + 16.0), egui::Align2::LEFT_CENTER, elide(&u.name, 152.0, 14.0), FontId::proportional(14.0), text());
                    emoji::text(&p, pos2(rect.left(), photo.bottom() + 36.0), egui::Align2::LEFT_CENTER, tlf(tl("フォロワー {}"), &[&fmt_count(u.followers)]), FontId::proportional(12.0), dim());
                    if resp.clicked() {
                        picked = Some(u.clone());
                    }
                }
                ui.add_space(PAD - 16.0);
            });
        });
        self.car_x = out.state.clamped_offset().x;
        self.car_max = (out.content_size.x - out.inner_rect.width()).max(0.0);
        picked
    }

    /// An artist's page: a banner with their name, Play and Shuffle, SoundCloud's tabs,
    /// then the songs (or playlists).
    fn artist_page(&mut self, ui: &mut egui::Ui, a: User) {
        let ctx = ui.ctx().clone();
        let now_id = self.current.and_then(|i| self.queue.get(i)).map(|t| t.id);
        let now_pos = self.song.as_ref().map_or(0.0, |s| s.position() as f32);
        let mut art_pause = false;
        let mut people_pick: Option<Card> = None;
        let mut art_user: Option<User> = None;
        let mut play = None;
        let mut shuffle_all = false;
        let mut tab_pick = None;
        let mut pl_pick = None;
        let mut pl_back = false;
        let mut more = false;
        let tracks = self.tracks.clone();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            // As ytm-rs: the header picture (else the photo, blurred) across the page, fading
            // into it; the photo, name and counts centred over it, then big buttons.
            let banner = a.banner.as_deref().and_then(|u| self.image(&ctx, u, Kind::Big)).or_else(|| a.avatar.as_deref().and_then(|u| self.image(&ctx, u, Kind::Blur)));
            let hero_h = 350.0;
            let (row, _) = ui.allocate_exact_size(vec2(full, hero_h), Sense::hover());
            let p = ui.painter().clone();
            if let Some(t) = banner {
                // Cropped to fill, its alpha falling to nothing at the bottom.
                let ts = t.size_vec2();
                let (hw, hh) = (row.width(), row.height());
                let (uw, uh) = if ts.x / ts.y > hw / hh { ((hw / hh) / (ts.x / ts.y), 1.0) } else { (1.0, (ts.x / ts.y) / (hw / hh)) };
                let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(uw, uh));
                let mut m = egui::Mesh::with_texture(t.id());
                let stops = [(0.0f32, 0.62f32), (0.45, 0.5), (0.75, 0.22), (1.0, 0.0)];
                for (f, alpha) in stops {
                    let y = row.top() + hh * f;
                    let v = uv.top() + uv.height() * f;
                    let c = ink((alpha * 255.0) as u8);
                    m.vertices.push(egui::epaint::Vertex { pos: pos2(row.left(), y), uv: pos2(uv.left(), v), color: c });
                    m.vertices.push(egui::epaint::Vertex { pos: pos2(row.right(), y), uv: pos2(uv.right(), v), color: c });
                }
                for k in 0..3u32 {
                    let i = k * 2;
                    m.add_triangle(i, i + 1, i + 2);
                    m.add_triangle(i + 1, i + 3, i + 2);
                }
                p.add(m);
            }
            let cx = row.center().x;
            let photo = Rect::from_center_size(pos2(cx, row.top() + 110.0), Vec2::splat(150.0));
            for k in 1..=4 {
                p.circle_filled(photo.center() + vec2(0.0, 6.0), 75.0 + k as f32 * 3.0, Color32::from_black_alpha(18));
            }
            let tex = self.art_m(&ctx, &a.avatar);
            draw_art_rounded(&p, photo, tex.as_ref(), 75);
            emoji::text(&p, pos2(cx, photo.bottom() + 34.0), egui::Align2::CENTER_CENTER, elide(&a.name, full - 2.0 * PAD, 34.0), bold(34.0), text());
            // Followers · following · tracks: each opens its tab.
            {
                let font = FontId::proportional(14.0);
                let parts = [(tlf(tl("{} フォロワー"), &[&fmt_count(a.followers)]), Tab::Followers), (tlf(tl("{} フォロー中"), &[&fmt_count(a.followings)]), Tab::Following), (tlf(tl("{} トラック"), &[&fmt_count(a.tracks)]), Tab::Tracks)];
                let dot = "   ·   ";
                let dw = p.layout_no_wrap(dot.into(), font.clone(), dim()).size().x;
                let ws: Vec<f32> = parts.iter().map(|(t, _)| p.layout_no_wrap(t.clone(), font.clone(), text()).size().x).collect();
                let total = ws.iter().sum::<f32>() + dw * 2.0;
                let mut x = cx - total / 2.0;
                let y = photo.bottom() + 70.0;
                for (k, ((t, tab), w)) in parts.iter().zip(&ws).enumerate() {
                    let r = Rect::from_min_size(pos2(x, y - 10.0), vec2(*w, 20.0));
                    let resp = ui.interact(r, ui.scope_id().with(("stat", k)), Sense::click());
                    let col = if self.tab == *tab { accent() } else if resp.hovered() { text() } else { ink(200) };
                    p.text(pos2(x, y), egui::Align2::LEFT_CENTER, t, font.clone(), col);
                    if resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        p.line_segment([pos2(r.left(), y + 9.0), pos2(r.right(), y + 9.0)], Stroke::new(1.0, col));
                    }
                    if resp.clicked() && self.tab != *tab {
                        tab_pick = Some(*tab);
                    }
                    x += w;
                    if k < 2 {
                        p.text(pos2(x, y), egui::Align2::LEFT_CENTER, dot, font.clone(), dim());
                        x += dw;
                    }
                }
            }
            // Play, Shuffle, Follow: large, centred.
            let followable = self.me.clone().filter(|m| m.id != a.id);
            if let Some(me) = followable.clone() {
                if !self.followed_asked {
                    self.followed_asked = true;
                    let (api, tx, c) = (self.api.clone(), self.tx.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        if let Ok(f) = api.following_ids(me.id) {
                            let _ = tx.send(Msg::Followed(f));
                            c.request_repaint();
                        }
                    });
                }
            }
            let following = self.followed.as_ref().is_some_and(|f| f.contains(&a.id));
            let mut buttons: Vec<(&str, bool, u8)> = vec![(tl("再生"), true, 0), (tl("シャッフル"), false, 1)];
            if followable.is_some() {
                buttons.push((if following { tl("✓ フォロー中") } else { tl("＋ フォロー") }, false, 2));
            }
            let bf = bold(15.0);
            let bw: Vec<f32> = buttons.iter().map(|(t, primary, _)| p.layout_no_wrap(t.to_string(), bf.clone(), text()).size().x + if *primary { 62.0 } else { 44.0 }).collect();
            let gap = 12.0;
            let mut x = cx - (bw.iter().sum::<f32>() + gap * (bw.len() as f32 - 1.0)) / 2.0;
            let by = photo.bottom() + 116.0;
            for ((label, primary, key), w) in buttons.iter().zip(&bw) {
                let r = Rect::from_min_size(pos2(x, by - 21.0), vec2(*w, 42.0));
                let resp = ui.interact(r, ui.scope_id().with(("hero-btn", *key)), Sense::click());
                let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                let (fill, col) = if *primary { (lerp_col(text(), faint(), h), bg()) } else { (ink((34.0 + 18.0 * h) as u8), text()) };
                p.rect_filled(r, CornerRadius::same(21), fill);
                if *primary {
                    play_triangle(&p, pos2(r.left() + 26.0, r.center().y), 6.5, col);
                    p.text(pos2(r.left() + 40.0, r.center().y), egui::Align2::LEFT_CENTER, *label, bf.clone(), col);
                } else {
                    emoji::text(&p, r.center(), egui::Align2::CENTER_CENTER, *label, bf.clone(), col);
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    match key {
                        0 => play = Some(0),
                        1 => shuffle_all = true,
                        _ => {
                            let url = if a.url.is_empty() { format!("https://soundcloud.com/users/{}", a.id) } else { a.url.clone() };
                            self.open_on_site(&url, if following { tl("フォロー解除") } else { tl("フォロー") });
                        }
                    }
                }
                x += w + gap;
            }
            ui.add_space(10.0);
            if let Some(t) = self.artist_tabs(ui) {
                tab_pick = Some(t);
            }
            if self.tab == Tab::Playlists {
                match self.playlist.clone() {
                    None => pl_pick = self.playlist_rows(ui),
                    Some(pl) => {
                        ui.horizontal(|ui| {
                            ui.add_space(PAD);
                            if pill_button(ui, tl("‹  プレイリスト"), false).clicked() {
                                pl_back = true;
                            }
                            ui.add_space(8.0);
                            ui.label(RichText::new(&pl.title).font(bold(18.0)).color(text()));
                            ui.label(RichText::new(tlf(tl("{} 曲"), &[&pl.count])).size(13.0).color(dim()));
                        });
                        ui.add_space(8.0);
                    }
                }
            }
            // Followers / following: their photos in a grid, each to their profile.
            let people = matches!(self.tab, Tab::Followers | Tab::Following);
            if people {
                let list = self.artist_people.clone();
                if let Some(i) = self.card_grid(ui, &list) {
                    people_pick = list.get(i).cloned();
                }
                if list.is_empty() && !self.searching {
                    ui.horizontal(|ui| {
                        ui.add_space(PAD);
                        ui.label(RichText::new(if self.tab == Tab::Followers { tl("フォロワーはいません") } else { tl("フォローしている人はいません") }).color(dim()));
                    });
                }
                if self.searching {
                    let (r, _) = ui.allocate_exact_size(vec2(full, 48.0), Sense::hover());
                    spinner(ui.painter(), r.center(), ui.input(|i| i.time) as f32);
                    ctx.request_repaint();
                }
            }
            // About: what they wrote, a line that's a link clickable, then their links.
            if self.tab == Tab::About {
                ui.add_space(6.0);
                let mut clicked_link: Option<String> = None;
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    ui.vertical(|ui| {
                        ui.set_max_width((full - 2.0 * PAD).min(760.0));
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if a.bio.is_empty() && a.links.is_empty() {
                            ui.label(RichText::new(tl("自己紹介はありません")).color(dim()));
                        }
                        let link = |ui: &mut egui::Ui, text: &str, url: &str| -> bool {
                            let r = ui.add(egui::Label::new(RichText::new(text).size(14.0).color(Color32::from_rgb(110, 160, 255))).sense(Sense::click())).on_hover_text(url);
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            r.clicked()
                        };
                        let bio_w = ui.available_width();
                        for line in a.bio.lines() {
                            let l = line.trim();
                            if l.is_empty() {
                                ui.add_space(6.0);
                            } else if let Some(url) = emoji::linked(ui, l, FontId::proportional(14.0), text(), bio_w) {
                                clicked_link = Some(url);
                            }
                        }
                        if !a.links.is_empty() {
                            ui.add_space(10.0);
                            for (title, url) in &a.links {
                                if link(ui, title, url) {
                                    clicked_link = Some(url.clone());
                                }
                            }
                        }
                    });
                });
                if let Some(url) = clicked_link {
                    self.open_link(&ui.ctx().clone(), url);
                }
            }
            let hide = people || self.tab == Tab::About || self.tab == Tab::Playlists && self.playlist.is_none();
            // As soundcloud.com's profile: each song with its waveform (a playlist's opened
            // here stays a numbered list).
            for (i, t) in tracks.iter().enumerate().filter(|_| !hide) {
                if self.playlist.is_some() {
                    let (r, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
                    let r = Rect::from_min_max(pos2(r.left() + PAD - 8.0, r.top() + 2.0), pos2(r.right() - PAD + 8.0, r.bottom() - 2.0));
                    if self.song_row(ui, r, t, ("artist-song", i), Some(i), true).clicked() {
                        play = Some(i);
                    }
                    continue;
                }
                let (r, _) = ui.allocate_exact_size(vec2(full, 186.0), Sense::hover());
                let act = self.wave_card(ui, r, r.top() + 16.0, t, ("artist-song", i), now_id, now_pos, Some(&t.created));
                if act.0 {
                    play = Some(i);
                }
                art_pause |= act.1;
                if let Some(u) = act.2.filter(|u| u.id != a.id) {
                    art_user = Some(u);
                }
            }
            if !hide && tracks.is_empty() && !self.searching {
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    ui.label(RichText::new(tl("曲がありません")).color(dim()));
                });
            }
            if !hide && self.next.is_some() && !tracks.is_empty() {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    more = pill_button(ui, if self.searching { tl("読み込み中…") } else { tl("もっと見る") }, false).clicked() && !self.searching;
                });
            }
            ui.add_space(24.0);
        });
        if art_pause {
            self.toggle_pause();
        }
        if let Some(c) = people_pick {
            self.open_card(&ctx, c);
        }
        if let Some(u) = art_user {
            self.open_artist(&ctx, u);
        }
                if shuffle_all && !self.tracks.is_empty() {
            self.shuffle = true;
            self.queue = self.tracks.clone();
            shuffle_vec(&mut self.queue);
            self.play(&ctx, 0);
        } else if let Some(i) = play {
            if let Some(i) = self.tracks.iter().skip(i).position(|t| t.transcoding.is_some()).map(|k| k + i) {
                self.play_from_list(&ctx, i);
            }
        }
        if let Some(t) = tab_pick {
            self.load_tab(&ctx, t);
        }
        if let Some(pl) = pl_pick {
            self.open_playlist(&ctx, pl);
        }
        if pl_back {
            self.playlist = None;
            self.tracks.clear();
        }
        if more {
            let n = self.next.clone();
            self.searching = true;
            let (api, tx, ctx2, tab) = (self.api.clone(), self.tx.clone(), ctx.clone(), self.tab);
            let user_id = a.id;
            std::thread::spawn(move || {
                let msg = match n.map(|u| api.page(&u)) {
                    Some(Ok(page)) => Msg::ArtistMore { user_id, tab, page },
                    Some(Err(e)) => Msg::Error(tlf(tl("読み込めませんでした: {}"), &[&e])),
                    None => return,
                };
                let _ = tx.send(msg);
                ctx2.request_repaint();
            });
        }
    }

    fn queue_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut play = None;
        let queue = self.queue.clone();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            let full = ui.available_width();
            let (h, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
            emoji::text(ui.painter(), pos2(h.left() + PAD, h.center().y), egui::Align2::LEFT_CENTER, tl("再生キュー"), bold(28.0), text());
            if queue.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    ui.label(RichText::new(tl("まだ曲がありません。検索結果から曲を再生すると、ここに並びます。")).color(dim()));
                });
            }
            for (i, t) in queue.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
                let r = Rect::from_min_max(pos2(r.left() + PAD - 8.0, r.top() + 2.0), pos2(r.right() - PAD + 8.0, r.bottom() - 2.0));
                if self.song_row(ui, r, t, ("queue", i), Some(i), true).clicked() {
                    play = Some(i);
                }
            }
            ui.add_space(24.0);
        });
        if let Some(i) = play {
            self.play(&ctx, i);
        }
    }

    /// The artist page's tabs, drawn like SoundCloud's: plain labels on a hairline, the
    /// chosen one in orange with an orange line under it.
    fn artist_tabs(&mut self, ui: &mut egui::Ui) -> Option<Tab> {
        let mut picked = None;
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let p = ui.painter().clone();
        p.line_segment([pos2(line.left() + PAD, line.bottom()), pos2(line.right() - PAD, line.bottom())], Stroke::new(1.0, ink(28)));
        let mut x = line.left() + PAD + 4.0;
        for (tab, label) in [(Tab::Top, tl("人気曲")), (Tab::Tracks, tl("すべての曲")), (Tab::Reposts, tl("リポスト")), (Tab::Playlists, tl("プレイリスト")), (Tab::Followers, tl("フォロワー")), (Tab::Following, tl("フォロー中")), (Tab::About, tl("概要"))] {
            let font = FontId::proportional(16.0);
            let w = ui.fonts_mut(|f| f.layout_no_wrap(label.into(), font.clone(), text()).size().x);
            let r = Rect::from_min_max(pos2(x, line.top()), pos2(x + w, line.bottom()));
            let resp = ui.interact(r.expand2(vec2(8.0, 0.0)), ui.scope_id().with(("tab", label)), Sense::click());
            let active = self.tab == tab;
            let col = if active { accent() } else if resp.hovered() { text() } else { dim() };
            emoji::text(&p, pos2(x, line.center().y + 2.0), egui::Align2::LEFT_CENTER, label, font, col);
            if active {
                p.rect_filled(Rect::from_min_max(pos2(x, line.bottom() - 2.0), pos2(x + w, line.bottom() + 1.0)), 0, accent());
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !active {
                picked = Some(tab);
            }
            x += w + 34.0;
        }
        ui.add_space(12.0);
        picked
    }

    /// The artist's playlists: cover, title, how many songs and how long.
    fn playlist_rows(&mut self, ui: &mut egui::Ui) -> Option<Playlist> {
        let ctx = ui.ctx().clone();
        let mut picked = None;
        if self.playlists.is_empty() && !self.searching {
            ui.horizontal(|ui| {
                ui.add_space(PAD);
                ui.label(RichText::new(tl("プレイリストはありません")).color(dim()));
            });
        }
        for pl in self.playlists.clone() {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click());
            let rect = Rect::from_min_max(pos2(rect.left() + PAD - 8.0, rect.top()), pos2(rect.right() - PAD + 8.0, rect.bottom()));
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(8), ink(12));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let art = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(76.0, 76.0));
            p.rect_filled(art.translate(vec2(6.0, -4.0)), CornerRadius::same(6), ink(30));
            let tex = self.art(&ctx, &pl.artwork);
            draw_art_rounded(p, art, tex.as_ref(), 6);
            let x = art.right() + 20.0;
            emoji::text(&p, pos2(x, rect.center().y - 12.0), egui::Align2::LEFT_CENTER, elide(&pl.title, rect.width() - 160.0, 15.0), bold(15.0), text());
            let sub = tlf(tl("プレイリスト  ·  {} 曲  ·  {}"), &[&pl.count, &fmt_time(pl.duration_ms as f64 / 1000.0)]);
            emoji::text(&p, pos2(x, rect.center().y + 13.0), egui::Align2::LEFT_CENTER, sub, FontId::proportional(13.0), dim());
            if resp.clicked() {
                picked = Some(pl);
            }
        }
        picked
    }

    /// Now playing, as in ytm-rs: a chevron to close it top left, the cover with the
    /// song under it on the left, Up next on the right.
    fn now_playing(&mut self, ui: &mut egui::Ui, slide: f32) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect().translate(vec2(0.0, slide));
        let Some(idx) = self.current else { return };
        let Some(track) = self.queue.get(idx).cloned() else { return };
        let p = ui.painter().clone();

        // Top: its buttons are in the notches (as ytm-rs); the strip moves the window.
        let side_on = ctx.animate_bool_with_time(egui::Id::unique("np-side"), self.np_side, 0.3);
        window_drag(ui, Rect::from_min_size(area.min, vec2(area.width(), 48.0)), "np-drag");
        // As ytm-rs: the notches are now playing's only while it's open; closing, they're
        // the page's again at once (nothing in them slides with the sheet).
        if self.np_open {
            self.np_notch(ui, &track);
        }

        let content = Rect::from_min_max(pos2(area.left() + 64.0, area.top() + 64.0), pos2(area.right() - 48.0, area.bottom() - 24.0));
        let list_w = (content.width() * 0.44).clamp(320.0, 620.0);
        let left = Rect::from_min_max(content.min, pos2(egui::lerp(content.right()..=content.right() - list_w - 56.0, side_on), content.bottom()));
        let extra = if self.wave_on { 72.0 } else { 0.0 };
        let side = (left.height() - 100.0 - extra).min(left.width()).clamp(180.0, 600.0);
        let block = side + 84.0 + extra;
        let top = left.top() + ((left.height() - block) / 2.0).max(0.0);
        let art = Rect::from_min_size(pos2(left.center().x - side / 2.0, top), Vec2::splat(side));
        self.draw_viz(&ctx, &p, area, art);
        for k in 1..=6 {
            let r = art.expand(k as f32 * 4.0).translate(vec2(0.0, 10.0));
            p.rect_filled(r, CornerRadius::same(8 + k * 4), Color32::from_black_alpha(14));
        }
        let big = track.artwork.as_deref().and_then(|u| self.image(&ctx, u, Kind::Big)).or_else(|| self.art(&ctx, &track.artwork));
        draw_art_rounded(&p, art, big.as_ref(), 8);
        // The cover plays and pauses; hovering shows which it will do.
        let cover = ui.interact(art, ui.scope_id().with("np-cover"), Sense::click());
        if self.fullscreen {
            self.cover_player(ui, &track, art, &cover);
        } else if cover.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            let c = art.center();
            p.circle_filled(c, 38.0, Color32::from_black_alpha(150));
            if self.paused || self.song.is_none() {
                play_triangle(&p, c, 14.0, Color32::WHITE);
            } else {
                for dx in [-7.0f32, 7.0] {
                    p.rect_filled(Rect::from_center_size(c + vec2(dx, 0.0), vec2(7.0, 26.0)), 2, Color32::WHITE);
                }
            }
        }
        if cover.clicked() {
            self.toggle_pause();
        }
        emoji::text(&p, pos2(art.left(), art.bottom() + 30.0), egui::Align2::LEFT_CENTER, elide(&track.title, side, 22.0), bold(22.0), text());
        let ar = emoji::text(&p, pos2(art.left(), art.bottom() + 56.0), egui::Align2::LEFT_CENTER, elide(&track.artist, side, 15.0), FontId::proportional(15.0), ink(200));
        // The artist's name goes to their page.
        if track.uploader.id != 0 {
            let ah = ui.interact(ar, ui.scope_id().with("np-artist"), Sense::click());
            if ah.hovered() {
                p.line_segment([pos2(ar.left(), ar.bottom()), pos2(ar.right(), ar.bottom())], Stroke::new(1.0, ink(200)));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if ah.clicked() {
                self.np_open = false;
                self.open_artist(&ui.ctx().clone(), track.uploader.clone());
            }
        }
        let mut meta = Vec::new();
        if !track.genre.is_empty() {
            meta.push(track.genre.clone());
        }
        if track.plays > 0 {
            meta.push(tlf(tl("{} 回再生"), &[&fmt_count(track.plays)]));
        }
        if track.snipped {
            meta.push(tl("試聴のみ").into());
        }
        emoji::text(&p, pos2(art.left(), art.bottom() + 78.0), egui::Align2::LEFT_CENTER, meta.join("  ·  "), FontId::proportional(12.5), ink(140));
        if self.wave_on {
            self.np_wave(ui, &track, Rect::from_min_size(pos2(art.left(), art.bottom() + 100.0), vec2(side, 46.0)));
        }

        let list = Rect::from_min_max(pos2(content.right() - list_w, content.top()), content.max);
        if side_on < 0.98 {
            return;
        }
        match self.np_tab {
            NpTab::Next => {}
            NpTab::About => return self.np_about(ui, list, &track),
            NpTab::Comments => return self.np_comments(ui, list, &track),
        }
        // Up next: the queue from the song playing, which is first and lit.
        let mut clicked = None;
        let queue = self.queue.clone();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        egui::ScrollArea::vertical().id_salt("upnext").auto_shrink([false; 2]).show(&mut child, |ui| {
            for (i, t) in queue.iter().enumerate().skip(idx) {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
                let r = r.shrink2(vec2(0.0, 2.0));
                if self.song_row(ui, r, t, ("next", i), None, false).clicked() && i != idx {
                    clicked = Some(i);
                }
            }
            if idx + 1 >= queue.len() {
                ui.add_space(10.0);
                ui.label(RichText::new(tl("  キューの最後の曲です")).size(13.0).color(dim()));
            }
        });
        if let Some(i) = clicked {
            self.play(&ctx, i);
        }
    }

    /// Now playing's seek bar as soundcloud.com's: the song's waveform, orange as far as it's
    /// played, with the comments' pictures under it where they were left. Pointing at one shows
    /// it; while it plays, the comment just passed pops up for a few seconds.
    fn np_wave(&mut self, ui: &mut egui::Ui, track: &Track, wr: Rect) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let dur = (track.duration_ms as f64 / 1000.0).max(1.0);
        // This song's comments (the comments tab shares them).
        if self.comments.as_ref().is_none_or(|(id, _, _)| *id != track.id) && !self.comments_loading {
            self.load_comments(&ctx, track.id, None);
        }
        let resp = ui.interact(wr.expand2(vec2(0.0, 4.0)), ui.scope_id().with("np-wave"), Sense::click_and_drag());
        let pos = self.song.as_ref().map_or(0.0, |s| s.position());
        let mut frac = (self.seek_drag.unwrap_or(pos) / dur).clamp(0.0, 1.0) as f32;
        if let Some(m) = resp.interact_pointer_pos() {
            let f = ((m.x - wr.left()) / wr.width()).clamp(0.0, 1.0);
            if resp.dragged() {
                self.seek_drag = Some(f as f64 * dur);
                frac = f;
            }
            if resp.clicked() || resp.drag_stopped() {
                self.seek_drag = None;
                if let Some(sg) = &self.song {
                    sg.seek(f as f64 * dur);
                }
                frac = f;
            }
        }
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let mid = wr.top() + wr.height() * 0.7;
        let data = track.waveform.clone().and_then(|u| self.wave(&ctx, &u));
        let n = (wr.width() / 3.0) as usize;
        let hover_f = resp.hover_pos().map(|m| ((m.x - wr.left()) / wr.width()).clamp(0.0, 1.0));
        for k in 0..n {
            let x = wr.left() + k as f32 * 3.0;
            let v = data.as_ref().map_or(0.08, |d| d[(k * d.len() / n.max(1)).min(d.len() - 1)]).max(0.04);
            let kf = k as f32 / n as f32;
            let on = kf < frac;
            let lit = hover_f.is_some_and(|h| kf < h && !on);
            let col = if on { accent() } else if lit { ink(200) } else { ink(120) };
            let refl = if on { accent_a(90) } else { ink(45) };
            p.rect_filled(Rect::from_min_max(pos2(x, mid - v * (mid - wr.top())), pos2(x + 2.0, mid)), 0, col);
            p.rect_filled(Rect::from_min_max(pos2(x, mid + 1.0), pos2(x + 2.0, mid + 1.0 + v * (wr.bottom() - mid))), 0, refl);
        }
        emoji::text(&p, pos2(wr.left(), wr.bottom() + 30.0), egui::Align2::LEFT_CENTER, fmt_time(frac as f64 * dur), FontId::proportional(11.5), dim());
        emoji::text(&p, pos2(wr.right(), wr.bottom() + 30.0), egui::Align2::RIGHT_CENTER, fmt_time(dur), FontId::proportional(11.5), dim());
        // The comments' pictures along the bottom edge.
        let list: Vec<api::Comment> = match &self.comments {
            _ if !self.wave_comments => Vec::new(),
            Some((id, l, _)) if *id == track.id => l.iter().filter(|c| c.at_ms.is_some()).cloned().collect(),
            _ => Vec::new(),
        };
        let y = wr.bottom() + 8.0;
        let mut shown: Option<(f32, api::Comment)> = None;
        let pointer = resp.hover_pos().or_else(|| ui.input(|i| i.pointer.hover_pos()));
        for c in &list {
            let x = wr.left() + (c.at_ms.unwrap_or(0) as f64 / 1000.0 / dur).clamp(0.0, 1.0) as f32 * wr.width();
            let r = Rect::from_center_size(pos2(x, y), Vec2::splat(14.0));
            let tex = self.art(&ctx, &c.avatar);
            draw_art_rounded(&p, r, tex.as_ref(), 7);
            if pointer.is_some_and(|m| r.expand(2.0).contains(m)) {
                shown = Some((x, c.clone()));
            }
        }
        // Playing: the comment just passed, for 3 s.
        if shown.is_none() && !self.paused {
            if let Some(c) = list.iter().filter(|c| {
                let at = c.at_ms.unwrap_or(0) as f64 / 1000.0;
                at <= pos && pos - at < 3.0
            }).max_by_key(|c| c.at_ms) {
                let x = wr.left() + (c.at_ms.unwrap_or(0) as f64 / 1000.0 / dur).clamp(0.0, 1.0) as f32 * wr.width();
                shown = Some((x, c.clone()));
            }
        }
        // As soundcloud.com: a line up from the picture, and "name  comment" on one line beside it.
        if let Some((x, c)) = shown {
            let over = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("np-wave-tip")));
            over.rect_filled(Rect::from_min_max(pos2(x - 0.5, wr.top()), pos2(x + 0.5, y - 7.0)), 0, Color32::from_white_alpha(150));
            let body: String = c.body.split_whitespace().collect::<Vec<_>>().join(" ");
            let name_w = emoji::width(&over, &c.user, bold(12.0)).min(160.0);
            let body = elide(&body, 340.0, 12.5);
            let body_w = emoji::width(&over, &body, FontId::proportional(12.5));
            let w = name_w + body_w + 20.0;
            let left = if x + 10.0 + w <= wr.right() + 60.0 { x + 10.0 } else { x - 10.0 - w };
            let cy = y;
            let band = Rect::from_min_size(pos2(left - 4.0, cy - 10.0), vec2(w + 8.0, 20.0));
            over.rect_filled(band, 3, Color32::from_black_alpha(150));
            emoji::text(&over, pos2(left + 2.0, cy), egui::Align2::LEFT_CENTER, elide(&c.user, 160.0, 12.0), bold(12.0), accent());
            emoji::text(&over, pos2(left + 2.0 + name_w + 10.0, cy), egui::Align2::LEFT_CENTER, body, FontId::proportional(12.5), Color32::WHITE);
        }
        if !list.is_empty() && !self.paused {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// The visualizer: analyses what's playing now and draws the chosen style (Bars and Wave
    /// over the backdrop, Ring and Pulse behind the cover).
    fn draw_viz(&mut self, ctx: &egui::Context, p: &egui::Painter, area: Rect, art: Rect) {
        let style = self.viz_style;
        if style == viz::Style::Off {
            return;
        }
        let now = ctx.input(|i| i.time);
        let dt = if self.viz_at == 0.0 { 0.016 } else { (now - self.viz_at) as f32 };
        self.viz_at = now;
        let song = self.song.as_ref().filter(|_| !self.paused);
        let samples = song.map(|s| (s.recent(viz::N), s.rate));
        let playing = song.is_some();
        self.viz.update(samples.as_ref().map(|(x, _)| x.as_slice()), samples.as_ref().map_or(44100, |(_, r)| *r), dt);
        // The cover's colours (the blurred backdrop's load works them out), eased in.
        let url = self.current.and_then(|i| self.queue.get(i)).and_then(|t| t.artwork.clone());
        let want = match &url {
            Some(u) => {
                if !self.accents.contains_key(u) {
                    let _ = self.image(ctx, u, Kind::Blur);
                }
                self.accents.get(u).copied().unwrap_or(self.viz_colors)
            }
            None => (accent(), Color32::WHITE),
        };
        let k = 1.0 - (-dt.clamp(0.0, 0.1) * 3.0).exp();
        self.viz_colors = (viz::approach(self.viz_colors.0, want.0, k), viz::approach(self.viz_colors.1, want.1, k));
        if self.viz_colors != want {
            ctx.request_repaint();
        }
        let colors = self.viz_colors;
        match style {
            viz::Style::Bars => self.viz.draw_area(p, style, area, colors),
            viz::Style::Wave => self.viz.draw_area(p, style, Rect::from_min_max(pos2(area.left(), area.bottom() - 240.0), area.max), colors),
            _ => self.viz.draw_behind(p, style, art, colors),
        }
        if playing || !self.viz.still() {
            ctx.request_repaint();
        }
    }

    fn set_viz(&mut self, style: viz::Style) {
        self.viz_style = style;
        let _ = std::fs::write(viz_path(), style.key());
    }

    /// Now playing's About: the numbers, then the uploader's description.
    fn np_about(&mut self, ui: &mut egui::Ui, list: Rect, t: &Track) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        egui::ScrollArea::vertical().id_salt("about").auto_shrink([false; 2]).show(&mut child, |ui| {
            let w = ui.available_width() - 12.0;
            let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
            emoji::text(ui.painter(), r.left_center(), egui::Align2::LEFT_CENTER, elide(&t.title, w, 20.0), bold(20.0), text());
            let mut stats = vec![tlf(tl("▶ {} 回再生"), &[&fmt_count(t.plays)]), format!("♥ {}", fmt_count(t.likes)), tlf(tl("コメント {}"), &[&fmt_count(t.comments)])];
            if let Some(d) = t.created.get(..10) {
                stats.push(d.replace('-', "/"));
            }
            ui.label(RichText::new(stats.join("   ·   ")).size(13.0).color(dim()));
            if !t.genre.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("#{}", t.genre)).size(13.0).color(accent()));
            }
            ui.add_space(14.0);
            let frame = egui::Frame::NONE.fill(Color32::from_black_alpha(60)).corner_radius(CornerRadius::same(10)).inner_margin(16.0);
            frame.show(ui, |ui| {
                ui.set_width(w - 32.0);
                if t.description.is_empty() {
                    ui.label(RichText::new(tl("概要はありません")).size(14.0).color(dim()));
                } else {
                    if let Some(url) = emoji::linked(ui, &t.description, FontId::proportional(14.5), text(), w - 32.0) {
                        self.open_link(&ui.ctx().clone(), url);
                    }
                }
            });
            ui.add_space(20.0);
        });
    }

    /// Now playing's comments: who, when (and where in the song: click to jump there), what.
    fn np_comments(&mut self, ui: &mut egui::Ui, list: Rect, t: &Track) {
        let ctx = ui.ctx().clone();
        let have = self.comments.as_ref().is_some_and(|(id, _, _)| *id == t.id);
        if !have && !self.comments_loading {
            self.load_comments(&ctx, t.id, None);
        }
        let mut seek = None;
        let mut open_user: Option<User> = None;
        let mut more = None;
        ui.painter().rect_filled(list, CornerRadius::same(10), Color32::from_black_alpha(60));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink2(vec2(16.0, 10.0))));
        let (comments, next) = match &self.comments {
            Some((id, c, n)) if *id == t.id => (c.clone(), n.clone()),
            _ => (Vec::new(), None),
        };
        let mut open_url: Option<String> = None;
        egui::ScrollArea::vertical().id_salt(("comments", t.id)).auto_shrink([false; 2]).show(&mut child, |ui| {
            let w = ui.available_width() - 12.0;
            if comments.is_empty() {
                ui.add_space(12.0);
                ui.label(RichText::new(if self.comments_loading { tl("読み込み中…") } else { tl("コメントはまだありません") }).size(14.0).color(dim()));
            }
            for (i, c) in comments.iter().enumerate() {
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let (a, ar) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    let tex = self.art(&ctx, &c.avatar);
                    draw_art_rounded(ui.painter(), a, tex.as_ref(), 18);
                    if ar.hovered() {
                        ui.painter().circle_stroke(a.center(), 18.5, Stroke::new(1.5, ink(120)));
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if ar.clicked() {
                        open_user = Some(c.who.clone());
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_width(w - 50.0);
                        ui.horizontal(|ui| {
                            let (r, nr) = ui.allocate_exact_size(vec2(emoji::width(ui.painter(), &c.user, bold(13.0)), 18.0), Sense::click());
                            emoji::text(ui.painter(), r.left_center(), egui::Align2::LEFT_CENTER, &c.user, bold(13.0), text());
                            if nr.hovered() {
                                ui.painter().line_segment([pos2(r.left(), r.bottom() - 1.0), pos2(r.right(), r.bottom() - 1.0)], Stroke::new(1.0, text()));
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if nr.clicked() {
                                open_user = Some(c.who.clone());
                            }
                            if let Some(ms) = c.at_ms {
                                let at = egui::Button::new(RichText::new(fmt_time(ms as f64 / 1000.0)).size(12.0).color(accent())).frame(false);
                                if ui.add(at).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    seek = Some(ms as f64 / 1000.0);
                                }
                            }
                            ui.label(RichText::new(ago(&c.created)).size(12.0).color(faint()));
                        });
                        if let Some(url) = emoji::linked(ui, &c.body, FontId::proportional(14.0), text(), w - 50.0) {
                            open_url = Some(url);
                        }
                    });
                });
                if i + 1 < comments.len() {
                    ui.add_space(6.0);
                    let (l, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
                    ui.painter().rect_filled(l, 0, ink(14));
                }
            }
            if let Some(n) = &next {
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    if pill_button(ui, if self.comments_loading { tl("読み込み中…") } else { tl("もっと見る") }, false).clicked() && !self.comments_loading {
                        more = Some(n.clone());
                    }
                });
            }
            ui.add_space(20.0);
        });
        if let Some(u) = open_user.filter(|u| u.id != 0) {
            self.np_open = false;
            self.open_artist(&ctx, u);
        }
        if let Some(url) = open_url {
            self.open_link(&ctx, url);
        }
        if let (Some(s), Some(song)) = (seek, &self.song) {
            song.seek(s);
        }
        if let Some(n) = more {
            self.load_comments(&ctx, t.id, Some(n));
        }
    }

    fn load_comments(&mut self, ctx: &egui::Context, id: u64, more: Option<String>) {
        self.comments_loading = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let append = more.is_some();
            let msg = match api.comments(id, more.as_deref()) {
                Ok((list, next)) => Msg::Comments { id, list, next, append },
                Err(_) => Msg::Comments { id, list: Vec::new(), next: None, append },
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    /// Into the mini player (or its other look, when already in it), or back to the big window.
    fn set_mini(&mut self, ctx: &egui::Context, on: bool) {
        use egui::ViewportCommand as V;
        let size = if self.mini_square { vec2(220.0, 220.0) } else { vec2(360.0, 88.0) };
        if on {
            if self.fullscreen {
                self.set_fullscreen(ctx, false);
            }
            if !self.mini {
                let (outer, max) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().maximized.unwrap_or(false)));
                self.mini_back = outer.map(|r| (r, max));
                self.np_open = false;
                if max {
                    ctx.send_viewport_cmd(V::Maximized(false));
                }
            }
            self.mini = true;
            ctx.send_viewport_cmd(V::MinInnerSize(size));
            ctx.send_viewport_cmd(V::InnerSize(size));
            // Bottom right of the screen, above the taskbar, unless it was put somewhere.
            let at = std::fs::read_to_string(prefs_path().with_file_name("mini_pos.txt")).ok().and_then(|v| {
                let (x, y) = v.trim().split_once(',')?;
                Some(pos2(x.parse().ok()?, y.parse().ok()?))
            });
            let mon = ctx.input(|i| i.viewport().monitor_size);
            let at = at.or_else(|| mon.map(|m| pos2(m.x - size.x - 24.0, m.y - size.y - 72.0)));
            // Kept on the screen (the other look may be bigger than where the last one was).
            let at = at.map(|a| match mon {
                Some(m) => pos2(a.x.clamp(0.0, (m.x - size.x).max(0.0)), a.y.clamp(0.0, (m.y - size.y - 48.0).max(0.0))),
                None => a,
            });
            if let Some(at) = at {
                ctx.send_viewport_cmd(V::OuterPosition(at));
            }
            ctx.send_viewport_cmd(V::WindowLevel(if self.mini_pin { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
        } else if self.mini {
            self.mini = false;
            if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                let _ = std::fs::write(prefs_path().with_file_name("mini_pos.txt"), format!("{},{}", r.left().round(), r.top().round()));
            }
            ctx.send_viewport_cmd(V::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(V::MinInnerSize(vec2(820.0, 520.0)));
            match self.mini_back.take() {
                Some((r, max)) => {
                    ctx.send_viewport_cmd(V::InnerSize(r.size()));
                    ctx.send_viewport_cmd(V::OuterPosition(r.min));
                    if max {
                        ctx.send_viewport_cmd(V::Maximized(true));
                    }
                }
                None => ctx.send_viewport_cmd(V::InnerSize(vec2(1280.0, 800.0))),
            }
        }
    }

    /// Settings: what the chosen mini player looks like, with the song playing now.
    fn mini_preview(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let t = ctx.animate_bool_with_time(egui::Id::unique("mini-preview"), self.mini_square, 0.2);
        let (area, _) = ui.allocate_exact_size(vec2(420.0, 130.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(area, 12, ink(8));
        let track = self.current.and_then(|i| self.queue.get(i)).cloned();
        let tex = track.as_ref().and_then(|t| t.artwork.as_deref().and_then(|u| self.image(&ctx, u, Kind::Big)).or_else(|| self.art(&ctx, &t.artwork)));
        let title = track.as_ref().map_or_else(|| "SoundPuff".to_string(), |t| t.title.clone());
        let artist = track.as_ref().map_or(String::new(), |t| t.artist.clone());
        let disc_play = |p: &egui::Painter, c: Pos2, r: f32, disc: Color32, on: Color32| {
            p.circle_filled(c, r, disc);
            play_triangle(p, c, r * 0.42, on);
        };
        // Half size, the wide bar fading into the square as the choice changes.
        if t < 1.0 {
            let a = 1.0 - t;
            let r = Rect::from_center_size(area.center(), vec2(270.0, 66.0));
            let p = p.with_clip_rect(area);
            p.rect_filled(r, 10, shade(60).gamma_multiply(a));
            let art = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(48.0, 48.0));
            draw_art_rounded(&p, art, tex.as_ref(), 6);
            p.rect_filled(art, 6, Color32::from_black_alpha((t * 255.0) as u8));
            let tx = art.right() + 10.0;
            emoji::text(&p, pos2(tx, r.top() + 17.0), egui::Align2::LEFT_CENTER, elide(&title, r.right() - tx - 50.0, 12.0), bold(12.0), text().gamma_multiply(a));
            emoji::text(&p, pos2(tx, r.top() + 31.0), egui::Align2::LEFT_CENTER, elide(&artist, r.right() - tx - 10.0, 10.5), FontId::proportional(10.5), dim().gamma_multiply(a));
            skip_icon(&p, pos2(tx + 7.0, r.top() + 49.0), false, dim().gamma_multiply(a));
            disc_play(&p, pos2(tx + 32.0, r.top() + 49.0), 10.0, text().gamma_multiply(a), bg().gamma_multiply(a));
            skip_icon(&p, pos2(tx + 57.0, r.top() + 49.0), true, dim().gamma_multiply(a));
            p.rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 2.0), vec2(r.width() * 0.4, 2.0)), 0, accent().gamma_multiply(a));
        }
        if t > 0.0 {
            let r = Rect::from_center_size(area.center(), vec2(112.0, 112.0));
            p.rect_filled(r, 10, shade(40).gamma_multiply(t));
            if let Some(tx) = &tex {
                p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(r, 10, Color32::WHITE.gamma_multiply(t)).with_texture(tx.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))));
            }
            let band = Rect::from_min_max(pos2(r.left(), r.bottom() - 46.0), r.max);
            p.rect_filled(band, CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 }, Color32::from_black_alpha((165.0 * t) as u8));
            let w = Color32::WHITE.gamma_multiply(t);
            emoji::text(&p, pos2(band.left() + 7.0, band.top() + 9.0), egui::Align2::LEFT_CENTER, elide(&title, band.width() - 14.0, 9.5), bold(9.5), w);
            p.rect_filled(Rect::from_min_size(pos2(band.left() + 7.0, band.top() + 18.0), vec2((band.width() - 14.0) * 0.4, 2.0)), 1, accent().gamma_multiply(t));
            let cy = band.bottom() - 13.0;
            skip_icon(&p, pos2(r.center().x - 22.0, cy), false, w);
            disc_play(&p, pos2(r.center().x, cy), 8.0, w, Color32::from_gray(20).gamma_multiply(t));
            skip_icon(&p, pos2(r.center().x + 22.0, cy), true, w);
        }
        if t > 0.0 && t < 1.0 {
            ctx.request_repaint();
        }
    }

    /// The mini player: the cover, the song, previous / play / next, and pin, back and close.
    fn mini_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let s = ctx.content_rect();
        let p = ui.painter().clone();
        let track = self.current.and_then(|i| self.queue.get(i)).cloned();
        let tex = track.as_ref().and_then(|t| t.artwork.as_deref().and_then(|u| self.image(&ctx, u, Kind::Big)).or_else(|| self.art(&ctx, &t.artwork)));
        let (pos, total) = match (&self.song, &track) {
            (Some(sg), Some(t)) => (sg.position(), t.duration_ms as f64 / 1000.0),
            _ => (0.0, 0.0),
        };
        let frac = if total > 0.0 { (pos / total).clamp(0.0, 1.0) as f32 } else { 0.0 };
        // Dragging anywhere moves it.
        let drag = ui.interact(s, egui::Id::unique("mini-drag"), Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            self.set_mini(&ctx, false);
        }
        let hover = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|m| s.contains(m));
        let title = track.as_ref().map_or_else(|| tl("曲を選んでください").to_string(), |t| t.title.clone());
        let artist = track.as_ref().map_or(String::new(), |t| t.artist.clone());
        let playing = self.song.is_some() && !self.paused;
        let btn = |ui: &mut egui::Ui, c: Pos2, r: f32, id: &str| ui.interact(Rect::from_center_size(c, Vec2::splat(r * 2.0)), egui::Id::unique(("mini", id)), Sense::click());
        let fg_hov = |r: &egui::Response, base: Color32| if r.hovered() { Color32::WHITE } else { base };
        let (prev_c, play_c, next_c, light);
        if self.mini_square {
            p.rect_filled(s, 0, shade(40));
            draw_art_rounded(&p, s, tex.as_ref(), 0);
            let band = Rect::from_min_max(pos2(s.left(), s.bottom() - 92.0), s.max);
            p.rect_filled(band, 0, Color32::from_black_alpha(165));
            emoji::text(&p, pos2(band.left() + 12.0, band.top() + 16.0), egui::Align2::LEFT_CENTER, elide(&title, s.width() - 24.0, 13.0), bold(13.0), Color32::WHITE);
            emoji::text(&p, pos2(band.left() + 12.0, band.top() + 33.0), egui::Align2::LEFT_CENTER, elide(&artist, s.width() - 24.0, 11.5), FontId::proportional(11.5), Color32::from_gray(200));
            let line = Rect::from_min_size(pos2(band.left() + 12.0, band.top() + 46.0), vec2(band.width() - 24.0, 3.0));
            p.rect_filled(line, 2, Color32::from_white_alpha(60));
            accent_bar(&p, Rect::from_min_size(line.min, vec2(line.width() * frac, 3.0)), 2);
            let cy = band.bottom() - 22.0;
            prev_c = pos2(s.center().x - 44.0, cy);
            play_c = pos2(s.center().x, cy);
            next_c = pos2(s.center().x + 44.0, cy);
            light = true;
        } else {
            p.rect_filled(s, 0, shade(60));
            let art = Rect::from_min_size(s.min + vec2(12.0, 12.0), vec2(64.0, 64.0));
            draw_art_rounded(&p, art, tex.as_ref(), 8);
            let tx = art.right() + 12.0;
            let tw = s.right() - tx - 66.0;
            emoji::text(&p, pos2(tx, s.top() + 22.0), egui::Align2::LEFT_CENTER, elide(&title, tw, 14.0), bold(14.0), text());
            emoji::text(&p, pos2(tx, s.top() + 40.0), egui::Align2::LEFT_CENTER, elide(&artist, s.right() - tx - 12.0, 12.0), FontId::proportional(12.0), dim());
            let cy = s.top() + 64.0;
            prev_c = pos2(tx + 10.0, cy);
            play_c = pos2(tx + 44.0, cy);
            next_c = pos2(tx + 78.0, cy);
            p.rect_filled(Rect::from_min_size(pos2(s.left(), s.bottom() - 3.0), vec2(s.width(), 3.0)), 0, ink(24));
            accent_bar(&p, Rect::from_min_size(pos2(s.left(), s.bottom() - 3.0), vec2(s.width() * frac, 3.0)), 0);
            light = false;
        }
        let base = if light { Color32::from_gray(225) } else { dim() };
        let prev = btn(ui, prev_c, 14.0, "prev");
        let play = btn(ui, play_c, 16.0, "play");
        let next = btn(ui, next_c, 14.0, "next");
        skip_icon(&p, prev_c, false, fg_hov(&prev, base));
        skip_icon(&p, next_c, true, fg_hov(&next, base));
        let disc = if light { Color32::WHITE } else { text() };
        let on_disc = if light { Color32::from_gray(20) } else { bg() };
        p.circle_filled(play_c, 14.0, disc);
        if self.loading {
            spinner_col(&p, play_c, ui.input(|i| i.time) as f32, on_disc);
            ctx.request_repaint();
        } else if playing {
            p.rect_filled(Rect::from_center_size(play_c + vec2(-3.0, 0.0), vec2(3.0, 10.0)), 1, on_disc);
            p.rect_filled(Rect::from_center_size(play_c + vec2(3.0, 0.0), vec2(3.0, 10.0)), 1, on_disc);
        } else {
            play_triangle(&p, play_c, 6.0, on_disc);
        }
        if prev.clicked() {
            match &self.song {
                Some(sg) if sg.position() > 3.0 => sg.seek(0.0),
                _ => self.skip(&ctx, -1),
            }
        }
        if next.clicked() {
            self.skip(&ctx, 1);
        }
        if play.clicked() {
            self.toggle_pause();
        }
        // Top right, while pointed at: pin (kept on top), back to the big window, close.
        if hover || !self.mini_square {
            let top_col = if light { Color32::from_gray(235) } else { dim() };
            let y = s.top() + 14.0;
            let xs = [s.right() - 62.0, s.right() - 38.0, s.right() - 14.0];
            if light {
                p.rect_filled(Rect::from_min_max(pos2(xs[0] - 14.0, s.top() + 2.0), pos2(s.right() - 2.0, y + 12.0)), 8, Color32::from_black_alpha(120));
            }
            let pin = btn(ui, pos2(xs[0], y), 10.0, "pin");
            let back = btn(ui, pos2(xs[1], y), 10.0, "back");
            let close = btn(ui, pos2(xs[2], y), 10.0, "close");
            pin_icon(&p, pos2(xs[0], y), if self.mini_pin { accent() } else { fg_hov(&pin, top_col) });
            expand_icon(&p, pos2(xs[1], y), fg_hov(&back, top_col));
            let st = Stroke::new(1.3, fg_hov(&close, top_col));
            let c = pos2(xs[2], y);
            p.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], st);
            p.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], st);
            if pin.on_hover_text(tl("常に手前に表示")).clicked() {
                self.mini_pin = !self.mini_pin;
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.mini_pin { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
            }
            if back.on_hover_text(tl("元のウィンドウに戻す")).clicked() || close.clicked() {
                self.set_mini(&ctx, false);
            }
        }
        if playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn player_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(rect, 0, shade(175));
        let track = self.current.and_then(|i| self.queue.get(i)).cloned();

        // The seek line along the top edge, thicker under the pointer.
        let (pos, buffered, total) = match (&self.song, &track) {
            (Some(s), Some(t)) => (s.position(), s.buffered(), t.duration_ms as f64 / 1000.0),
            (None, Some(t)) => (0.0, 0.0, t.duration_ms as f64 / 1000.0),
            _ => (0.0, 0.0, 0.0),
        };
        // As ytm-rs: a 3 px line along the top edge on a faint track, the accent up to the
        // position. Pointed at, it eases to 5 px with a 7 px knob and the time under the pointer
        // over it; dragged, the line follows and the seek is sent once let go; the wheel steps 5 s.
        let edge = rect.top();
        let hit = Rect::from_min_max(pos2(rect.left(), edge - 6.0), pos2(rect.right(), edge + 14.0));
        let seek = ui.interact(hit, ui.scope_id().with("seek"), Sense::click_and_drag());
        let frac = |x: f64| if total > 0.0 { (x / total).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let at_x = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * total;
        if total > 0.0 {
            if let Some(m) = seek.interact_pointer_pos() {
                if seek.dragged_by(egui::PointerButton::Primary) {
                    self.seek_drag = Some(at_x(m.x));
                }
                if seek.drag_stopped_by(egui::PointerButton::Primary) || seek.clicked() {
                    self.seek_drag = None;
                    if let Some(s) = &self.song {
                        s.seek(at_x(m.x));
                    }
                }
            }
            if seek.hovered() {
                let wheel: f32 = ui.input(|i| i.raw.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.y + delta.x } else { 0.0 }).sum());
                if wheel != 0.0 {
                    if let Some(s) = &self.song {
                        s.seek((s.position() + if wheel > 0.0 { 5.0 } else { -5.0 }).clamp(0.0, (total - 1.0).max(0.0)));
                    }
                }
            }
        }
        if !seek.dragged() {
            self.seek_drag = None;
        }
        let shown = self.seek_drag.unwrap_or(pos).min(total.max(0.0));
        let h = ctx.animate_bool_with_time(ui.scope_id().with("seek-h"), (seek.hovered() || seek.dragged()) && total > 0.0, 0.15);
        let thick = 3.0 + 2.0 * h;
        let line = Rect::from_min_size(pos2(rect.left(), edge), vec2(rect.width(), thick));
        p.rect_filled(line, 0, ink(31));
        p.rect_filled(Rect::from_min_size(line.min, vec2(line.width() * frac(buffered), thick)), 0, ink(24));
        accent_bar(&p, Rect::from_min_size(line.min, vec2(line.width() * frac(shown), thick)), 0);
        if h > 0.0 && total > 0.0 {
            let over = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, ui.scope_id().with("seek-knob")));
            over.circle_filled(pos2(line.left() + line.width() * frac(shown), line.center().y), 7.0 * h, accent2());
            if let Some(m) = seek.hover_pos().or(seek.interact_pointer_pos()) {
                let tip = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("seek-tip")));
                let g = tip.layout_no_wrap(fmt_time(at_x(m.x)), bold(12.0), Color32::WHITE);
                let bg = Rect::from_center_size(pos2(m.x.clamp(rect.left() + 30.0, rect.right() - 30.0), line.top() - 16.0), g.size() + vec2(12.0, 6.0));
                tip.rect_filled(bg, 6, Color32::from_black_alpha(191));
                tip.galley(bg.min + vec2(6.0, 3.0), g, Color32::WHITE);
            }
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let cy = rect.center().y + 1.0;

        // Song: a click opens (or closes) Now playing.
        let art = Rect::from_center_size(pos2(rect.left() + 40.0, cy), Vec2::splat(48.0));
        let song_area = ui.interact(Rect::from_min_max(pos2(rect.left(), rect.top() + 15.0), rect.max), ui.scope_id().with("np"), Sense::click());
        if song_area.clicked() && track.is_some() {
            self.np_open = !self.np_open;
        }
        let tex = track.as_ref().and_then(|t| self.art(&ctx, &t.artwork));
        draw_art_rounded(&p, art, tex.as_ref(), 4);
        if let Some(t) = &track {
            // As ytm-rs: the title, "artist • genre" under it, then ♥ and ⋮ right after.
            let tx = art.right() + 14.0;
            let sub = if t.genre.is_empty() { t.artist.clone() } else { format!("{} • {}", t.artist, t.genre) };
            let title = elide(&t.title, 210.0, 14.0);
            let sub = elide(&sub, 210.0, 12.5);
            let w = emoji::width(&p, &title, bold(14.0)).max(emoji::width(&p, &sub, FontId::proportional(12.5))).min(210.0);
            emoji::text(&p, pos2(tx, cy - 9.0), egui::Align2::LEFT_CENTER, title, bold(14.0), text());
            emoji::text(&p, pos2(tx, cy + 11.0), egui::Align2::LEFT_CENTER, sub, FontId::proportional(12.5), dim());
            // As ytm-rs: the artist's name goes to their page.
            let aw = emoji::width(&p, &elide(&t.artist, 210.0, 12.5), FontId::proportional(12.5)).min(210.0);
            let ar = Rect::from_min_size(pos2(tx, cy + 3.0), vec2(aw, 16.0));
            let ah = ui.interact(ar, ui.scope_id().with("bar-artist"), Sense::click());
            if ah.hovered() {
                p.line_segment([pos2(ar.left(), ar.bottom() - 1.0), pos2(ar.right(), ar.bottom() - 1.0)], Stroke::new(1.0, dim()));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if ah.clicked() && t.uploader.id != 0 {
                self.np_open = false;
                self.open_artist(&ctx, t.uploader.clone());
            }
            let mut bx = tx + w + 26.0;
            if self.me.is_some() {
                self.load_marks(&ctx);
                let hc = pos2(bx, cy);
                let hr = ui.interact(Rect::from_center_size(hc, Vec2::splat(30.0)), ui.scope_id().with("bar-like"), Sense::click());
                let liked = self.liked.contains(&t.id);
                if hr.hovered() {
                    p.circle_filled(hc, 15.0, ink(20));
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                glyph_icon(&p, hc, if liked { "♥" } else { "♡" }, if liked { accent() } else if hr.hovered() { text() } else { dim() });
                if hr.clicked() {
                    let on = !liked;
                    self.open_on_site(&t.permalink, if on { tl("いいね") } else { tl("いいねの取り消し") });
                }
                bx += 34.0;
            }
            let tr = t.clone();
            self.dots_button(ui, pos2(bx, cy), &tr, "bar", true);
        } else {
            emoji::text(&p, pos2(art.right() + 14.0, cy), egui::Align2::LEFT_CENTER, tl("曲を選んでください"), FontId::proportional(13.5), dim());
        }

        // Transport: shuffle, previous, play, next, repeat.
        let cx = rect.center().x;
        let btn = |ui: &mut egui::Ui, c: Pos2, r: f32, id: &str| ui.interact(Rect::from_center_size(c, Vec2::splat(r * 2.0)), ui.scope_id().with(id), Sense::click());
        let shuf = btn(ui, pos2(cx - 100.0, cy), 15.0, "shuffle");
        let prev = btn(ui, pos2(cx - 50.0, cy), 16.0, "prev");
        let play = btn(ui, pos2(cx, cy), 20.0, "play");
        let next = btn(ui, pos2(cx + 50.0, cy), 16.0, "next");
        let rep = btn(ui, pos2(cx + 100.0, cy), 15.0, "repeat");
        let hov = |r: &egui::Response| if r.hovered() { text() } else { dim() };
        icon_shuffle(&p, pos2(cx - 100.0, cy), if self.shuffle { accent() } else { hov(&shuf) });
        skip_icon(&p, pos2(cx - 50.0, cy), false, hov(&prev));
        skip_icon(&p, pos2(cx + 50.0, cy), true, hov(&next));
        icon_repeat(&p, pos2(cx + 100.0, cy), if self.repeat > 0 { accent() } else { hov(&rep) }, self.repeat == 2);
        p.circle_filled(pos2(cx, cy), 20.0, if play.hovered() { Color32::WHITE } else { text() });
        if self.loading {
            spinner_col(&p, pos2(cx, cy), ui.input(|i| i.time) as f32, bg());
            ctx.request_repaint();
        } else if self.song.is_some() && !self.paused {
            p.rect_filled(Rect::from_center_size(pos2(cx - 4.5, cy), vec2(4.0, 14.0)), 1, bg());
            p.rect_filled(Rect::from_center_size(pos2(cx + 4.5, cy), vec2(4.0, 14.0)), 1, bg());
        } else {
            play_triangle(&p, pos2(cx, cy), 8.0, bg());
        }
        if shuf.clicked() {
            self.toggle_shuffle();
        }
        if rep.clicked() {
            self.repeat = (self.repeat + 1) % 3;
        }
        if prev.clicked() {
            // Back to the start first, like most players, unless it has only just begun.
            match &self.song {
                Some(s) if s.position() > 3.0 => s.seek(0.0),
                _ => self.skip(&ctx, -1),
            }
        }
        if next.clicked() {
            self.skip(&ctx, 1);
        }
        if play.clicked() {
            self.toggle_pause();
        }

        // Right: time, volume, queue, Now playing.
        let chev_c = pos2(rect.right() - 30.0, cy);
        let chev = btn(ui, chev_c, 15.0, "chev");
        if track.is_some() {
            chevron(&p, chev_c, vec2(0.0, if self.np_open { 1.0 } else { -1.0 }), 5.5, hov(&chev));
            if chev.clicked() {
                self.np_open = !self.np_open;
            }
        }
        let q_c = pos2(rect.right() - 66.0, cy);
        let q = btn(ui, q_c, 15.0, "queue-btn");
        icon_queue(&p, q_c, if (self.view == View::Queue && !self.np_open) || (self.np_open && self.np_side) { accent() } else { hov(&q) });
        if q.clicked() {
            if self.np_open {
                self.np_side = !self.np_side;
            } else {
                self.view = View::Queue;
            }
        }
        let mini_c = pos2(rect.right() - 102.0, cy);
        let mb = btn(ui, mini_c, 15.0, "mini-btn");
        mini_icon(&p, mini_c, hov(&mb));
        if mb.on_hover_text(tl("ミニプレイヤー")).clicked() {
            self.set_mini(&ctx, true);
        }
        let vol = Rect::from_min_size(pos2(rect.right() - 222.0, cy - 2.0), vec2(90.0, 4.0));
        let vr = ui.interact(vol.expand2(vec2(4.0, 10.0)), ui.scope_id().with("vol"), Sense::click_and_drag());
        if let Some(m) = vr.interact_pointer_pos().filter(|_| vr.dragged() || vr.clicked()) {
            self.volume = ((m.x - vol.left()) / vol.width()).clamp(0.0, 1.0) as f64;
            if let Some(pl) = &self.player {
                pl.set_volume(self.volume);
            }
        }
        p.rect_filled(vol, 2, ink(40));
        p.rect_filled(Rect::from_min_size(vol.min, vec2(vol.width() * self.volume as f32, 4.0)), 2, text());
        if vr.hovered() || vr.dragged() {
            p.circle_filled(pos2(vol.left() + vol.width() * self.volume as f32, vol.center().y), 6.0, Color32::WHITE);
        }
        speaker_icon(&p, pos2(vol.left() - 20.0, vol.center().y), dim());
        // Spatial sound: a "3D" pill, orange when on.
        let sp_c = pos2(vol.left() - 52.0, cy);
        let sp = ui.interact(Rect::from_center_size(sp_c, vec2(34.0, 24.0)), ui.scope_id().with("spatial"), Sense::click());
        let sp_col = if self.spatial { accent() } else if sp.hovered() { text() } else { dim() };
        if sp.hovered() {
            p.rect_filled(Rect::from_center_size(sp_c, vec2(34.0, 24.0)), CornerRadius::same(12), ink(16));
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        p.rect_stroke(Rect::from_center_size(sp_c, vec2(26.0, 16.0)), CornerRadius::same(4), Stroke::new(1.3, sp_col), egui::StrokeKind::Inside);
        p.text(sp_c, egui::Align2::CENTER_CENTER, "3D", bold(9.5), sp_col);
        let sp = sp.on_hover_text(if self.spatial { tl("立体音響：オン（ヘッドホン向け）") } else { tl("立体音響：オフ") });
        if sp.clicked() {
            self.spatial = !self.spatial;
            if let Some(pl) = &self.player {
                pl.set_spatial(self.spatial);
            }
            let _ = std::fs::write(spatial_path(), if self.spatial { "on" } else { "off" });
            self.toast = Some((if self.spatial { tl("立体音響をオンにしました（ヘッドホンがおすすめです）") } else { tl("立体音響をオフにしました") }.into(), Instant::now()));
        }
        if total > 0.0 {
            emoji::text(&p, pos2(vol.left() - 76.0, cy), egui::Align2::RIGHT_CENTER, format!("{} / {}", fmt_time(shown), fmt_time(total)), FontId::proportional(12.5), dim());
        }

        if self.song.is_some() && !self.paused {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// A few seconds into the song playing, start on the next one in the queue,
    /// so Next (or the end of this one) plays it at once.
    fn prefetch_next(&mut self, ctx: &egui::Context) {
        let Some(song) = &self.song else { return };
        // Downloads are paced now, so start once this one has settled in (only its first minute loads).
        if !(song.done.load(std::sync::atomic::Ordering::Relaxed) || song.position() > 8.0) || self.repeat == 2 {
            return;
        }
        let Some(next) = self.current.and_then(|i| self.queue.get(i + 1)).cloned() else { return };
        if self.prefetching == Some(next.id) || next.transcoding.is_none() {
            return;
        }
        if let Some((_, old)) = self.prefetch.take() {
            old.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.prefetching = Some(next.id);
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Ok(song) = player::load(api, &next) {
                let _ = tx.send(Msg::Prefetched { id: next.id, song });
                ctx.request_repaint();
            }
        });
    }

    fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            if let Some(i) = self.current {
                let mut rest = self.queue.split_off((i + 1).min(self.queue.len()));
                shuffle_vec(&mut rest);
                self.queue.extend(rest);
            }
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, delay, asked)) = &mut self.shot else { return };
        if !*asked && self.started.elapsed().as_secs_f64() >= *delay {
            *asked = true;
            let (path, c) = (path.clone(), ctx.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Err(e) = image::save_buffer(&path, &rgba, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8) {
                    eprintln!("screenshot: {e}");
                }
                c.send_viewport_cmd(egui::ViewportCommand::Close);
                c.request_repaint();
            })));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
}

impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        bg().to_normalized_gamma_f32()
    }

    /// Runs before every frame, and alone while the window is minimized or hidden (eframe then
    /// draws nothing): messages and the move to the next song happen here so they keep going.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A newer release: looked for at startup and every six hours.
        if self.update_checked.is_none_or(|t| t.elapsed().as_secs() > 6 * 3600) {
            self.update_checked = Some(Instant::now());
            let (http, tx, ctx) = (self.api.http.clone(), self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                if let Ok(r) = update::check(&http) {
                    let _ = tx.send(Msg::Update(r));
                    ctx.request_repaint();
                }
            });
        }
        // Last session's song, once, at startup (not with a dev hook that plays something).
        if !self.resume_started {
            self.resume_started = true;
            if std::env::var_os("SC_AUTOPLAY").is_none() && std::env::var_os("SC_NO_RESUME").is_none() {
                self.start_resume(ctx);
            }
        }
        self.pump(ctx);
        // The keyboard's media keys: here, so they work while the window is minimized too.
        if !self.media_tried && (self.hwnd != 0 || !cfg!(windows)) {
            self.media_tried = true;
            self.media = media::Media::new(self.hwnd, ctx.clone());
        }
        let keys = self.media.as_ref().map(|m| m.keys()).unwrap_or_default();
        for k in keys {
            match k {
                media::Key::Toggle => self.toggle_pause(),
                media::Key::Play if self.paused => self.toggle_pause(),
                media::Key::Pause if !self.paused => self.toggle_pause(),
                media::Key::Next => self.skip(ctx, 1),
                media::Key::Prev => match &self.song {
                    Some(sg) if sg.position() > 3.0 => sg.seek(0.0),
                    _ => self.skip(ctx, -1),
                },
                _ => {}
            }
        }
        if let Some(m) = &mut self.media {
            let track = self.current.and_then(|i| self.queue.get(i));
            m.show(track, self.paused || self.song.is_none());
        }
        // Discord: what's playing (nothing when it's off, or paused with "hide while paused").
        if self.discord_on {
            let paused = self.paused || self.song.is_none();
            let now = self.current.and_then(|i| self.queue.get(i)).filter(|_| !(paused && self.discord_hide_paused)).map(|t| discord::Now {
                title: t.title.clone(),
                artist: t.artist.clone(),
                cover: t.artwork.as_ref().map(|u| u.replace("-large.", "-t500x500.")),
                link: t.permalink.clone(),
                artist_link: t.uploader.url.clone(),
                paused,
                position: self.song.as_ref().map_or(0.0, |s| s.position()),
                duration: t.duration_ms as f64 / 1000.0,
                profile: false,
                likes: t.likes,
                plays: t.plays,
            });
            // Paused (or nothing playing) on someone's page: that profile instead.
            let viewing = (self.view == View::Search && !self.np_open).then(|| self.artist.as_ref()).flatten();
            let now = match viewing {
                Some(u) if paused || now.is_none() => Some(discord::Now {
                    title: u.name.clone(),
                    artist: String::new(),
                    cover: u.avatar.as_ref().map(|a| a.replace("-large.", "-t500x500.")),
                    link: u.url.clone(),
                    artist_link: String::new(),
                    paused: true,
                    position: 0.0,
                    duration: 0.0,
                    profile: true,
                    likes: u.followers,
                    plays: u.tracks,
                }),
                _ => now,
            };
            self.discord.get_or_insert_with(discord::Presence::new).show(now);
        } else if let Some(mut d) = self.discord.take() {
            d.show(None);
        }
        // Full screen is Now playing's: closed (a link to an artist, ⌄, Esc), it goes too.
        if self.fullscreen && !self.np_open && self.current.is_some() {
            self.set_fullscreen(ctx, false);
        }
        self.save_resume();
        // The volume, kept for next time (written once it settles, not on every step of a drag).
        if self.volume != self.volume_saved && !ctx.input(|i| i.pointer.any_down()) {
            if self.volume_saved >= 0.0 {
                let _ = std::fs::write(volume_path(), format!("{:.3}", self.volume));
            }
            self.volume_saved = self.volume;
        }
        if self.song.is_some() && !self.paused {
            // Hidden, nothing else asks for frames: look in twice a second for the song's end.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.hwnd == 0 {
            use raw_window_handle::HasWindowHandle;
            if let Ok(h) = _frame.window_handle() {
                if let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw() {
                    self.hwnd = w.hwnd.get();
                    if let Some(gl) = _frame.gl() {
                        use eframe::glow::HasContext;
                        let (v, r) = unsafe { (gl.get_parameter_string(eframe::glow::VENDOR), gl.get_parameter_string(eframe::glow::RENDERER)) };
                        let force = std::env::var("SP_NO_CAPTION").ok();
                        let intel = v.to_ascii_lowercase().contains("intel");
                        NO_CAPTION.store(force.as_deref().map_or(intel, |f| f == "1"), std::sync::atomic::Ordering::Relaxed);
                        let _ = GPU.set(format!("{v} / {r}"));
                    }
                    keep_maximized_short(self.hwnd);
                }
            }
        }
        let ctx = ui.ctx().clone();
        center_fonts(&ctx);
        resync_client_size(self.hwnd, &ctx);
        self.apply_appearance(&ctx);
        self.screenshot(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && !ctx.egui_wants_keyboard_input() {
            self.toggle_pause();
        }
        // ← / →: 5 s back or on (held, they repeat), not while typing or with modifiers.
        if !ctx.egui_wants_keyboard_input() {
            let step: f64 = ctx.input(|i| {
                i.events
                    .iter()
                    .map(|e| match e {
                        egui::Event::Key { key: egui::Key::ArrowLeft, pressed: true, modifiers, .. } if modifiers.is_none() => -5.0,
                        egui::Event::Key { key: egui::Key::ArrowRight, pressed: true, modifiers, .. } if modifiers.is_none() => 5.0,
                        _ => 0.0,
                    })
                    .sum()
            });
            if step != 0.0 {
                let total = self.current.and_then(|i| self.queue.get(i)).map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
                if let Some(s) = &self.song {
                    s.seek((s.position() + step).clamp(0.0, (total - 1.0).max(0.0)));
                }
            }
        }
        // V: the visualizer's next style (on Now playing, not while typing).
        if self.np_open && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::V) && i.modifiers.is_none()) {
            let next = self.viz_style.next();
            self.set_viz(next);
            self.toast = Some((tlf(tl("ビジュアライザー: {}"), &[&next.label()]), Instant::now()));
        }
        // F11: full screen (now playing over the whole screen), and back again.
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            let on = !self.fullscreen;
            if on && self.current.is_some() {
                self.np_open = true;
            }
            self.set_fullscreen(&ctx, on);
        }
        // The mouse's side buttons: back and forward, as the arrows by the search.
        let (side_back, side_fwd) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        if side_back {
            if self.fullscreen {
                self.set_fullscreen(&ctx, false);
            } else if self.np_open {
                self.np_open = false;
            } else if self.can_back() {
                self.go_back();
            }
        } else if side_fwd && !self.np_open {
            if let Some(u) = self.forward.take() {
                self.open_artist(&ctx, u);
            }
        }
        // Esc leaves full screen first, then now playing.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.np_menu {
            if self.fullscreen {
                self.set_fullscreen(&ctx, false);
            } else {
                self.np_open = false;
            }
        }

        if self.current.is_none() && !self.autoplay_np {
            self.np_open = false;
        }
        // Dev hook: SC_SKIP_AT=secs presses Next once (to time a prefetched start).
        if let Some(at) = std::env::var("SC_SKIP_AT").ok().and_then(|v| v.parse::<f64>().ok()) {
            if self.started.elapsed().as_secs_f64() >= at && self.current == Some(0) && !self.loading {
                if std::env::var("SC_TIMING").is_ok() {
                    eprintln!("next pressed: {:.2}s (prefetched: {})", self.started.elapsed().as_secs_f64(), self.prefetch.is_some());
                }
                self.skip(&ctx, 1);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.mini {
            self.mini_ui(ui);
            return;
        }
        self.background(&ctx);
        self.bg.dialog(&ctx);
        self.settings_dialog(&ctx);
        self.update_dialog(&ctx);

        let fs_np = self.fullscreen && self.np_open;
        if !fs_np { egui::Panel::bottom("player").exact_size(72.0).frame(if self.bg.active() { egui::Frame::NONE.fill(self.bg.panel_fill()) } else { egui::Frame::NONE }).show(ui, |ui| self.player_bar(ui)); }
        // Now playing: one sheet coming up from the window's bottom edge, behind the player bar (as ytm-rs).
        let lin = ui.ctx().animate_bool_with_time(egui::Id::unique("np-view"), self.np_open && self.current.is_some(), 0.28);
        let np_t = 1.0 - (1.0 - lin).powi(3);
        let np_up = lin >= 1.0;
        egui::Panel::left("sidebar").exact_size({ let t = self.side_collapse(ui.ctx()); SIDEBAR_W + (RAIL_W - SIDEBAR_W) * t }).resizable(false).frame(egui::Frame::NONE.fill(if self.bg.active() { self.bg.panel_fill() } else { shade(70) })).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            self.top_bar(ui);
            if let Some(e) = &self.error {
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    ui.label(RichText::new(e).color(Color32::from_rgb(255, 120, 100)));
                });
            }
            match self.view {
                View::Search => match self.artist.clone() {
                    Some(a) => self.artist_page(ui, a),
                    None => self.search_page(ui),
                },
                View::Queue => self.queue_page(ui),
                View::Library(lib) => self.library_page(ui, lib),
                View::Home => self.home_page(ui),
            }
        });
        if np_t > 0.0 && self.current.is_some() {
            let ctx = ui.ctx().clone();
            let screen = ctx.content_rect();
            let full = Rect::from_min_max(screen.min, pos2(screen.right(), screen.bottom() - if self.fullscreen { 0.0 } else { 72.0 }));
            let sheet = full.translate(vec2(0.0, screen.height() * (1.0 - np_t)));
            egui::Area::new(egui::Id::unique("np-sheet")).order(egui::Order::Middle).fixed_pos(sheet.min).interactable(np_up).show(&ctx, |ui| {
                let shown = sheet.intersect(full);
                ui.set_clip_rect(shown);
                // A soft shadow above its top edge while it moves.
                if !np_up {
                    let band = Rect::from_min_max(pos2(sheet.left(), sheet.top() - 28.0), pos2(sheet.right(), sheet.top()));
                    let lp = ctx.layer_painter(ui.layer_id()).with_clip_rect(full);
                    let mut mesh = egui::Mesh::default();
                    let (top, bot) = (Color32::TRANSPARENT, Color32::from_black_alpha(80));
                    mesh.colored_vertex(band.left_top(), top);
                    mesh.colored_vertex(band.right_top(), top);
                    mesh.colored_vertex(band.left_bottom(), bot);
                    mesh.colored_vertex(band.right_bottom(), bot);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(1, 2, 3);
                    lp.add(mesh);
                }
                // Its own backdrop, so the page under it doesn't show through.
                self.paint_np_backdrop(ui, sheet);
                ui.allocate_rect(shown, Sense::click_and_drag());
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sheet));
                self.now_playing(&mut child, 0.0);
            });
            if !np_up {
                ctx.request_repaint();
            }
        }
        self.track_menu(ui);
        let bell_t = { let t = ui.ctx().animate_bool_with_time(egui::Id::unique("bell-out"), self.bell_out, 0.18); t * t * (3.0 - 2.0 * t) };
        let np_notches = self.np_open && self.current.is_some();
        let items_w = if np_notches { self.np_notch_w } else if self.me.is_some() { NOTCH_BUTTON.x + bell_t * (NOTCH_BUTTON.x + NOTCH_GAP) } else { NOTCH_BUTTON.x };
        if !self.fullscreen {
            window_chrome(ui.ctx(), items_w, np_notches);
        }
    }
}

/// A sleep timer choice, and what it's set to.
#[derive(Clone, Copy, PartialEq)]
enum Sleep {
    Minutes(u64),
    SongEnd,
}

#[derive(Clone, Copy, PartialEq)]
enum SleepAt {
    At(Instant),
    SongEnd,
}

/// A thin line between a menu's groups.
fn divider(ui: &mut egui::Ui, w: f32) {
    let (l, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_min_max(pos2(l.left() + 6.0, l.center().y), pos2(l.right() - 6.0, l.center().y + 1.0)), 0, ink(18));
}

/// A menu row with an icon; whether it was clicked.
fn menu_row(ui: &mut egui::Ui, w: f32, icon: &str, label: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 8, ink(14));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    glyph_icon(ui.painter(), pos2(r.left() + 18.0, r.center().y), icon, text());
    ui.painter().text(pos2(r.left() + 38.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), text());
    resp.clicked()
}

/// Full screen's four corners (pointing out), or in when `inward`.
fn icon_expand(p: &egui::Painter, c: Pos2, inward: bool, col: Color32) {
    let s = Stroke::new(1.3, col);
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let k = if inward { c + vec2(sx * 2.0, sy * 2.0) } else { c + vec2(sx * 6.0, sy * 6.0) };
        let d = if inward { 3.5 } else { -3.5 };
        p.line_segment([k, k + vec2(sx * d, 0.0)], s);
        p.line_segment([k, k + vec2(0.0, sy * d)], s);
    }
}

// ---- the window's own title-bar parts (it has no frame): ytm-rs's notch ----
//
// As ytm-rs's titlebar.rs: a dark notch at the top right, curving into the window's top
// edge, holding the account (and the bell) then a thin line then minimize, maximize and close.

const NOTCH_H: f32 = 32.0;
const NOTCH_BUTTON: Vec2 = vec2(30.0, 24.0);
const NOTCH_TOP: f32 = 3.0;
const NOTCH_GAP: f32 = 2.0;
const NOTCH_PAD_EDGE: f32 = 3.0;
const NOTCH_PAD_IN: f32 = 8.0;
const NOTCH_FLARE: f32 = 8.0;
const NOTCH_CURVE: u8 = 14;
const NOTCH_SEP: f32 = 7.0;
const BUTTONS_W: f32 = 3.0 * NOTCH_BUTTON.x + 2.0 * NOTCH_GAP;
/// Room kept at the top right (the notch at its widest, and its curve).
const CHROME_W: f32 = NOTCH_PAD_EDGE + BUTTONS_W + NOTCH_SEP + 2.0 * NOTCH_BUTTON.x + NOTCH_GAP + NOTCH_PAD_IN + NOTCH_FLARE;

fn is_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn notch_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("window-buttons"))
}

/// Just above the notch: what pages put in it.
fn notch_items_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("notch-items"))
}

/// The `k`th slot for a page's buttons in the notch, counted from the line inwards.
fn notch_slot(ctx: &egui::Context, k: usize) -> Rect {
    let s = ctx.content_rect();
    let right = s.right() - NOTCH_PAD_EDGE - BUTTONS_W - NOTCH_SEP - k as f32 * (NOTCH_BUTTON.x + NOTCH_GAP);
    Rect::from_min_size(pos2(right - NOTCH_BUTTON.x, s.top() + NOTCH_TOP), NOTCH_BUTTON)
}

/// A child of `ui` drawing on the notch's items layer.
fn notch_ui(ui: &mut egui::Ui) -> egui::Ui {
    let ctx = ui.ctx().clone();
    ctx.set_sublayer(notch_layer(), notch_items_layer());
    let s = ctx.content_rect();
    let mut child = ui.new_child(egui::UiBuilder::new().layer_id(notch_items_layer()).max_rect(s));
    child.set_clip_rect(s);
    child.set_opacity(1.0);
    child
}

/// The fill behind a highlighted button in the notch.
fn notch_highlight(p: &egui::Painter, r: Rect, h: f32, down: bool) {
    if h > 0.0 {
        p.rect_filled(r, 7, ink(((if down { 0.20 } else { 0.14 }) * h * 255.0) as u8));
    }
}

/// Dragging `rect` moves the window; a double-click maximizes or restores it.
fn window_drag(ui: &egui::Ui, rect: Rect, id: &str) {
    let resp = ui.interact(rect, egui::Id::unique(("window-drag", id)), Sense::click_and_drag());
    if resp.double_clicked() {
        let max = is_maximized(ui.ctx());
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    } else if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// The notch with minimize, maximize/restore and close, room in it for `items` of a page's
/// buttons, and the edges that resize the window.
fn window_chrome(ctx: &egui::Context, items_w: f32, left_notch: bool) {
    let s = ctx.content_rect();
    let max = is_maximized(ctx);
    let px = 1.0 / ctx.pixels_per_point();
    let snap = |x: f32| (x / px).round() * px;
    let w = NOTCH_PAD_EDGE + BUTTONS_W + if items_w > 0.0 { NOTCH_SEP + items_w } else { 0.0 } + NOTCH_PAD_IN;
    let body = Rect::from_min_max(pos2(snap(s.right() - w), s.top()), pos2(s.right(), snap(s.top() + NOTCH_H)));
    egui::Area::new(notch_layer().id).order(egui::Order::Foreground).fixed_pos(s.min).show(ctx, |ui| {
        ui.set_clip_rect(s);
        let p = ui.painter().clone();
        let fill = shade((0.42 * 255.0) as u8);
        // The body, round at the bottom left.
        p.rect_filled(body, egui::CornerRadius { sw: NOTCH_CURVE, ..Default::default() }, fill);
        // The curve into the window's top: the corner beside it less a quarter circle,
        // its arc softened over a pixel.
        let (k, c) = (body.left_top(), pos2(body.left() - NOTCH_FLARE, body.top() + NOTCH_FLARE));
        let (from, to) = (-std::f32::consts::FRAC_PI_2, 0.0f32);
        let clear = Color32::TRANSPARENT;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(k, fill);
        const N: u32 = 12;
        for i in 0..=N {
            let a = from + (to - from) * i as f32 / N as f32;
            let dir = vec2(a.cos(), a.sin());
            mesh.colored_vertex(c + dir * (NOTCH_FLARE + px / 2.0), fill);
            mesh.colored_vertex(c + dir * (NOTCH_FLARE - px / 2.0), clear);
        }
        for i in 0..N {
            let (s0, t0, s1, t1) = (1 + 2 * i, 2 + 2 * i, 3 + 2 * i, 4 + 2 * i);
            mesh.add_triangle(0, s0, s1);
            mesh.add_triangle(s0, t0, s1);
            mesh.add_triangle(t0, t1, s1);
        }
        p.add(mesh);
        // The left one (now playing's ⌄), mirrored.
        if left_notch {
            let lb = Rect::from_min_max(s.min, pos2(snap(s.left() + NOTCH_PAD_EDGE + NOTCH_BUTTON.x + NOTCH_PAD_IN), snap(s.top() + NOTCH_H)));
            p.rect_filled(lb, egui::CornerRadius { se: NOTCH_CURVE, ..Default::default() }, fill);
            let (k, c) = (lb.right_top(), pos2(lb.right() + NOTCH_FLARE, lb.top() + NOTCH_FLARE));
            let (from, to) = (-std::f32::consts::FRAC_PI_2, -std::f32::consts::PI);
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(k, fill);
            for i in 0..=N {
                let a = from + (to - from) * i as f32 / N as f32;
                let dir = vec2(a.cos(), a.sin());
                mesh.colored_vertex(c + dir * (NOTCH_FLARE + px / 2.0), fill);
                mesh.colored_vertex(c + dir * (NOTCH_FLARE - px / 2.0), clear);
            }
            for i in 0..N {
                let (s0, t0, s1, t1) = (1 + 2 * i, 2 + 2 * i, 3 + 2 * i, 4 + 2 * i);
                mesh.add_triangle(0, s0, s1);
                mesh.add_triangle(s0, t0, s1);
                mesh.add_triangle(t0, t1, s1);
            }
            p.add(mesh);
        }
        // The notch moves the window too, between its buttons.
        window_drag(ui, body, "notch");
        // The line between a page's buttons and the window's.
        if items_w > 0.0 {
            let x = s.right() - NOTCH_PAD_EDGE - BUTTONS_W - NOTCH_SEP / 2.0;
            let mid = s.top() + NOTCH_TOP + NOTCH_BUTTON.y / 2.0;
            p.vline(x, mid - 7.0..=mid + 7.0, Stroke::new(1.0, ink((0.18 * 255.0) as u8)));
        }
        let left = s.right() - NOTCH_PAD_EDGE - BUTTONS_W;
        for i in 0..3 {
            let r = Rect::from_min_size(pos2(left + i as f32 * (NOTCH_BUTTON.x + NOTCH_GAP), s.top() + NOTCH_TOP), NOTCH_BUTTON);
            // From the window's top edge, and close to its right edge (a throw into the corner).
            let hit = Rect::from_min_max(pos2(r.left(), s.top()), pos2(if i == 2 { s.right() } else { r.right() }, body.bottom()));
            let resp = ui.interact(hit, egui::Id::unique(("window-button", i)), Sense::click());
            let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
            let down = resp.is_pointer_button_down_on();
            let fg = if i == 2 {
                // Windows' own close red, darker while held.
                let red = if down { Color32::from_rgb(0xB8, 0x0F, 0x1D) } else { Color32::from_rgb(0xE8, 0x11, 0x23) };
                if h > 0.0 {
                    p.rect_filled(r, 7, red.gamma_multiply(h));
                }
                lerp_col(dim(), Color32::WHITE, h)
            } else {
                notch_highlight(&p, r, h, down);
                lerp_col(dim(), text(), h)
            };
            // Thin glyphs, ten points across, on whole pixels so they stay sharp.
            let c = pos2((r.center().x / px).round() * px + px / 2.0, (r.center().y / px).round() * px + px / 2.0);
            let st = Stroke::new(1.0, fg);
            match i {
                0 => {
                    p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
                }
                1 if max => {
                    p.rect_stroke(Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 1.5, st, egui::StrokeKind::Middle);
                    let b = Rect::from_center_size(c + vec2(1.0, -1.0), vec2(8.0, 8.0));
                    p.line_segment([pos2(b.left() + 2.0, b.top()), b.right_top()], st);
                    p.line_segment([b.right_top(), pos2(b.right(), b.bottom() - 2.0)], st);
                }
                1 => {
                    p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 2.0, st, egui::StrokeKind::Middle);
                }
                _ => {
                    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                }
            }
            if resp.clicked() {
                ctx.send_viewport_cmd(match i {
                    0 => egui::ViewportCommand::Minimized(true),
                    1 => egui::ViewportCommand::Maximized(!max),
                    _ => egui::ViewportCommand::Close,
                });
            }
        }
    });
    if max {
        return;
    }
    // Resize by the edges and corners.
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (l, r, t, b) = (s.left(), s.right(), s.top(), s.bottom());
    const E: f32 = 5.0;
    const K: f32 = 14.0;
    let edges = [
        (Rect::from_min_max(pos2(l + K, t), pos2(r - K, t + E)), D::North, C::ResizeNorth),
        (Rect::from_min_max(pos2(l + K, b - E), pos2(r - K, b)), D::South, C::ResizeSouth),
        (Rect::from_min_max(pos2(l, t + K), pos2(l + E, b - K)), D::West, C::ResizeWest),
        (Rect::from_min_max(pos2(r - E, t + K), pos2(r, b - K)), D::East, C::ResizeEast),
        (Rect::from_min_max(pos2(l, t), pos2(l + K, t + E)), D::NorthWest, C::ResizeNorthWest),
        (Rect::from_min_max(pos2(l, t), pos2(l + E, t + K)), D::NorthWest, C::ResizeNorthWest),
        (Rect::from_min_max(pos2(r - K, t), pos2(r, t + E)), D::NorthEast, C::ResizeNorthEast),
        (Rect::from_min_max(pos2(r - E, t), pos2(r, t + K)), D::NorthEast, C::ResizeNorthEast),
        (Rect::from_min_max(pos2(l, b - E), pos2(l + K, b)), D::SouthWest, C::ResizeSouthWest),
        (Rect::from_min_max(pos2(l, b - K), pos2(l + E, b)), D::SouthWest, C::ResizeSouthWest),
        (Rect::from_min_max(pos2(r - K, b - E), pos2(r, b)), D::SouthEast, C::ResizeSouthEast),
        (Rect::from_min_max(pos2(r - E, b - K), pos2(r, b)), D::SouthEast, C::ResizeSouthEast),
    ];
    egui::Area::new(egui::Id::unique("resize-edges")).order(egui::Order::Tooltip).fixed_pos(s.min).show(ctx, |ui| {
        ui.set_clip_rect(s);
        for (i, (rect, dir, cursor)) in edges.into_iter().enumerate() {
            let resp = ui.interact(rect, egui::Id::unique(("resize", i)), Sense::click_and_drag());
            if resp.hovered() || resp.dragged() {
                ctx.set_cursor_icon(cursor);
            }
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    });
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

// ---- drawing helpers ----

const SIDEBAR_W: f32 = 236.0;
/// The sidebar folded to its icons.
const RAIL_W: f32 = 64.0;
/// Left and right margin of a page's content.
const PAD: f32 = 28.0;

fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}

/// A rounded button: white with dark text when it's the main one, glassy otherwise.
/// A "#rrggbb" box with a swatch. Calls `set` with the colour (None when emptied) and
/// returns true once what's typed is a colour, or the box is cleared.
fn colour_code(ui: &mut egui::Ui, label: &str, buf: &mut String, set: &mut dyn FnMut(Option<u32>)) -> bool {
    let mut changed = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.5).color(dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (sw, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            match parse_hex(buf) {
                Some(v) => {
                    ui.painter().circle_filled(sw.center(), 10.0, hex_col(v));
                }
                None => {
                    ui.painter().circle_stroke(sw.center(), 9.5, Stroke::new(1.0, ink(60)));
                }
            }
            let r = ui.add(egui::TextEdit::singleline(buf).desired_width(90.0).hint_text("#ff5500").char_limit(7).font(FontId::monospace(13.0)));
            if r.changed() {
                if buf.trim().is_empty() {
                    set(None);
                    changed = true;
                } else if let Some(v) = parse_hex(buf) {
                    set(Some(v));
                    changed = true;
                }
            }
        });
    });
    changed
}

fn pill_button(ui: &mut egui::Ui, text: &str, primary: bool) -> egui::Response {
    // Drawn by hand: egui's own button shifts a pixel or so under the pointer.
    let (fill, col) = if primary { (crate::text(), bg()) } else { (ink(26), crate::text()) };
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(13.5), col);
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 28.0).round(), 32.0), Sense::click());
    let fill = if resp.hovered() { if primary { lerp_col(fill, bg(), 0.12) } else { ink(38) } } else { fill };
    ui.painter().rect_filled(r, CornerRadius::same(16), fill);
    ui.painter().galley(pos2((r.center().x - g.size().x / 2.0).round(), (r.center().y - g.size().y / 2.0).round()), g, col);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A small window over a big one: the mini player's button.
fn mini_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.4, col);
    p.rect_stroke(Rect::from_center_size(c, vec2(16.0, 12.0)), 2.0, st, egui::StrokeKind::Middle);
    p.rect_filled(Rect::from_min_size(c + vec2(0.5, 0.5), vec2(6.0, 4.5)), 1, col);
}

/// A pin, for "keep on top".
fn pin_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.3, col);
    p.circle_stroke(c + vec2(0.0, -2.0), 3.0, st);
    p.line_segment([c + vec2(0.0, 1.0), c + vec2(0.0, 6.0)], st);
}

/// Two corners out: back to the big window.
fn expand_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.3, col);
    p.line_segment([c + vec2(1.0, -5.0), c + vec2(5.0, -5.0)], st);
    p.line_segment([c + vec2(5.0, -5.0), c + vec2(5.0, -1.0)], st);
    p.line_segment([c + vec2(-5.0, 1.0), c + vec2(-5.0, 5.0)], st);
    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(-1.0, 5.0)], st);
}

fn play_triangle(p: &egui::Painter, c: Pos2, s: f32, col: Color32) {
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-s * 0.72, -s), c + vec2(s * 0.88, 0.0), c + vec2(-s * 0.72, s)], col, Stroke::NONE));
}

/// A chevron pointing along `dir` (a unit axis).
fn chevron(p: &egui::Painter, c: Pos2, dir: Vec2, s: f32, col: Color32) {
    let side = vec2(-dir.y, dir.x);
    p.line(vec![c - dir * s * 0.5 + side * s, c + dir * s * 0.5, c - dir * s * 0.5 - side * s], Stroke::new(1.8, col));
}

fn icon_search(p: &egui::Painter, c: Pos2, col: Color32) {
    p.circle_stroke(c + vec2(-1.5, -1.5), 5.5, Stroke::new(1.7, col));
    p.line_segment([c + vec2(2.6, 2.6), c + vec2(6.5, 6.5)], Stroke::new(1.8, col));
}

fn icon_queue(p: &egui::Painter, c: Pos2, col: Color32) {
    for (k, w) in [(-5.0, 14.0), (0.0, 14.0), (5.0, 8.0)] {
        p.line_segment([c + vec2(-7.0, k), c + vec2(-7.0 + w, k)], Stroke::new(1.6, col));
    }
    p.add(egui::Shape::convex_polygon(vec![c + vec2(3.0, 2.5), c + vec2(8.0, 5.0), c + vec2(3.0, 7.5)], col, Stroke::NONE));
}

/// The site's row titles, in Japanese.
fn home_title(t: &str) -> String {
    match t {
        "Artists to watch out for" => tl("注目のアーティスト").into(),
        "Curated by SoundCloud" => "SoundCloud がキュレーション".into(),
        "SoundCloud's Power Playlists" => "SoundCloud のパワープレイリスト".into(),
        "Trending by genre" => "ジャンル別トレンド".into(),
        _ => t.to_string(),
    }
}

/// Books on a shelf, the last leaning (the library, apart from the queue's icon).
fn icon_library(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.7, col);
    for dx in [-6.0f32, -2.5] {
        p.line_segment([c + vec2(dx, -7.0), c + vec2(dx, 7.0)], s);
    }
    p.line_segment([c + vec2(1.5, -6.5), c + vec2(6.5, 7.0)], s);
}

fn icon_home(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    p.line(vec![c + vec2(-8.0, -0.5), c + vec2(0.0, -7.5), c + vec2(8.0, -0.5)], s);
    p.line(vec![c + vec2(-5.5, -2.5), c + vec2(-5.5, 7.0), c + vec2(5.5, 7.0), c + vec2(5.5, -2.5)], s);
    p.line_segment([c + vec2(-1.8, 7.0), c + vec2(-1.8, 2.5)], s);
    p.line(vec![c + vec2(-1.8, 2.5), c + vec2(1.8, 2.5), c + vec2(1.8, 7.0)], s);
}

/// The menus' icons, drawn (in place of text glyphs, which looked pasted on).
fn glyph_icon(p: &egui::Painter, c: Pos2, g: &str, col: Color32) {
    let s = Stroke::new(1.6, col);
    match g {
        "♥" => heart_filled(p, c, col),
        "♡" => icon_heart_small(p, c, col),
        "⟲" => icon_repost(p, c, col),
        "＋" => {
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], s);
            p.line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], s);
        }
        "↗" => icon_copy(p, c, col),
        "↓" => {
            p.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 3.0)], s);
            p.line(vec![c + vec2(-4.0, -1.0), c + vec2(0.0, 3.0), c + vec2(4.0, -1.0)], s);
            p.line_segment([c + vec2(-6.0, 7.0), c + vec2(6.0, 7.0)], s);
        }
        "⏭" => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -6.0), c + vec2(3.0, 0.0), c + vec2(-5.0, 6.0)], col, Stroke::NONE));
            p.rect_filled(Rect::from_center_size(c + vec2(5.0, 0.0), vec2(2.0, 12.0)), 1, col);
        }
        "≡" => icon_queue(p, c, col),
        "◉" => {
            p.circle_filled(c, 2.2, col);
            for (r, a) in [(5.0f32, 0.9f32), (8.5, 0.8)] {
                for side in [-1.0f32, 1.0] {
                    let pts = (0..=8).map(|k| { let t = -a + 2.0 * a * k as f32 / 8.0; c + vec2(side * r * t.cos(), r * t.sin()) }).collect();
                    p.add(egui::Shape::line(pts, Stroke::new(1.4, col)));
                }
            }
        }
        "☺" => icon_person(p, c, col),
        "open" => {
            p.line_segment([c + vec2(-4.0, 4.0), c + vec2(5.0, -5.0)], s);
            p.line(vec![c + vec2(-1.0, -5.0), c + vec2(5.0, -5.0), c + vec2(5.0, 1.0)], s);
        }
        _ => {
            p.text(c, egui::Align2::CENTER_CENTER, g, FontId::proportional(15.0), col);
        }
    }
}

/// A heart's outline: two round lobes and the point below (no hairline cusps, which drew
/// as spikes).
fn heart_points(c: Pos2, k: f32, _n: usize) -> Vec<Pos2> {
    let k = k / 0.4;
    let (r, cx, cy) = (3.3 * k, 3.0 * k, -1.8 * k);
    let tip = c + vec2(0.0, 6.4 * k);
    let mut pts = Vec::new();
    // Right lobe: from the notch over the top round to the right side.
    let a0 = (-((r * r - cx * cx).max(0.0)).sqrt()).atan2(-cx);
    let a1 = 0.62f32;
    for i in 0..=14 {
        let a = a0 + (a1 - a0) * i as f32 / 14.0;
        pts.push(c + vec2(cx + r * a.cos(), cy + r * a.sin()));
    }
    pts.push(tip);
    // Left lobe, mirrored, back up to the notch.
    let right: Vec<Pos2> = pts[..15].to_vec();
    for q in right.iter().rev() {
        pts.push(pos2(2.0 * c.x - q.x, q.y));
    }
    pts.pop();
    pts
}

/// A filled heart (liked), small. Not convex at its top notch: a fan from the middle fills it.
fn heart_filled(p: &egui::Painter, c: Pos2, col: Color32) {
    let pts = heart_points(c, 0.4, 40);
    let mut m = egui::Mesh::default();
    m.colored_vertex(c + vec2(0.0, 1.0), col);
    for q in &pts {
        m.colored_vertex(*q, col);
    }
    let n = pts.len() as u32;
    for k in 0..n {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    p.add(m);
}

/// A heart outline the buttons' size.
fn icon_heart_small(p: &egui::Painter, c: Pos2, col: Color32) {
    p.add(egui::Shape::closed_line(heart_points(c, 0.4, 40), Stroke::new(1.5, col)));
}

/// Two arrows chasing each other round (repost).
fn icon_repost(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    p.line(vec![c + vec2(-6.0, 2.0), c + vec2(-6.0, -3.5), c + vec2(5.0, -3.5)], s);
    p.line(vec![c + vec2(3.0, -6.0), c + vec2(5.5, -3.5), c + vec2(3.0, -1.0)], s);
    p.line(vec![c + vec2(6.0, -2.0), c + vec2(6.0, 3.5), c + vec2(-5.0, 3.5)], s);
    p.line(vec![c + vec2(-3.0, 1.0), c + vec2(-5.5, 3.5), c + vec2(-3.0, 6.0)], s);
}

/// Two sheets, one over the other (copy the link).
fn icon_copy(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.5, col);
    p.rect_stroke(Rect::from_min_size(c + vec2(-3.0, -3.0), vec2(9.0, 9.0)), 2, s, egui::StrokeKind::Middle);
    p.line(vec![c + vec2(-4.0, 3.0), c + vec2(-6.0, 3.0), c + vec2(-6.0, -6.0), c + vec2(3.0, -6.0), c + vec2(3.0, -4.0)], s);
}

/// A speech bubble (comments), filled.
fn icon_comment(p: &egui::Painter, c: Pos2, col: Color32) {
    p.rect_filled(Rect::from_center_size(c + vec2(0.0, -1.0), vec2(12.0, 9.0)), 1, col);
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-3.0, 3.0), c + vec2(1.0, 3.0), c + vec2(-3.0, 6.0)], col, Stroke::NONE));
}

fn volume_path() -> std::path::PathBuf {
    login::token_path().with_file_name("volume.txt")
}

fn resume_path() -> std::path::PathBuf {
    login::token_path().with_file_name("resume.json")
}

fn viz_path() -> std::path::PathBuf {
    login::token_path().with_file_name("visualizer.txt")
}

fn prefs_path() -> std::path::PathBuf {
    login::token_path().with_file_name("appearance.txt")
}

/// A `key=value` line of appearance.txt.
/// A menu section's name, with a note at the right.
fn menu_head(ui: &mut egui::Ui, w: f32, label: &str, note: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), text());
    if !note.is_empty() {
        ui.painter().text(pos2(r.right() - 10.0, r.center().y), egui::Align2::RIGHT_CENTER, note, FontId::proportional(11.5), accent());
    }
}

/// A row of choices as pills (as the visualizer's); the one picked, if one was.
fn menu_pills(ui: &mut egui::Ui, w: f32, labels: &[&str], sel: usize, salt: &str) -> Option<usize> {
    let (row, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    let n = labels.len() as f32;
    let cw = (row.width() - 8.0) / n;
    let mut out = None;
    for (k, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(row.left() + 4.0 + cw * k as f32, row.top() + 3.0), vec2(cw - 4.0, 28.0));
        let resp = ui.interact(r, egui::Id::unique((salt, k)), Sense::click());
        let on = sel == k;
        ui.painter().rect_filled(r, 14, if on { accent() } else if resp.hovered() { ink(22) } else { ink(9) });
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let room = r.width() - 8.0;
        let full = ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(12.0), text()).size().x;
        let size = if full > room { (12.0 * room / full).max(9.0) } else { 12.0 };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *l, FontId::proportional(size), if on { Color32::WHITE } else { text() });
        if resp.clicked() && !on {
            out = Some(k);
        }
    }
    out
}

/// A menu row with a switch at the right; true when flipped.
fn menu_switch(ui: &mut egui::Ui, w: f32, label: &str, on: &mut bool, salt: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
    let _ = salt;
    if resp.hovered() {
        ui.painter().rect_filled(r, 8, ink(14));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), text());
    let t = ui.ctx().animate_bool_with_time(resp.id.with("sw"), *on, 0.15);
    let sw = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(34.0, 18.0));
    ui.painter().rect_filled(sw, 9, lerp_col(ink(40), accent(), t));
    // An outline, so it reads as a switch when off too.
    ui.painter().rect_stroke(sw, 9, Stroke::new(1.0, lerp_col(ink(110), accent(), t)), egui::StrokeKind::Inside);
    ui.painter().circle_filled(pos2(egui::lerp(sw.left() + 9.0..=sw.right() - 9.0, t), sw.center().y), 7.0, Color32::WHITE);
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

/// Playback speeds (the pitch goes with them, as nightcore).
const SPEEDS: [f64; 5] = [0.8, 1.0, 1.1, 1.25, 1.5];
/// Crossfade lengths (seconds; 0: off).
const XFADES: [f64; 4] = [0.0, 3.0, 6.0, 10.0];

fn prefs_get(key: &str) -> Option<String> {
    let s = std::fs::read_to_string(prefs_path()).ok()?;
    s.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()))
}

fn spatial_path() -> std::path::PathBuf {
    login::token_path().with_file_name("spatial.txt")
}

fn notes_seen_path() -> std::path::PathBuf {
    login::token_path().with_file_name("notes_seen.txt")
}

/// A bell.
fn icon_bell(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    let mut pts = vec![];
    for k in 0..=12 {
        let a = std::f32::consts::PI * (k as f32 / 12.0);
        pts.push(pos2(c.x - 5.5 * a.cos(), c.y - 2.0 - 5.5 * a.sin()));
    }
    pts.insert(0, pos2(c.x - 6.5, c.y + 4.0));
    pts.push(pos2(c.x + 6.5, c.y + 4.0));
    p.add(egui::Shape::line(pts, s));
    p.line_segment([pos2(c.x - 8.0, c.y + 4.5), pos2(c.x + 8.0, c.y + 4.5)], s);
    p.circle_filled(pos2(c.x, c.y + 7.5), 1.8, col);
}

fn icon_feed(p: &egui::Painter, c: Pos2, col: Color32) {
    // Waves, like the SoundCloud stream.
    for (k, h) in [3.0, 7.0, 11.0, 6.0, 9.0, 4.0].into_iter().enumerate() {
        let x = c.x - 7.5 + k as f32 * 3.0;
        p.line_segment([pos2(x, c.y - h / 2.0), pos2(x, c.y + h / 2.0)], Stroke::new(1.7, col));
    }
}

/// A texture drawn as a circle (avatars).
fn round_image(p: &egui::Painter, t: &TextureHandle, c: Pos2, r: f32) {
    let mut mesh = egui::Mesh::with_texture(t.id());
    mesh.vertices.push(egui::epaint::Vertex { pos: c, uv: pos2(0.5, 0.5), color: Color32::WHITE });
    let n = 40;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        mesh.vertices.push(egui::epaint::Vertex { pos: c + d * r, uv: pos2(0.5 + d.x * 0.5, 0.5 + d.y * 0.5), color: Color32::WHITE });
    }
    for k in 0..n as u32 {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n as u32);
    }
    p.add(mesh);
}

fn icon_person(p: &egui::Painter, c: Pos2, col: Color32) {
    p.circle_stroke(c + vec2(0.0, -3.0), 3.5, Stroke::new(1.5, col));
    p.add(egui::Shape::Path(egui::epaint::PathShape::line(
        (0..=12).map(|k| { let a = std::f32::consts::PI * (1.0 + k as f32 / 12.0); c + vec2(6.5 * a.cos(), 8.0 + 5.0 * a.sin()) }).collect(),
        Stroke::new(1.5, col),
    )));
}

fn icon_shuffle(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    p.line(vec![c + vec2(-8.0, -5.0), c + vec2(-3.0, -5.0), c + vec2(3.0, 5.0), c + vec2(7.0, 5.0)], s);
    p.line(vec![c + vec2(-8.0, 5.0), c + vec2(-3.0, 5.0), c + vec2(3.0, -5.0), c + vec2(7.0, -5.0)], s);
    for y in [-5.0, 5.0] {
        p.line(vec![c + vec2(4.5, y - 2.5), c + vec2(7.5, y), c + vec2(4.5, y + 2.5)], s);
    }
}

fn icon_repeat(p: &egui::Painter, c: Pos2, col: Color32, one: bool) {
    let s = Stroke::new(1.6, col);
    p.line(vec![c + vec2(-6.0, 3.0), c + vec2(-8.0, 3.0), c + vec2(-8.0, -5.0), c + vec2(6.0, -5.0)], s);
    p.line(vec![c + vec2(6.0, -3.0), c + vec2(8.0, -3.0), c + vec2(8.0, 5.0), c + vec2(-6.0, 5.0)], s);
    p.line(vec![c + vec2(3.5, -7.5), c + vec2(6.5, -5.0), c + vec2(3.5, -2.5)], s);
    p.line(vec![c + vec2(-3.5, 2.5), c + vec2(-6.5, 5.0), c + vec2(-3.5, 7.5)], s);
    if one {
        emoji::text(&p, c, egui::Align2::CENTER_CENTER, "1", bold(8.5), col);
    }
}

fn spinner(p: &egui::Painter, c: Pos2, t: f32) {
    spinner_col(p, c, t, dim());
}

fn spinner_col(p: &egui::Painter, c: Pos2, t: f32, col: Color32) {
    p.add(egui::Shape::Path(egui::epaint::PathShape::line(
        (0..20).map(|k| { let a = t * 6.0 + k as f32 * 0.22; pos2(c.x + 8.0 * a.cos(), c.y + 8.0 * a.sin()) }).collect(),
        Stroke::new(2.2, col),
    )));
}

/// Fisher–Yates with a small xorshift seeded from the clock (no rand crate for this).
fn shuffle_vec<T>(v: &mut [T]) {
    let mut s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9e3779b9, |d| d.as_nanos() as u64) | 1;
    for i in (1..v.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        v.swap(i, (s % (i as u64 + 1)) as usize);
    }
}

/// Artwork with rounded corners (a textured rect shape, so the corners clip it).
fn draw_art_rounded(p: &egui::Painter, r: Rect, tex: Option<&TextureHandle>, round: u8) {
    match tex {
        Some(t) => {
            p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(round), Color32::WHITE).with_texture(t.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
        }
        None => draw_art(p, r, None, round),
    }
}

fn draw_art(p: &egui::Painter, r: Rect, tex: Option<&TextureHandle>, round: u8) {
    match tex {
        Some(t) => {
            p.add(egui::Shape::image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE));
        }
        None => {
            p.rect_filled(r, CornerRadius::same(round), ink(40));
            cloud_logo(p, r.shrink(r.width() * 0.25));
        }
    }
}

/// Two overlapping circles and a base: a small cloud.
fn cloud_logo(p: &egui::Painter, r: Rect) {
    cloud_shape(p, r, Color32::WHITE);
}

/// The app's own logo (the glossy cloud, in its colours), for the sidebar's top.
static LOGO: std::sync::OnceLock<egui::TextureHandle> = std::sync::OnceLock::new();

fn load_mark(ctx: &egui::Context) {
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/logo.png")) {
        let img = img.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let _ = LOGO.set(ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR));
    }
}

/// The app's logo, as large as fits in `r`, centred.
fn cloud_shape(p: &egui::Painter, r: Rect, col: Color32) {
    let Some(tex) = LOGO.get() else { return };
    let [w, h] = tex.size().map(|v| v as f32);
    let s = (r.width() / w).min(r.height() / h);
    let dst = Rect::from_center_size(r.center(), vec2(w, h) * s);
    p.image(tex.id(), dst, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), col);
}

fn skip_icon(p: &egui::Painter, c: Pos2, forward: bool, col: Color32) {
    let d = if forward { 1.0 } else { -1.0 };
    p.add(egui::Shape::convex_polygon(
        if forward { vec![c + vec2(-7.0, -8.0), c + vec2(5.0, 0.0), c + vec2(-7.0, 8.0)] } else { vec![c + vec2(7.0, -8.0), c + vec2(7.0, 8.0), c + vec2(-5.0, 0.0)] },
        col,
        Stroke::NONE,
    ));
    p.rect_filled(Rect::from_center_size(c + vec2(7.0 * d, 0.0), vec2(2.5, 16.0)), 1, col);
}

fn speaker_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let c = c + vec2(-1.5, 0.0);
    p.rect_filled(Rect::from_center_size(c + vec2(-4.0, 0.0), vec2(4.0, 6.0)), 0, col);
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-3.0, -3.0), c + vec2(3.0, -7.0), c + vec2(3.0, 7.0), c + vec2(-3.0, 3.0)], col, Stroke::NONE));
    p.add(egui::Shape::Path(egui::epaint::PathShape::line(
        (0..9).map(|k| { let a = -0.8 + k as f32 * 0.2; c + vec2(5.0 + 4.0 * a.cos(), 5.0 * a.sin()) }).collect(),
        Stroke::new(1.5, col),
    )));
}

fn eq_bars(p: &egui::Painter, r: Rect, t: f64, moving: bool) {
    for k in 0..3 {
        let h = if moving { 0.35 + 0.65 * ((t * 7.0 + k as f64 * 1.7).sin() * 0.5 + 0.5) } else { 0.4 } as f32;
        let x = r.left() + k as f32 * 5.0;
        p.rect_filled(Rect::from_min_max(pos2(x, r.bottom() - r.height() * h), pos2(x + 3.5, r.bottom())), 1, accent());
    }
}

fn elide(s: &str, width: f32, size: f32) -> String {
    // Rough: CJK about one em, Latin about half.
    let mut w = 0.0;
    let mut out = String::new();
    for ch in s.chars() {
        w += if ch.is_ascii() { size * 0.55 } else { size };
        if w > width {
            out.push('…');
            return out;
        }
        out.push(ch);
    }
    out
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// "3日前" from an API time like "2026-11-28T05:36:15Z".
fn ago(iso: &str) -> String {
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
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let s = (now - then).max(0);
    match s {
        0..60 => tl("たった今").into(),
        60..3600 => tlf(tl("{}分前"), &[&(s / 60)]),
        3600..86400 => tlf(tl("{}時間前"), &[&(s / 3600)]),
        86400..2_592_000 => tlf(tl("{}日前"), &[&(s / 86400)]),
        2_592_000..31_536_000 => tlf(tl("{}か月前"), &[&(s / 2_592_000)]),
        _ => tlf(tl("{}年前"), &[&(s / 31_536_000)]),
    }
}

fn fmt_count(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// A font file mapped rather than read: only the pages of glyphs actually drawn take memory
/// (the CJK fonts are 5–20 MB each, of which a UI touches little).
fn font_file(path: &str) -> Option<egui::FontData> {
    let file = std::fs::File::open(path).ok()?;
    // Safety: system font files aren't modified while the app runs.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(egui::FontData::from_static(Box::leak(Box::new(map))))
}

/// How far down each font's letters are moved (a fraction of the size), regular and bold:
/// measured on the first frame (see `center_fonts`) so letters sit in the middle of their
/// line whatever font Windows has (Noto Sans JP on 11, Yu Gothic on 10).
static FONT_SHIFT: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 0.0));

/// Measures where "0H次" actually sits in its line, in the regular and the bold font, and
/// moves the fonts so it's in the middle: then text centred in a button or bar looks
/// centred. Once, on the first frame (the fonts are in place by then).
fn center_fonts(ctx: &egui::Context) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let off = |font: FontId| -> f32 {
        let g = ctx.fonts_mut(|f| f.layout_no_wrap("0H次".into(), font, Color32::WHITE));
        let Some(row) = g.rows.first() else { return 0.0 };
        let (mut top, mut bottom) = (f32::MAX, f32::MIN);
        for gl in &row.row.glyphs {
            if gl.uv_rect.size.y <= 0.0 {
                continue;
            }
            let t = row.pos.y + gl.pos.y + gl.uv_rect.offset.y;
            top = top.min(t);
            bottom = bottom.max(t + gl.uv_rect.size.y);
        }
        if top > bottom {
            return 0.0;
        }
        let line_mid = row.pos.y + row.row.size.y / 2.0;
        (line_mid - (top + bottom) / 2.0) / 100.0
    };
    let (r0, b0) = *FONT_SHIFT.lock().unwrap();
    let (r, b) = (r0 + off(FontId::proportional(100.0)), b0 + off(bold(100.0)));
    if (r - r0).abs() < 0.005 && (b - b0).abs() < 0.005 {
        return;
    }
    *FONT_SHIFT.lock().unwrap() = (r, b);
    window_log(&format!("fonts moved down by {r:.3} (regular) and {b:.3} (bold) of their size"));
    setup_style(ctx);
}

fn setup_style(ctx: &egui::Context) {
    let (shift, bold_shift) = *FONT_SHIFT.lock().unwrap();
    let mut fonts = egui::FontDefinitions::default();
    // Which: 1 Yu Gothic, 2 Meiryo (Windows 10 has no Noto), for the matching bold.
    let candidates = [
        ("C:/Windows/Fonts/NotoSansJP-Regular.ttf", 0),
        ("/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc", 0),
        ("C:/Windows/Fonts/YuGothM.ttc", 1),
        ("C:/Windows/Fonts/meiryo.ttc", 2),
        ("C:/Windows/Fonts/msgothic.ttc", 0),
        ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ];
    // The Japanese font first, for Latin too: text mixing two fonts sits on two baselines
    // (brackets floating above the words in "「lofi」").
    let mut which = 0;
    if let Some((bytes, k)) = candidates.iter().find_map(|(p, k)| font_file(p).map(|f| (f, *k))) {
        which = k;
        fonts.font_data.insert("cjk".into(), Arc::new(bytes.tweak(egui::FontTweak { y_offset_factor: shift, ..Default::default() })));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().insert(0, "cjk".into());
        }
    }
    // Fallbacks for what the Japanese font lacks: Vietnamese, Hangul, Simplified Chinese, symbols, emoji (monochrome).
    for (name, path) in [("latin", "C:/Windows/Fonts/segoeui.ttf"), ("ko", "C:/Windows/Fonts/malgun.ttf"), ("sc", "C:/Windows/Fonts/msyh.ttc"), ("sym", "C:/Windows/Fonts/seguisym.ttf"), ("mac-latin", "/System/Library/Fonts/Helvetica.ttc"), ("mac-ko", "/System/Library/Fonts/AppleSDGothicNeo.ttc"), ("mac-sc", "/System/Library/Fonts/PingFang.ttc"), ("mac-sym", "/System/Library/Fonts/Apple Symbols.ttf")] {
        if let Some(font) = font_file(path) {
            fonts.font_data.insert(name.into(), Arc::new(font));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(name.into());
            }
        }
    }
    // Headings in the bold weight, falling back the same way.
    let mut bold_list = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    // Windows 10 has no Noto: Yu Gothic's or Meiryo's bold, shifted as their regular.
    let bold_jp = font_file("C:/Windows/Fonts/NotoSansJP-Bold.ttf")
        .or_else(|| font_file("/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc"))
        .or_else(|| match which { 1 => font_file("C:/Windows/Fonts/YuGothB.ttc"), 2 => font_file("C:/Windows/Fonts/meiryob.ttc"), _ => None });
    if let Some(font) = bold_jp {
        fonts.font_data.insert("jp-bold".into(), Arc::new(font.tweak(egui::FontTweak { y_offset_factor: bold_shift, ..Default::default() })));
        bold_list.insert(0, "jp-bold".into());
    }
    // Hangul in bold too (the Japanese bold has none).
    if let Some(font) = font_file("C:/Windows/Fonts/malgunbd.ttf") {
        fonts.font_data.insert("ko-bold".into(), Arc::new(font));
        let at = bold_list.iter().position(|n| n == "ko").unwrap_or(bold_list.len());
        bold_list.insert(at, "ko-bold".into());
    }
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold_list);
    ctx.set_fonts(fonts);
    set_visuals(ctx);
}

/// egui's own look (text fields, selection) in the theme's colours.
fn set_visuals(ctx: &egui::Context) {
    let mut v = if light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = bg();
    v.extreme_bg_color = if light() { Color32::WHITE } else { lerp_col(rgb(dark().menu), Color32::WHITE, 0.03) };
    v.selection.bg_fill = accent_a(110);
    v.selection.stroke = Stroke::new(1.0, text());
    v.text_cursor.stroke = Stroke::new(2.0, accent());
    v.widgets.inactive.corner_radius = CornerRadius::same(18);
    v.widgets.hovered.corner_radius = CornerRadius::same(18);
    v.widgets.active.corner_radius = CornerRadius::same(18);
    v.widgets.inactive.weak_bg_fill = ink(20);
    v.widgets.hovered.weak_bg_fill = ink(32);
    // Buttons keep their size under the pointer (egui grows them a little, which twitches).
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.expansion = 0.0;
    }
    ctx.set_visuals(v);
}

/// Where things are kept between runs: the client_id, artwork, emoji.
pub fn cache_root() -> std::path::PathBuf {
    data_base().join("soundcloud-rs")
}

fn main() -> eframe::Result {
    // The sign-in window runs as its own process.
    let args: Vec<String> = std::env::args().collect();
    update::clean_up();
    if args.get(1).map(String::as_str) == Some("--login") {
        login::run(std::path::PathBuf::from(args.get(2).cloned().unwrap_or_default()), None);
    }
    if args.get(1).map(String::as_str) == Some("--refresh") {
        login::run(std::path::PathBuf::from(args.get(2).cloned().unwrap_or_default()), Some(args.get(3).cloned().unwrap_or_default()));
    }
    let mut viewport = egui::ViewportBuilder::default().with_title("SoundPuff").with_decorations(false).with_inner_size([1280.0, 800.0]).with_min_inner_size([820.0, 520.0]);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon.png")) {
        let img = img.to_rgba8();
        viewport = viewport.with_icon(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() });
    }
    // Dev hook: SC_WINDOW=x,y,w,h places the window (points).
    if let Some(v) = std::env::var("SC_WINDOW").ok().map(|v| v.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 4) {
        viewport = viewport.with_position([v[0], v[1]]).with_inner_size([v[2], v[3]]);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("soundcloud-rs", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}



/// Full screen on Windows as ytm-rs does it: frame off, over the monitor and a pixel past
/// its bottom, the old style and placement put back on the way out. False if it can't.
#[cfg(windows)]
fn win_fullscreen(hwnd: isize, on: bool) -> bool {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    struct Saved(i32, i32, WINDOWPLACEMENT);
    unsafe impl Send for Saved {}
    static SAVED: std::sync::Mutex<Option<Saved>> = std::sync::Mutex::new(None);
    if hwnd == 0 {
        return false;
    }
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    let mut saved = SAVED.lock().unwrap();
    if on == saved.is_some() {
        return true;
    }
    unsafe {
        SendMessageW(h, WM_SETREDRAW, 0, 0);
        if on {
            let style = GetWindowLongW(h, GWL_STYLE);
            let ex = GetWindowLongW(h, GWL_EXSTYLE);
            let mut pl: WINDOWPLACEMENT = std::mem::zeroed();
            pl.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(h, &mut pl);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
            let r = mi.rcMonitor;
            if IsZoomed(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetWindowLongW(h, GWL_STYLE, style & !((WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE) as i32));
            SetWindowLongW(h, GWL_EXSTYLE, ex & !((WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE) as i32));
            SetWindowPos(h, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top + 1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOCOPYBITS);
            *saved = Some(Saved(style, ex, pl));
        } else if let Some(Saved(style, ex, pl)) = saved.take() {
            SetWindowLongW(h, GWL_STYLE, style);
            SetWindowLongW(h, GWL_EXSTYLE, ex);
            SetWindowPlacement(h, &pl);
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        SendMessageW(h, WM_SETREDRAW, 1, 0);
        RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
    true
}

/// Intel's OpenGL drivers for older chips (HD 4400 on Windows 10, say) put the picture
/// where a window with a title bar would start its drawing area: a title bar's height lower
/// and a frame's width to the right, while clicks land where they should. A window without
/// the title bar style has nothing for them to offset by (ytm-rs found the same, its #196).
static NO_CAPTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Maximized with the taskbar hidden, the window would cover its monitor exactly, which the
/// graphics driver takes for a game's full screen (NVIDIA's overlay then puts up its toast).
/// Its drawing area is kept a pixel short of the bottom then, as ytm-rs's frame does.
#[cfg(windows)]
fn keep_maximized_short(hwnd: isize) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // The whole window is the drawing area: no title bar or frame of Windows' own (on
        // Windows 10 one could be left at the top, black, with clicks landing below the
        // pointer). Maximized, it's the monitor's work area, a pixel short.
        if NO_CAPTION.load(std::sync::atomic::Ordering::Relaxed) {
            // winit sets the style again now and then (focus, maximize): without the caption.
            if msg == WM_STYLECHANGING && wp as i32 == GWL_STYLE {
                unsafe { (*(lp as *mut STYLESTRUCT)).styleNew &= !(WS_CAPTION | WS_THICKFRAME) };
            }
            // Activation still goes on to winit, but Windows mustn't paint a title bar for it.
            if msg == WM_NCACTIVATE {
                unsafe { DefSubclassProc(h, msg, wp, -1) };
                return 1;
            }
            if msg == WM_NCPAINT {
                return 0;
            }
        }
        if msg == WM_NCCALCSIZE && wp != 0 {
            let p = lp as *mut NCCALCSIZE_PARAMS;
            if unsafe { IsZoomed(h) } != 0 {
                let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) } != 0 {
                    let mut w = mi.rcWork;
                    w.bottom -= 1;
                    unsafe { (*p).rgrc[0] = w };
                }
            }
            return 0;
        }
        unsafe { DefSubclassProc(h, msg, wp, lp) }
    }
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    unsafe {
        SetWindowSubclass(h, Some(proc), 1, 0);
        // Intel's OpenGL (older chips): no title bar style, and kept off (see NO_CAPTION).
        if NO_CAPTION.load(std::sync::atomic::Ordering::Relaxed) {
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            SetWindowLongW(h, GWL_STYLE, (style & !(WS_CAPTION | WS_THICKFRAME)) as i32);
            window_log("Intel OpenGL: window without the title bar and sizing frame styles");
        }
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // Some Windows 10 graphics drivers keep putting the picture where the old frame had
        // it (lower and to the right) until the window really changes size: so it does, by
        // a pixel and back.
        if IsZoomed(h) == 0 {
            let mut wr: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
            GetWindowRect(h, &mut wr);
            let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
            let f = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, ww, wh + 1, f);
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, ww, wh, f);
            window_log("resized by a pixel and back after the frame change");
        }
    }
}

#[cfg(not(windows))]
fn keep_maximized_short(_hwnd: isize) {}

/// On some Windows 10 setups the drawing area ends up a different size from what egui was
/// told (the frame changes after the window is made), so the drawing sits lower than the
/// pointer and clicks land a row off. When the two disagree, the window is nudged a pixel
/// and back, which makes Windows report its real size again.
#[cfg(windows)]
fn resync_client_size(hwnd: isize, ctx: &egui::Context) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if hwnd == 0 {
        return;
    }
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    let mut c: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(h, &mut c) } == 0 || unsafe { IsIconic(h) } != 0 {
        return;
    }
    let ppp = ctx.pixels_per_point();
    let r = ctx.content_rect();
    let (w, hh) = ((c.right - c.left) as f32, (c.bottom - c.top) as f32);
    // Where the drawing area starts, against the window: they should be the same corner. If
    // Windows still keeps a title bar's room at the top (seen on Windows 10), the title bar
    // style is taken off so there's no room for one.
    let mut wr0: RECT = unsafe { std::mem::zeroed() };
    let mut o = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    unsafe {
        GetWindowRect(h, &mut wr0);
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(h, &mut o);
    }
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    window_log(&format!(
        "window {},{} {}x{} | client at {},{} {}x{} | egui {}x{} @{ppp} | style {style:#x} zoomed {}",
        wr0.left, wr0.top, wr0.right - wr0.left, wr0.bottom - wr0.top, o.x, o.y, w, hh, r.width(), r.height(), unsafe { IsZoomed(h) }
    ));
    if unsafe { IsZoomed(h) } == 0 && (o.y - wr0.top > 1 || o.x - wr0.left > 1) && style & WS_CAPTION == WS_CAPTION {
        static STRIPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !STRIPPED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            window_log("drawing area starts below the window's corner: taking the title bar style off");
            unsafe {
                SetWindowLongW(h, GWL_STYLE, (style & !(WS_CAPTION & !WS_BORDER)) as i32);
                SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
            ctx.request_repaint();
            return;
        }
    }
    if w < 1.0 || hh < 1.0 || ((r.width() * ppp - w).abs() <= 2.0 && (r.height() * ppp - hh).abs() <= 2.0) {
        return;
    }
    // A few tries at most, so a mismatch that won't go away can't keep the window jumping.
    static TRIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if TRIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 6 {
        return;
    }
    let mut wr: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(h, &mut wr);
        let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
        let f = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        if IsZoomed(h) == 0 {
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, ww, wh + 1, f);
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, ww, wh, f);
        } else {
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, f | SWP_NOSIZE);
        }
    }
    ctx.request_repaint();
}

static LOG_LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The graphics card OpenGL draws with.
static GPU: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// What to send when the window draws wrong on someone's PC: the version, Windows', the
/// screen scale, the window's sizes now and what the window log noted since it started.
fn debug_info(hwnd: isize, ctx: &egui::Context) -> String {
    let mut out = format!("SoundPuff {}\n", env!("CARGO_PKG_VERSION"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let q = |v: &str| {
            std::process::Command::new("reg")
                .args(["query", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "/v", v])
                .creation_flags(0x0800_0000)
                .output()
                .ok()
                .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().find(|l| l.contains(v)).map(|l| l.split_whitespace().skip(2).collect::<Vec<_>>().join(" ")))
                .unwrap_or_default()
        };
        out.push_str(&format!("Windows: {} {} build {}.{}\n", q("ProductName"), q("DisplayVersion"), q("CurrentBuildNumber"), q("UBR")));
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        if hwnd != 0 {
            let h = hwnd as windows_sys::Win32::Foundation::HWND;
            let (mut wr, mut c): (RECT, RECT) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
            let mut o = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            unsafe {
                GetWindowRect(h, &mut wr);
                GetClientRect(h, &mut c);
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(h, &mut o);
            }
            let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
            let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
            out.push_str(&format!(
                "now: window {},{} {}x{} | client at {},{} {}x{} | style {style:#x} ex {ex:#x} zoomed {}\n",
                wr.left, wr.top, wr.right - wr.left, wr.bottom - wr.top, o.x, o.y, c.right, c.bottom, unsafe { IsZoomed(h) }
            ));
        }
    }
    out.push_str(&format!("GPU: {}\n",GPU.get().map_or("?", |s| s.as_str())));
    let r = ctx.content_rect();
    out.push_str(&format!("egui: {}x{} points @ {} px/pt, native {:?}\n", r.width(), r.height(), ctx.pixels_per_point(), ctx.native_pixels_per_point()));
    out.push_str("log:\n");
    for l in LOG_LINES.lock().unwrap().iter() {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// The window's sizes, for when it draws wrong on someone's PC: the first lines and every
/// change, into window_log.txt beside the settings (kept short).
#[cfg(not(windows))]
fn window_log(_line: &str) {}

#[cfg(windows)]
fn window_log(line: &str) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mut last = LAST.lock().unwrap();
    if *last == line || COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 60 {
        return;
    }
    *last = line.to_string();
    LOG_LINES.lock().unwrap().push(line.to_string());
    let path = prefs_path().with_file_name("window_log.txt");
    let fresh = COUNT.load(std::sync::atomic::Ordering::Relaxed) == 1;
    let mut text = if fresh { format!("SoundPuff {}\n", env!("CARGO_PKG_VERSION")) } else { std::fs::read_to_string(&path).unwrap_or_default() };
    text.push_str(line);
    text.push('\n');
    let _ = std::fs::write(path, text);
}

#[cfg(not(windows))]
fn resync_client_size(_hwnd: isize, _ctx: &egui::Context) {}

#[cfg(not(windows))]
fn win_fullscreen(_hwnd: isize, _on: bool) -> bool {
    false
}

/// Where per-user app data goes: %LOCALAPPDATA% on Windows, Application Support on a Mac.
pub fn data_base() -> std::path::PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    base.unwrap_or_else(std::env::temp_dir)
}

/// Opens `url` (or a file or folder) with the system: the default browser for a link.
fn browse(url: impl AsRef<std::ffi::OsStr>) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Shows `path` selected in Explorer / Finder.
fn reveal(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // As is: Explorer won't take "/select,…" in quotes (which a path with spaces would get).
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"))).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    browse(path.parent().unwrap_or(path));
}

/// A small gear: the settings icon.
fn gear(p: &egui::Painter, c: Pos2, col: Color32) {
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * 6.0, c + d * 8.5], Stroke::new(2.6, col));
    }
    p.circle_stroke(c, 5.8, Stroke::new(2.0, col));
    p.circle_filled(c, 2.0, col);
}

#[cfg(test)]
mod font_center_tests {
    use super::*;
    /// Where "0H次" sits in its line for a font file, as a fraction of the size (+: high).
    fn measure(path: &str, shift: f32) -> f32 {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("t".into(), Arc::new(font_file(path).unwrap().tweak(egui::FontTweak { y_offset_factor: shift, ..Default::default() })));
        fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "t".into());
        ctx.set_fonts(fonts);
        let _ = ctx.run_ui(Default::default(), |_| {});
        let mut out = 0.0;
        let _ = ctx.run_ui(Default::default(), |ui| {
            let g = ui.ctx().fonts_mut(|f| f.layout_no_wrap("0H次".into(), FontId::proportional(100.0), Color32::WHITE));
            let row = &g.rows[0];
            let (mut top, mut bottom) = (f32::MAX, f32::MIN);
            for gl in &row.row.glyphs {
                let t = row.pos.y + gl.pos.y + gl.uv_rect.offset.y;
                top = top.min(t);
                bottom = bottom.max(t + gl.uv_rect.size.y);
            }
            out = (row.pos.y + row.row.size.y / 2.0 - (top + bottom) / 2.0) / 100.0;
        });
        out
    }
    #[test]
    #[ignore]
    fn print_offsets() {
        for p in ["C:/Windows/Fonts/NotoSansJP-Regular.ttf", "C:/Windows/Fonts/YuGothM.ttc", "C:/Windows/Fonts/meiryo.ttc"] {
            let o = measure(p, 0.0);
            let after = measure(p, o);
            println!("{p}: off {o:.3}, after shifting {after:.3}");
        }
    }
}
