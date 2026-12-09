//! What the phone's system does for the app, and what it tells the app back. On Android it's
//! the Java side (`Bridge.java`): the sign-in WebView, the playback service with its
//! notification and lock-screen controls, the system text field, links. Elsewhere (tests,
//! a desktop run) these do nothing.

use std::sync::Mutex;

use soundpuff_core::api::Track;
use soundpuff_core::i18n::Lang;

/// What the media buttons (notification, lock screen, headset) ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    Seek(u64),
    /// Another app took the sound (a call), or gave it back.
    FocusLost,
    FocusBack,
}

impl MediaAction {
    /// The codes `Bridge.java` sends (`ms` only for Seek).
    pub fn from_code(code: i32, ms: i64) -> Option<Self> {
        Some(match code {
            0 => MediaAction::Play,
            1 => MediaAction::Pause,
            2 => MediaAction::Toggle,
            3 => MediaAction::Next,
            4 => MediaAction::Prev,
            5 => MediaAction::Seek(ms.max(0) as u64),
            6 => MediaAction::FocusLost,
            7 => MediaAction::FocusBack,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// The sign-in screen got a token.
    Login(String),
    /// The system text field's text (search).
    Text(String),
    /// A solved CAPTCHA's pass (the `datadome` cookie, as the page set it).
    Captcha(String),
    /// The system tab bar's tab `k` was tapped (iOS).
    Tab(usize),
}

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
/// Kept apart from the rest: the playback thread takes these even when nothing is drawn.
static MEDIA: Mutex<Vec<MediaAction>> = Mutex::new(Vec::new());

pub fn push_media(a: MediaAction) {
    MEDIA.lock().unwrap().push(a);
}

pub fn take_media() -> Vec<MediaAction> {
    std::mem::take(&mut *MEDIA.lock().unwrap())
}

pub fn push_event(e: Event) {
    EVENTS.lock().unwrap().push(e);
    #[cfg(target_os = "android")]
    android::repaint();
}

pub fn take_events() -> Vec<Event> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

/// The few settings kept between runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub theme: usize,
    pub lang: Lang,
}

impl Settings {
    fn path() -> std::path::PathBuf {
        soundpuff_core::cache_root().join("mobile-settings.txt")
    }

    pub fn parse(s: &str) -> Self {
        let mut out = Settings { theme: soundpuff_core::themes::PUFF, lang: Lang::System };
        for line in s.lines() {
            match line.split_once('=') {
                Some(("theme", v)) => out.theme = v.trim().parse().unwrap_or(out.theme),
                Some(("lang", v)) => out.lang = Lang::from_code(v),
                _ => {}
            }
        }
        out
    }

    pub fn to_text(self) -> String {
        format!("theme={}\nlang={}\n", self.theme, self.lang.code())
    }

    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default())
    }

    pub fn save(self) {
        let _ = std::fs::create_dir_all(soundpuff_core::cache_root());
        let _ = std::fs::write(Self::path(), self.to_text());
    }
}

/// The part of the screen not under the status bar, cut-outs or the navigation bar.
pub fn safe_area(ctx: &egui::Context, full: egui::Rect) -> egui::Rect {
    #[cfg(target_os = "android")]
    {
        let ppp = ctx.pixels_per_point();
        let [l, t, r, b] = android::insets();
        return egui::Rect::from_min_max(full.min + egui::vec2(l as f32 / ppp, t as f32 / ppp), full.max - egui::vec2(r as f32 / ppp, b as f32 / ppp));
    }
    #[cfg(target_os = "ios")]
    {
        let _ = ctx;
        let [l, t, r, b] = ios::insets();
        return egui::Rect::from_min_max(full.min + egui::vec2(l, t), full.max - egui::vec2(r, b));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = ctx;
        full
    }
}

macro_rules! on_ios {
    ($($body:tt)*) => {{
        #[cfg(target_os = "ios")]
        { $($body)* }
    }};
}

macro_rules! on_android {
    ($($body:tt)*) => {{
        #[cfg(target_os = "android")]
        { $($body)* }
    }};
}

/// Tells the playback service what's on (its notification and the lock screen).
pub fn now_playing(t: &Track, playing: bool) {
    now_playing_at(t, playing, 0);
}

/// The same, with where in the song it is (ms).
pub fn now_playing_at(t: &Track, playing: bool, pos_ms: i64) {
    let _ = (t, playing, pos_ms);
    on_android!(android::now_playing(t, playing, pos_ms));
    on_ios!(ios::now_playing(t.title.clone(), t.artist.clone(), t.artwork.as_deref().unwrap_or("").replace("-large.", "-t500x500."), t.duration_ms, pos_ms, playing));
}

pub fn stop_service() {
    on_android!(android::call_void("stopPlayback", "(Landroid/app/Activity;)V", &[]));
    on_ios!(ios::stop());
}

pub fn start_login() {
    on_android!(android::call_void("startLogin", "(Landroid/app/Activity;)V", &[]));
    on_ios!(ios::start_login());
}

/// A fresh token after `old` was refused: the site renews it in an unseen page with the
/// sign-in's cookies (see Bridge.refreshToken). Blocks up to ~30 s; call off the UI thread.
pub fn refresh_token(old: &str) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        android::refresh_token(old)
    }
    #[cfg(target_os = "ios")]
    {
        ios::refresh_token(old)
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = old;
        None
    }
}

pub fn clear_login() {
    on_android!(android::call_void("clearLogin", "(Landroid/app/Activity;)V", &[]));
    on_ios!(ios::clear_login());
}

/// Where the search field sits, in pixels, and what it shows: sent to Android only when it
/// changes. A frame that doesn't draw it hides it (see `end_frame`).
#[derive(Clone, PartialEq)]
pub struct FieldSpec {
    pub rect: [i32; 4],
    pub text: String,
    pub hint: String,
    pub size_px: f32,
    pub color: u32,
    pub hint_color: u32,
}

static FIELD_SHOWN: std::sync::Mutex<Option<FieldSpec>> = std::sync::Mutex::new(None);
static FIELD_DRAWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The search screen's text field, a real Android one laid over the bar, this frame.
pub fn search_field(spec: FieldSpec) {
    FIELD_DRAWN.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut shown = FIELD_SHOWN.lock().unwrap();
    if shown.as_ref() == Some(&spec) {
        return;
    }
    on_android!(android::search_field(&spec));
    on_ios!(ios::search_field(spec.clone()));
    *shown = Some(spec);
}

/// After each frame: the field goes away when nothing drew it (another screen, the player
/// or a sheet over it). `covered` is true when something is drawn over the page.
pub fn end_frame(covered: bool) {
    let drawn = FIELD_DRAWN.swap(false, std::sync::atomic::Ordering::Relaxed);
    let mut shown = FIELD_SHOWN.lock().unwrap();
    if (!drawn || covered) && shown.is_some() {
        on_android!(android::call_void("hideSearchField", "(Landroid/app/Activity;)V", &[]));
        on_ios!(ios::hide_search_field());
        *shown = None;
    }
}

/// The system's own text field in a dialog; its text comes back as `Event::Text`.
pub fn ask_text(title: &str, current: &str) {
    let _ = (title, current);
    on_android!(android::ask_text(title, current));
    on_ios!(ios::ask_text(title.to_string(), current.to_string()));
}

pub fn open_url(url: &str) {
    let _ = url;
    on_android!(android::open_url(url));
    on_ios!(ios::open_url(url.to_string()));
}

/// Back on the first page: the app goes behind (and keeps playing), as music apps do.
pub fn move_to_back() {
    on_android!(android::call_void("moveToBack", "(Landroid/app/Activity;)V", &[]));
}

#[cfg(target_os = "ios")]
#[path = "ios.rs"]
pub mod ios;

#[cfg(target_os = "android")]
pub mod android {
    use std::sync::OnceLock;

    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::{jint, jlong};
    use jni::{JNIEnv, JavaVM};
    use winit::platform::android::activity::AndroidApp;

    use super::{Event, MediaAction, push_event, push_media};

    static APP: OnceLock<AndroidApp> = OnceLock::new();
    static CTX: OnceLock<egui::Context> = OnceLock::new();

    pub fn init(app: &AndroidApp) {
        let _ = APP.set(app.clone());
    }

    pub fn set_ctx(ctx: &egui::Context) {
        let _ = CTX.set(ctx.clone());
    }

    pub fn repaint() {
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }

    fn vm() -> Option<JavaVM> {
        let app = APP.get()?;
        unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _).ok() }
    }

    /// Runs `f` with the Bridge class (loaded through the app's class loader: this thread
    /// isn't Java's, so FindClass alone wouldn't see the app's classes) and the activity.
    fn with_bridge<R>(f: impl FnOnce(&mut JNIEnv, &JClass, &JObject) -> jni::errors::Result<R>) -> Option<R> {
        let app = APP.get()?;
        let vm = vm()?;
        let mut env = vm.attach_current_thread().ok()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| {
            let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("io.github.captainjf.soundpuff.Bridge")?;
            let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
            let class = JClass::from(class);
            f(&mut env, &class, &activity)
        })();
        if let Err(e) = &r {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            log::error!("Bridge call failed: {e}");
        }
        std::mem::forget(activity);
        r.ok()
    }

    /// A Bridge method taking the activity (then `args`) and returning nothing.
    pub fn call_void(name: &str, sig: &str, args: &[JValue]) {
        with_bridge(|env, class, act| {
            let mut all = vec![JValue::Object(act)];
            all.extend_from_slice(args);
            env.call_static_method(class, name, sig, &all)?;
            Ok(())
        });
    }

    pub fn now_playing(t: &soundpuff_core::api::Track, playing: bool, pos_ms: i64) {
        with_bridge(|env, class, act| {
            let title = env.new_string(&t.title)?;
            let artist = env.new_string(&t.artist)?;
            let art = env.new_string(t.artwork.as_deref().unwrap_or("").replace("-large.", "-t500x500."))?;
            env.call_static_method(
                class,
                "nowPlaying",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JJZ)V",
                &[JValue::Object(act), JValue::Object(&title), JValue::Object(&artist), JValue::Object(&art), JValue::Long(t.duration_ms as i64), JValue::Long(pos_ms), JValue::Bool(playing as u8)],
            )?;
            Ok(())
        });
    }

    pub fn ask_text(title: &str, current: &str) {
        with_bridge(|env, class, act| {
            let a = env.new_string(title)?;
            let b = env.new_string(current)?;
            env.call_static_method(class, "askText", "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(act), JValue::Object(&a), JValue::Object(&b)])?;
            Ok(())
        });
    }

    pub fn search_field(f: &super::FieldSpec) {
        with_bridge(|env, class, act| {
            let t = env.new_string(&f.text)?;
            let h = env.new_string(&f.hint)?;
            let [x, y, w, hgt] = f.rect;
            env.call_static_method(
                class,
                "searchField",
                "(Landroid/app/Activity;IIIILjava/lang/String;Ljava/lang/String;FII)V",
                &[JValue::Object(act), JValue::Int(x), JValue::Int(y), JValue::Int(w), JValue::Int(hgt), JValue::Object(&t), JValue::Object(&h), JValue::Float(f.size_px), JValue::Int(f.color as i32), JValue::Int(f.hint_color as i32)],
            )?;
            Ok(())
        });
    }

    pub fn open_url(url: &str) {
        with_bridge(|env, class, act| {
            let u = env.new_string(url)?;
            env.call_static_method(class, "openUrl", "(Landroid/app/Activity;Ljava/lang/String;)V", &[JValue::Object(act), JValue::Object(&u)])?;
            Ok(())
        });
    }

    /// The system bars' and cut-outs' sizes in pixels: left, top, right, bottom. Asked
    /// once a second at most (it changes only on rotation).
    pub fn insets() -> [i32; 4] {
        use std::sync::Mutex;
        use std::time::Instant;
        static LAST: Mutex<Option<(Instant, [i32; 4])>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap();
        if let Some((at, v)) = *last {
            if at.elapsed().as_millis() < 1000 {
                return v;
            }
        }
        let v = with_bridge(|env, class, act| {
            let arr = env.call_static_method(class, "insets", "(Landroid/app/Activity;)[I", &[JValue::Object(act)])?.l()?;
            let arr = jni::objects::JIntArray::from(arr);
            let mut out = [0i32; 4];
            env.get_int_array_region(&arr, 0, &mut out)?;
            Ok(out)
        })
        .unwrap_or([0, 48, 0, 96]);
        *last = Some((Instant::now(), v));
        v
    }

    pub fn refresh_token(old: &str) -> Option<String> {
        with_bridge(|env, class, act| {
            let o = env.new_string(old)?;
            let r = env.call_static_method(class, "refreshToken", "(Landroid/app/Activity;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(act), JValue::Object(&o)])?.l()?;
            if r.is_null() {
                return Ok(None);
            }
            Ok(Some(env.get_string(&JString::from(r))?.into()))
        })
        .flatten()
    }

    /// The phone's language ("ja", "en-US", …).
    pub fn locale() -> Option<String> {
        with_bridge(|env, class, _| {
            let s = env.call_static_method(class, "locale", "()Ljava/lang/String;", &[])?.l()?;
            Ok(env.get_string(&JString::from(s))?.into())
        })
    }

    fn string(env: &mut JNIEnv, s: &JString) -> String {
        env.get_string(s).map(|s| s.into()).unwrap_or_default()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_captainjf_soundpuff_Bridge_onMedia(_env: JNIEnv, _c: JClass, code: jint, ms: jlong) {
        if let Some(a) = MediaAction::from_code(code, ms) {
            push_media(a);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_captainjf_soundpuff_Bridge_onLogin(mut env: JNIEnv, _c: JClass, token: JString) {
        let t = string(&mut env, &token);
        if !t.is_empty() {
            push_event(Event::Login(t));
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_captainjf_soundpuff_Bridge_onText(mut env: JNIEnv, _c: JClass, text: JString) {
        let t = string(&mut env, &text);
        push_event(Event::Text(t));
    }
}

/// Puts `text` on the clipboard.
pub fn copy_text(ctx: &egui::Context, text: String) {
    #[cfg(target_os = "ios")]
    {
        let _ = ctx;
        ios::copy_text(text);
    }
    #[cfg(not(target_os = "ios"))]
    ctx.copy_text(text);
}

/// Shows SoundCloud's bot-check CAPTCHA for the user to solve (iOS; elsewhere, the browser).
pub fn show_captcha(url: &str) {
    #[cfg(target_os = "ios")]
    ios::show_captcha(url.to_string());
    #[cfg(not(target_os = "ios"))]
    open_url(url);
}

/// The User-Agent the CAPTCHA page is shown under (its pass is tied to it).
pub fn web_ua() -> &'static str {
    #[cfg(target_os = "ios")]
    return ios::WEB_UA;
    #[cfg(not(target_os = "ios"))]
    ""
}
