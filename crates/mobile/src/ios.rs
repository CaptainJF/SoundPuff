//! What iOS does for the app, written with objc2 (no Swift, no Xcode project): the sign-in
//! web page, playing on with the screen off (AVAudioSession), the lock screen and Control
//! Centre (MPNowPlayingInfoCenter / MPRemoteCommandCenter), the text dialog and links.
//! UIKit wants the main thread, so calls from elsewhere go there through GCD.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send};
use objc2_avf_audio::{AVAudioSession, AVAudioSessionCategoryPlayback};
use objc2_foundation::{NSArray, NSHTTPCookie, NSMutableDictionary, NSNumber, NSString, NSURL, NSURLRequest};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter,
    MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyPlaybackRate, MPNowPlayingPlaybackState, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus,
};
use objc2_ui_kit::{UIImage, UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication, UITextField, UIViewController, UIWindow};
use objc2_ui_kit::{UIBarButtonItem, UIBarButtonSystemItem, UINavigationController, UIView};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

// objc2-web-kit only has the Mac's WKWebView (an NSView); on iOS it's reached by name.
#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

fn later(ms: u64, f: impl FnOnce() + Send + 'static) {
    let when = dispatch2::DispatchTime::try_from(Duration::from_millis(ms)).unwrap_or(dispatch2::DispatchTime::NOW);
    let _ = DispatchQueue::main().after(when, f);
}

use super::{Event, MediaAction, push_event, push_media};

static CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn set_ctx(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

pub fn repaint() {
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
}

/// While the keyboard or something of UIKit's is up (the search field, a dialog, the
/// sign-in page), winit draws nothing when asked from outside a frame, so what those send
/// back would wait for the next touch. Then the page keeps a slow tick going instead.
pub fn needs_ticks() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    // The field on show: a tap on it goes to UIKit, not winit, so no frame follows that either.
    let typing = FIELD.with(|f| f.borrow().as_ref().is_some_and(|(tf, _)| !tf.isHidden()));
    let covered = key_window(mtm).and_then(|w| w.rootViewController()).is_some_and(|vc| vc.presentedViewController().is_some());
    typing || covered
}

fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(mtm) = MainThreadMarker::new() {
        f(mtm);
    } else {
        DispatchQueue::main().exec_async(move || f(MainThreadMarker::new().expect("main queue")));
    }
}

/// Where the app keeps its things: Library/Application Support inside its container.
pub fn data_dir() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::Path::new(&home).join("Library/Application Support/SoundPuff")
}

/// The phone's first language ("ja-JP", …).
pub fn locale() -> Option<String> {
    let langs = objc2_foundation::NSLocale::preferredLanguages();
    langs.firstObject().map(|s| s.to_string())
}

/// Sound keeps going with the screen locked or the app behind; the lock screen's buttons
/// come here. Once, at start.
pub fn init_audio() {
    unsafe {
        let s = AVAudioSession::sharedInstance();
        if let Some(cat) = AVAudioSessionCategoryPlayback {
            if let Err(e) = s.setCategory_error(cat) {
                log::error!("audio session category: {e:?}");
            }
        }
        if let Err(e) = s.setActive_error(true) {
            log::error!("audio session active: {e:?}");
        }
        let c = MPRemoteCommandCenter::sharedCommandCenter();
        let add = |cmd: Retained<objc2_media_player::MPRemoteCommand>, a: MediaAction| {
            let h = RcBlock::new(move |_e: NonNull<MPRemoteCommandEvent>| {
                push_media(a);
                MPRemoteCommandHandlerStatus::Success
            });
            cmd.setEnabled(true);
            let _: Retained<AnyObject> = cmd.addTargetWithHandler(&h);
        };
        add(c.playCommand(), MediaAction::Play);
        add(c.pauseCommand(), MediaAction::Pause);
        add(c.togglePlayPauseCommand(), MediaAction::Toggle);
        add(c.nextTrackCommand(), MediaAction::Next);
        add(c.previousTrackCommand(), MediaAction::Prev);
        let seek = c.changePlaybackPositionCommand();
        seek.setEnabled(true);
        let h = RcBlock::new(|e: NonNull<MPRemoteCommandEvent>| {
            let e: &MPChangePlaybackPositionCommandEvent = &*(e.as_ptr() as *const MPChangePlaybackPositionCommandEvent);
            push_media(MediaAction::Seek((e.positionTime() * 1000.0).max(0.0) as u64));
            MPRemoteCommandHandlerStatus::Success
        });
        let _: Retained<AnyObject> = seek.addTargetWithHandler(&h);
    }
}

/// The cover shown on the lock screen: its URL, and the picture once fetched.
struct Art {
    url: String,
    image: Option<Retained<AnyObject>>,
}

thread_local! {
    static ART: RefCell<Option<Art>> = const { RefCell::new(None) };
    /// The last call, to send again when the cover arrives.
    static LAST: RefCell<Option<(String, String, u64, i64, bool)>> = const { RefCell::new(None) };
}

/// Fetches `url` off the main thread, then shows it (if it's still the song on).
fn fetch_art(url: String) {
    std::thread::spawn(move || {
        let bytes = reqwest::blocking::get(&url).and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).ok();
        let Some(bytes) = bytes else { return };
        on_main(move |_| unsafe {
            let still = ART.with(|a| a.borrow().as_ref().is_some_and(|a| a.url == url));
            if !still {
                return;
            }
            let data = objc2_foundation::NSData::with_bytes(&bytes);
            let Some(img) = UIImage::imageWithData(&data) else { return };
            let size = img.size();
            let held: Retained<AnyObject> = Retained::cast_unchecked(img);
            let for_block = held.clone();
            // The system asks for the picture at a size; the one we have does for all.
            let handler = RcBlock::new(move |_s: objc2_core_foundation::CGSize| -> *mut AnyObject { Retained::as_ptr(&for_block) as *mut AnyObject });
            let cls = objc2::runtime::AnyClass::get(c"MPMediaItemArtwork").unwrap();
            let a: objc2::rc::Allocated<AnyObject> = msg_send![cls, alloc];
            let art: Retained<AnyObject> = msg_send![a, initWithBoundsSize: size, requestHandler: &*handler];
            let _ = held;
            ART.with(|a| {
                if let Some(a) = a.borrow_mut().as_mut() {
                    a.image = Some(art);
                }
            });
            if let Some((t, ar, d, p, pl)) = LAST.with(|l| l.borrow().clone()) {
                set_info(&t, &ar, d, p, pl);
            }
        });
    });
}

/// What the lock screen and Control Centre show.
pub fn now_playing(title: String, artist: String, art_url: String, duration_ms: u64, pos_ms: i64, playing: bool) {
    on_main(move |_| {
        LAST.with(|l| *l.borrow_mut() = Some((title.clone(), artist.clone(), duration_ms, pos_ms, playing)));
        let new = ART.with(|a| a.borrow().as_ref().map(|a| a.url != art_url).unwrap_or(true));
        if new {
            ART.with(|a| *a.borrow_mut() = Some(Art { url: art_url.clone(), image: None }));
            if !art_url.is_empty() {
                fetch_art(art_url);
            }
        }
        set_info(&title, &artist, duration_ms, pos_ms, playing);
    });
}

fn set_info(title: &str, artist: &str, duration_ms: u64, pos_ms: i64, playing: bool) {
    unsafe {
        let info: Retained<NSMutableDictionary<NSString, AnyObject>> = NSMutableDictionary::new();
        let put = |k: &NSString, v: &AnyObject| {
            let _: () = msg_send![&*info, setObject: v, forKey: k];
        };
        put(MPMediaItemPropertyTitle, &NSString::from_str(title));
        put(MPMediaItemPropertyArtist, &NSString::from_str(artist));
        put(MPMediaItemPropertyPlaybackDuration, &NSNumber::new_f64(duration_ms as f64 / 1000.0));
        put(MPNowPlayingInfoPropertyElapsedPlaybackTime, &NSNumber::new_f64(pos_ms.max(0) as f64 / 1000.0));
        put(MPNowPlayingInfoPropertyPlaybackRate, &NSNumber::new_f64(if playing { 1.0 } else { 0.0 }));
        if let Some(art) = ART.with(|a| a.borrow().as_ref().and_then(|a| a.image.clone())) {
            put(MPMediaItemPropertyArtwork, &art);
        }
        let center = MPNowPlayingInfoCenter::defaultCenter();
        let _: () = msg_send![&*center, setNowPlayingInfo: &*info];
        center.setPlaybackState(if playing { MPNowPlayingPlaybackState::Playing } else { MPNowPlayingPlaybackState::Paused });
    }
}

pub fn stop() {
    on_main(|_| unsafe {
        let center = MPNowPlayingInfoCenter::defaultCenter();
        let none: Option<&AnyObject> = None;
        let _: () = msg_send![&*center, setNowPlayingInfo: none];
        center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
    });
}

fn key_window(mtm: MainThreadMarker) -> Option<Retained<UIWindow>> {
    let app = UIApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    let w: Option<Retained<UIWindow>> = unsafe { msg_send![&*app, keyWindow] };
    w.or_else(|| {
        #[allow(deprecated)]
        let ws: Retained<NSArray<UIWindow>> = unsafe { msg_send![&*app, windows] };
        ws.firstObject()
    })
}

/// The controller to show things over (the top one presented).
fn top_controller(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let mut vc = key_window(mtm)?.rootViewController()?;
    while let Some(p) = vc.presentedViewController() {
        vc = p;
    }
    Some(vc)
}

type InsetsFn = unsafe extern "C-unwind" fn(&UIWindow, objc2::runtime::Sel) -> objc2_ui_kit::UIEdgeInsets;
static REAL_INSETS: OnceLock<InsetsFn> = OnceLock::new();

/// winit sizes the app's window by its safe area while eframe draws over the whole screen,
/// so the picture came out stretched. winit's window is told it has none (the app leaves
/// room itself, from `insets`); every other window keeps its own.
pub fn full_screen_window() {
    unsafe extern "C-unwind" fn patched(w: &UIWindow, sel: objc2::runtime::Sel) -> objc2_ui_kit::UIEdgeInsets {
        let real = REAL_INSETS.get().expect("set before swapping");
        let name = w.class().name().to_bytes();
        if name == b"WinitUIWindow" { objc2_ui_kit::UIEdgeInsets { top: 0.0, left: 0.0, bottom: 0.0, right: 0.0 } } else { unsafe { real(w, sel) } }
    }
    unsafe {
        let cls = objc2::class!(UIWindow);
        let sel = objc2::sel!(safeAreaInsets);
        let m = objc2::ffi::class_getInstanceMethod(cls, sel);
        if m.is_null() {
            return;
        }
        let Some(old) = objc2::ffi::method_getImplementation(m) else { return };
        let _ = REAL_INSETS.set(std::mem::transmute::<objc2::runtime::Imp, InsetsFn>(old));
        objc2::ffi::method_setImplementation(m, std::mem::transmute::<InsetsFn, objc2::runtime::Imp>(patched));
    }
}

/// The screen's safe area (status bar, notch, home bar) in points: left, top, right, bottom.
pub fn insets() -> [f32; 4] {
    const GUESS: [f32; 4] = [0.0, 59.0, 0.0, 14.0];
    let Some(mtm) = MainThreadMarker::new() else { return GUESS };
    let (Some(w), Some(real)) = (key_window(mtm), REAL_INSETS.get()) else { return GUESS };
    let i = unsafe { real(&w, objc2::sel!(safeAreaInsets)) };
    // The tabs may sit over most of the home-indicator strip, as in Apple's own apps.
    [i.left as f32, i.top as f32, i.right as f32, i.bottom as f32 * 0.4]
}

const LOGIN_URL: &str = "https://soundcloud.com/signin";

thread_local! {
    /// The sign-in page while it's up, and the page renewing a token.
    static LOGIN: RefCell<Option<Retained<UIViewController>>> = const { RefCell::new(None) };
    static HIDDEN: RefCell<Option<Retained<UIView>>> = const { RefCell::new(None) };
}

fn store(mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    unsafe { WKWebsiteDataStore::defaultDataStore(mtm) }
}

/// Calls `f` with the `oauth_token` cookie's value, if the store has one.
fn read_token(mtm: MainThreadMarker, f: impl Fn(Option<String>) + 'static) {
    let cookies = unsafe { store(mtm).httpCookieStore() };
    let block = RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| {
        let all = unsafe { all.as_ref() };
        let tok = all.iter().find(|c| c.name().to_string() == "oauth_token" && c.domain().to_string().contains("soundcloud.com")).map(|c| c.value().to_string());
        f(tok.filter(|t| !t.is_empty()));
    });
    unsafe { cookies.getAllCookies(&block) };
}

/// A WKWebView on `url`, keeping its cookies in the default store.
fn web_view(mtm: MainThreadMarker, url: &str) -> Retained<UIView> {
    unsafe {
        let conf = WKWebViewConfiguration::new(mtm);
        conf.setWebsiteDataStore(&store(mtm));
        // "Continue with Apple" (and Google, sometimes) opens a pop-up window.
        let prefs: Retained<AnyObject> = msg_send![&*conf, preferences];
        let _: () = msg_send![&*prefs, setJavaScriptCanOpenWindowsAutomatically: true];
        let wv = new_web_view(mtm, &conf);
        let url = NSURL::URLWithString(&NSString::from_str(url)).unwrap();
        let req = NSURLRequest::requestWithURL(&url);
        let _: Option<Retained<AnyObject>> = msg_send![&*wv, loadRequest: &*req];
        Retained::cast_unchecked(wv)
    }
}

/// The name the app's web pages go by (Safari's); a CAPTCHA's pass is tied to it.
pub const WEB_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";

/// Shows SoundCloud's bot-check CAPTCHA (DataDome) for the user to solve. When it's solved the
/// page hands its pass over with postMessage (to its parent frame, which is itself here); a
/// script catches that and passes the cookie on as `Event::Captcha`, and the sheet closes.
pub fn show_captcha(url: String) {
    on_main(move |mtm| unsafe {
        let Some(top) = top_controller(mtm) else { return };
        let conf = WKWebViewConfiguration::new(mtm);
        conf.setWebsiteDataStore(&store(mtm));
        let ucc: Retained<AnyObject> = msg_send![&*conf, userContentController];
        let js = NSString::from_str(
            "window.addEventListener('message', function (e) { try { var d = typeof e.data === 'string' ? JSON.parse(e.data) : e.data; if (d && d.cookie) { window.webkit.messageHandlers.dd.postMessage(String(d.cookie)); } } catch (_) {} });",
        );
        let cls = objc2::runtime::AnyClass::get(c"WKUserScript").expect("WebKit");
        let a: objc2::rc::Allocated<AnyObject> = msg_send![cls, alloc];
        let script: Retained<AnyObject> = msg_send![a, initWithSource: &*js, injectionTime: 0isize, forMainFrameOnly: true];
        let _: () = msg_send![&*ucc, addUserScript: &*script];
        let handler = CAPTCHA_HANDLER.with(|h| h.get_or_init(|| CaptchaHandler::new(mtm)).clone());
        let _: () = msg_send![&*ucc, addScriptMessageHandler: &*handler, name: &*NSString::from_str("dd")];
        let wv = new_web_view(mtm, &conf);
        let u = NSURL::URLWithString(&NSString::from_str(&url)).unwrap();
        let _: Option<Retained<AnyObject>> = msg_send![&*wv, loadRequest: &*NSURLRequest::requestWithURL(&u)];
        let vc = UIViewController::new(mtm);
        vc.setView(Some(&*Retained::cast_unchecked::<UIView>(wv)));
        let nav = UINavigationController::initWithRootViewController(mtm.alloc(), &vc);
        let cancel = CancelTarget::new(mtm);
        let bb = UIBarButtonItem::initWithBarButtonSystemItem_target_action(mtm.alloc(), UIBarButtonSystemItem::Cancel, Some(&cancel), Some(objc2::sel!(cancel)));
        vc.navigationItem().setLeftBarButtonItem(Some(&bb));
        CANCEL.with(|c| *c.borrow_mut() = Some(cancel));
        top.presentViewController_animated_completion(&nav, true, None);
        LOGIN.with(|l| *l.borrow_mut() = Some(Retained::into_super(nav)));
    });
}

thread_local! {
    static CAPTCHA_HANDLER: std::cell::OnceCell<Retained<CaptchaHandler>> = const { std::cell::OnceCell::new() };
}

objc2::define_class!(
    /// Receives the CAPTCHA page's pass (see `show_captcha`).
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    struct CaptchaHandler;

    impl CaptchaHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn received(&self, _ucc: &AnyObject, message: &AnyObject) {
            let body: Option<Retained<AnyObject>> = unsafe { msg_send![message, body] };
            let Some(body) = body else { return };
            let text: Retained<NSString> = unsafe { msg_send![&*body, description] };
            push_event(Event::Captcha(text.to_string()));
            if let Some(vc) = LOGIN.with(|l| l.borrow_mut().take()) {
                vc.dismissViewControllerAnimated_completion(true, None);
            }
        }
    }
);

impl CaptchaHandler {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

/// A WKWebView on `conf`, named as Safari, that opens pop-ups as pages over the sign-in.
unsafe fn new_web_view(mtm: MainThreadMarker, conf: &AnyObject) -> Retained<AnyObject> {
    unsafe {
        let frame = objc2_core_foundation::CGRect::new(objc2_core_foundation::CGPoint::new(0.0, 0.0), objc2_core_foundation::CGSize::new(390.0, 844.0));
        let cls = objc2::runtime::AnyClass::get(c"WKWebView").expect("WebKit");
        let a: objc2::rc::Allocated<AnyObject> = msg_send![cls, alloc];
        let wv: Retained<AnyObject> = msg_send![a, initWithFrame: frame, configuration: conf];
        // Google's sign-in refuses an embedded browser's own name; a Safari one is let in.
        let ua = NSString::from_str(WEB_UA);
        let _: () = msg_send![&*wv, setCustomUserAgent: &*ua];
        let ui = POPUPS.with(|p| p.get_or_init(|| PopupDelegate::new(mtm)).clone());
        let _: () = msg_send![&*wv, setUIDelegate: &*ui];
        wv
    }
}

thread_local! {
    static POPUPS: std::cell::OnceCell<Retained<PopupDelegate>> = const { std::cell::OnceCell::new() };
}

objc2::define_class!(
    /// The sign-in page's window.open and window.close: a pop-up is pushed onto the sign-in's
    /// navigation stack (with the configuration WebKit hands over, so it can talk back to its
    /// opener), and popped when it closes itself.
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    struct PopupDelegate;

    impl PopupDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create(&self, _wv: &AnyObject, conf: &AnyObject, _action: &AnyObject, _features: &AnyObject) -> Option<Retained<AnyObject>> {
            open_popup(MainThreadMarker::from(self), conf)
        }

        #[unsafe(method(webViewDidClose:))]
        fn did_close(&self, _wv: &AnyObject) {
            if let Some(nav) = LOGIN.with(|l| l.borrow().clone()) {
                let _: Option<Retained<AnyObject>> = unsafe { msg_send![&*nav, popViewControllerAnimated: true] };
            }
        }
    }
);

/// A pop-up's page, pushed over the sign-in; None (refused) when the sign-in isn't up.
fn open_popup(mtm: MainThreadMarker, conf: &AnyObject) -> Option<Retained<AnyObject>> {
    let nav = LOGIN.with(|l| l.borrow().clone())?;
    unsafe {
        let wv = new_web_view(mtm, conf);
        let vc = UIViewController::new(mtm);
        vc.setView(Some(&*Retained::cast_unchecked::<UIView>(wv.clone())));
        let _: () = msg_send![&*nav, pushViewController: &*vc, animated: true];
        Some(wv)
    }
}

impl PopupDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

/// Checks every half second whether the sign-in got its cookie; then closes the page.
fn watch_login(mtm: MainThreadMarker) {
    // Swiped away: stop watching.
    let shown = LOGIN.with(|l| l.borrow().as_ref().map(|vc| vc.presentingViewController().is_some()));
    match shown {
        None => return,
        Some(false) => {
            LOGIN.with(|l| *l.borrow_mut() = None);
            return;
        }
        Some(true) => {}
    }
    read_token(mtm, |tok| {
        if let Some(t) = tok {
            let mtm = MainThreadMarker::new().unwrap();
            if let Some(vc) = LOGIN.with(|l| l.borrow_mut().take()) {
                vc.dismissViewControllerAnimated_completion(true, None);
            }
            let _ = mtm;
            push_event(Event::Login(t));
        } else {
            later(500, || watch_login(MainThreadMarker::new().unwrap()));
        }
    });
}

/// Opens soundcloud.com's sign-in page over the app; the token comes back as `Event::Login`.
pub fn start_login() {
    on_main(|mtm| unsafe {
        let Some(top) = top_controller(mtm) else { return };
        let vc = UIViewController::new(mtm);
        vc.setView(Some(&web_view(mtm, LOGIN_URL)));
        let nav = UINavigationController::initWithRootViewController(mtm.alloc(), &vc);
        // A Cancel button on the bar.
        let cancel = CancelTarget::new(mtm);
        let bb = UIBarButtonItem::initWithBarButtonSystemItem_target_action(mtm.alloc(), UIBarButtonSystemItem::Cancel, Some(&cancel), Some(objc2::sel!(cancel)));
        vc.navigationItem().setLeftBarButtonItem(Some(&bb));
        CANCEL.with(|c| *c.borrow_mut() = Some(cancel));
        top.presentViewController_animated_completion(&nav, true, None);
        LOGIN.with(|l| *l.borrow_mut() = Some(Retained::into_super(nav)));
        watch_login(mtm);
    });
}

thread_local! {
    static CANCEL: RefCell<Option<Retained<CancelTarget>>> = const { RefCell::new(None) };
}

objc2::define_class!(
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    struct CancelTarget;

    impl CancelTarget {
        #[unsafe(method(cancel))]
        fn cancel(&self) {
            if let Some(vc) = LOGIN.with(|l| l.borrow_mut().take()) {
                vc.dismissViewControllerAnimated_completion(true, None);
            }
        }

        /// The search field's Search key: run it, drop the keyboard.
        #[unsafe(method(submit:))]
        fn submit(&self, field: &UITextField) {
            let text = field.text().map(|t| t.to_string()).unwrap_or_default();
            field.resignFirstResponder();
            push_event(Event::Text(text));
        }
    }
);

impl CancelTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

/// Puts `text` on the system clipboard (UIPasteboard).
pub fn copy_text(text: String) {
    on_main(move |_| unsafe {
        let Some(cls) = objc2::runtime::AnyClass::get(c"UIPasteboard") else { return };
        let pb: Retained<AnyObject> = msg_send![cls, generalPasteboard];
        let _: () = msg_send![&*pb, setString: &*NSString::from_str(&text)];
    });
}

/// Signs out: the site's cookies go too, so the next sign-in starts clean.
pub fn clear_login() {
    on_main(|mtm| unsafe {
        let st = store(mtm);
        let types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
        let since = objc2_foundation::NSDate::distantPast();
        st.removeDataOfTypes_modifiedSince_completionHandler(&types, &since, &RcBlock::new(|| {}));
    });
}

/// A fresh token after `old` was refused: soundcloud.com, loaded unseen with the sign-in's
/// cookies, renews it. Blocks up to ~30 s; never on the main thread.
pub fn refresh_token(old: &str) -> Option<String> {
    if MainThreadMarker::new().is_some() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<String>();
    let old = old.to_string();
    on_main(move |mtm| {
        let wv = web_view(mtm, "https://soundcloud.com/discover");
        HIDDEN.with(|h| *h.borrow_mut() = Some(wv));
        poll_refresh(tx, old, 60);
    });
    let r = rx.recv_timeout(Duration::from_secs(31)).ok();
    on_main(|_| HIDDEN.with(|h| *h.borrow_mut() = None));
    r
}

fn poll_refresh(tx: mpsc::Sender<String>, old: String, left: u32) {
    let mtm = MainThreadMarker::new().unwrap();
    read_token(mtm, move |tok| match tok {
        Some(t) if t != old => {
            let _ = tx.send(t);
        }
        _ if left > 0 => {
            let (tx, old) = (tx.clone(), old.clone());
            later(500, move || poll_refresh(tx, old, left - 1));
        }
        _ => {}
    });
}

/// The system's text dialog; its text comes back as `Event::Text`.
pub fn ask_text(title: String, current: String) {
    on_main(move |mtm| unsafe {
        let Some(top) = top_controller(mtm) else { return };
        let ac = UIAlertController::alertControllerWithTitle_message_preferredStyle(Some(&NSString::from_str(&title)), None, UIAlertControllerStyle::Alert, mtm);
        let cur = NSString::from_str(&current);
        let conf = RcBlock::new(move |f: NonNull<UITextField>| {
            let f = f.as_ref();
            f.setText(Some(&cur));
            f.setClearButtonMode(objc2_ui_kit::UITextFieldViewMode::WhileEditing);
        });
        ac.addTextFieldWithConfigurationHandler(Some(&conf));
        let weak = objc2::rc::Weak::from_retained(&ac);
        let ok = RcBlock::new(move |_a: NonNull<UIAlertAction>| {
            let Some(ac) = weak.load() else { return };
            let text = ac.textFields().and_then(|fs| fs.firstObject()).and_then(|f| f.text()).map(|s| s.to_string()).unwrap_or_default();
            push_event(Event::Text(text));
        });
        let cancel = UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str(soundpuff_core::i18n::tl("キャンセル"))), UIAlertActionStyle::Cancel, None, mtm);
        let okb = UIAlertAction::actionWithTitle_style_handler(Some(&NSString::from_str(&title)), UIAlertActionStyle::Default, Some(&ok), mtm);
        ac.addAction(&cancel);
        ac.addAction(&okb);
        ac.setPreferredAction(Some(&okb));
        top.presentViewController_animated_completion(&ac, true, None);
    });
}

pub fn open_url(url: String) {
    on_main(move |mtm| unsafe {
        let Some(u) = NSURL::URLWithString(&NSString::from_str(&url)) else { return };
        let app = UIApplication::sharedApplication(mtm);
        let opts: Retained<objc2_foundation::NSDictionary<NSString, AnyObject>> = objc2_foundation::NSDictionary::new();
        let _: () = msg_send![&*app, openURL: &*u, options: &*opts, completionHandler: std::ptr::null::<AnyObject>()];
    });
}


thread_local! {
    /// The search screen's text field, a real UIKit one laid over the bar, and its target.
    static FIELD: RefCell<Option<(Retained<UITextField>, Retained<CancelTarget>)>> = const { RefCell::new(None) };
}

fn color(argb: u32) -> Retained<AnyObject> {
    let [_, r, g, b] = argb.to_be_bytes();
    let cls = objc2::class!(UIColor);
    unsafe { msg_send![cls, colorWithRed: r as f64 / 255.0, green: g as f64 / 255.0, blue: b as f64 / 255.0, alpha: 1.0f64] }
}

thread_local! {
    /// The system tab bar (Liquid Glass on iOS 26), its delegate, and the tab last shown picked.
    static TABS: RefCell<Option<(Retained<AnyObject>, Retained<TabDelegate>, usize)>> = const { RefCell::new(None) };
}

objc2::define_class!(
    /// The tab bar's taps, passed on as `Event::Tab`.
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    struct TabDelegate;

    impl TabDelegate {
        #[unsafe(method(tabBar:didSelectItem:))]
        fn selected(&self, _bar: &AnyObject, item: &AnyObject) {
            let tag: isize = unsafe { msg_send![item, tag] };
            TABS.with(|t| if let Some(t) = t.borrow_mut().as_mut() { t.2 = tag as usize });
            push_event(Event::Tab(tag as usize));
        }
    }
);

/// The bar's height in points: the standard 49 and the home-indicator strip under it.
pub fn tab_bar_height() -> f32 {
    let bottom = MainThreadMarker::new()
        .and_then(|mtm| Some((key_window(mtm)?, REAL_INSETS.get()?)))
        .map(|(w, real)| unsafe { real(&w, objc2::sel!(safeAreaInsets)) }.bottom as f32)
        .unwrap_or(34.0);
    49.0 + bottom
}

/// Shows the system tab bar along the bottom, as Apple's own apps (and AQUA LIFE's TabView):
/// on iOS 26 it's drawn in Liquid Glass over the page. `labels` are the four tabs' names.
/// `down` (0..1) slides it down out of sight, as the player comes up over it.
pub fn tab_bar(show: bool, selected: usize, labels: [String; 4], down: f32) {
    on_main(move |mtm| unsafe {
        let Some(win) = key_window(mtm) else { return };
        let exists = TABS.with(|t| t.borrow().is_some());
        if !exists {
            if !show {
                return;
            }
            let cls = objc2::runtime::AnyClass::get(c"UITabBar").expect("UIKit");
            let bar: Retained<AnyObject> = msg_send![cls, new];
            let icons = ["house.fill", "square.stack.fill", "magnifyingglass", "books.vertical.fill"];
            let item_cls = objc2::runtime::AnyClass::get(c"UITabBarItem").expect("UIKit");
            let mut items = Vec::new();
            for (k, (label, icon)) in labels.iter().zip(icons).enumerate() {
                let img: Option<Retained<AnyObject>> = msg_send![objc2::class!(UIImage), systemImageNamed: &*NSString::from_str(icon)];
                let a: objc2::rc::Allocated<AnyObject> = msg_send![item_cls, alloc];
                let item: Retained<AnyObject> = msg_send![a, initWithTitle: &*NSString::from_str(label), image: img.as_deref(), tag: k as isize];
                items.push(item);
            }
            let arr = NSArray::from_retained_slice(&items);
            let _: () = msg_send![&*bar, setItems: &*arr, animated: false];
            let _: () = msg_send![&*bar, setOverrideUserInterfaceStyle: 2isize]; // dark
            let white: Retained<AnyObject> = msg_send![objc2::class!(UIColor), whiteColor];
            let _: () = msg_send![&*bar, setTintColor: &*white];
            let delegate: Retained<TabDelegate> = msg_send![mtm.alloc::<TabDelegate>(), init];
            let _: () = msg_send![&*bar, setDelegate: &*delegate];
            // Shown, not touched: taps fall through to the page (egui), which switches the tab
            // in its own frame. A tap UIKit took would wait for the next touch to be drawn.
            let _: () = msg_send![&*bar, setUserInteractionEnabled: false];
            let _: () = msg_send![&*win, addSubview: &*bar];
            TABS.with(|t| *t.borrow_mut() = Some((bar, delegate, usize::MAX)));
        }
        TABS.with(|t| {
            let mut t = t.borrow_mut();
            let Some((bar, _, last)) = t.as_mut() else { return };
            let hidden: bool = msg_send![&**bar, isHidden];
            if hidden == show {
                let _: () = msg_send![&**bar, setHidden: !show];
            }
            let bounds: objc2_core_foundation::CGRect = msg_send![&*win, bounds];
            let h = tab_bar_height() as f64;
            let frame = objc2_core_foundation::CGRect::new(
                objc2_core_foundation::CGPoint::new(0.0, bounds.size.height - h + h * down.clamp(0.0, 1.0) as f64),
                objc2_core_foundation::CGSize::new(bounds.size.width, h),
            );
            let _: () = msg_send![&**bar, setFrame: frame];
            if *last != selected {
                let items: Retained<NSArray<AnyObject>> = msg_send![&**bar, items];
                if let Some(item) = items.iter().nth(selected) {
                    let _: () = msg_send![&**bar, setSelectedItem: &*item];
                }
                *last = selected;
            }
        });
    });
}

/// Shows (or moves) the search field over `spec.rect` (pixels), as Android does.
pub fn search_field(spec: super::FieldSpec) {
    on_main(move |mtm| unsafe {
        let Some(win) = key_window(mtm) else { return };
        let screen: Retained<AnyObject> = msg_send![objc2::class!(UIScreen), mainScreen];
        let scale: f64 = msg_send![&*screen, scale];
        let scale = if scale > 0.0 { scale } else { 3.0 };
        let field = FIELD.with(|f| {
            if let Some((tf, _)) = f.borrow().as_ref() {
                return tf.clone();
            }
            let tf = UITextField::new(mtm);
            tf.setClearButtonMode(objc2_ui_kit::UITextFieldViewMode::WhileEditing);
            let _: () = msg_send![&*tf, setReturnKeyType: 6isize]; // Search
            let _: () = msg_send![&*tf, setAutocorrectionType: 1isize]; // No
            let _: () = msg_send![&*tf, setAutocapitalizationType: 0isize]; // None
            let target = CancelTarget::new(mtm);
            // UIControlEventEditingDidEndOnExit: the Return key.
            tf.addTarget_action_forControlEvents(Some(&target), objc2::sel!(submit:), objc2_ui_kit::UIControlEvents(1 << 19));
            win.addSubview(&tf);
            *f.borrow_mut() = Some((tf.clone(), target));
            tf
        });
        let [x, y, w, h] = spec.rect;
        let frame = objc2_core_foundation::CGRect::new(
            objc2_core_foundation::CGPoint::new(x as f64 / scale, y as f64 / scale),
            objc2_core_foundation::CGSize::new(w as f64 / scale, h as f64 / scale),
        );
        field.setFrame(frame);
        let font: Retained<AnyObject> = msg_send![objc2::class!(UIFont), systemFontOfSize: spec.size_px as f64 / scale];
        let _: () = msg_send![&*field, setFont: &*font];
        let _: () = msg_send![&*field, setTextColor: &*color(spec.color)];
        let _: () = msg_send![&*field, setTintColor: &*color(spec.color)];
        // The hint in the page's own faint colour.
        let attrs: Retained<NSMutableDictionary<NSString, AnyObject>> = NSMutableDictionary::new();
        let _: () = msg_send![&*attrs, setObject: &*color(spec.hint_color), forKey: &*NSString::from_str("NSColor")];
        let _: () = msg_send![&*attrs, setObject: &*font, forKey: &*NSString::from_str("NSFont")];
        let cls = objc2::class!(NSAttributedString);
        let a: objc2::rc::Allocated<AnyObject> = msg_send![cls, alloc];
        let hint: Retained<AnyObject> = msg_send![a, initWithString: &*NSString::from_str(&spec.hint), attributes: &*attrs];
        let _: () = msg_send![&*field, setAttributedPlaceholder: &*hint];
        if !field.isFirstResponder() && field.text().map(|t| t.to_string()).unwrap_or_default() != spec.text {
            field.setText(Some(&NSString::from_str(&spec.text)));
        }
        field.setHidden(false);
        win.bringSubviewToFront(&field);
    });
}

/// Hides the search field (another screen, or something drawn over it).
pub fn hide_search_field() {
    on_main(|_| {
        FIELD.with(|f| {
            if let Some((tf, _)) = f.borrow().as_ref() {
                tf.resignFirstResponder();
                tf.setHidden(true);
            }
        });
    });
}
