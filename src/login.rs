//! Signing in: the app runs itself with `--login <file>`, which opens soundcloud.com's own
//! sign-in page in a small WebView2 window. The person signs in there (the app never sees
//! the password); once soundcloud.com has set its `oauth_token` cookie, it's written to
//! `<file>` and the window closes. The window keeps its own browser profile, so a later
//! sign-in remembers the account until Sign out clears it.

use crate::i18n::tl;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;

/// The sign-in window's browser profile.
pub fn profile_dir() -> PathBuf {
    crate::cache_root().join("webview")
}

/// Runs the sign-in window (in its own process) and exits. With `old`, it's the quiet
/// refresh: soundcloud.com loads unseen in the saved profile, which renews its token, and
/// the first token that isn't `old` is written (or it gives up after 40 s, exit 3).
pub fn run(out: PathBuf, old: Option<String>) -> ! {
    let el = EventLoop::new();
    let quiet = old.is_some();
    let started = Instant::now();
    let win = WindowBuilder::new()
        .with_visible(!quiet)
        .with_title("SoundCloud にログイン")
        .with_inner_size(LogicalSize::new(480.0, 760.0))
        .build(&el)
        .expect("window");
    let mut ctx = wry::WebContext::new(Some(profile_dir()));
    let view = wry::WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(if quiet { "https://soundcloud.com/discover" } else { "https://soundcloud.com/signin" })
        // Sign-in (SoundCloud's own, Google, Apple…) opens in a popup: let it, as a browser would.
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Allow)
        .build(&win)
        .unwrap_or_else(|e| {
            eprintln!("webview: {e}");
            std::process::exit(2)
        });
    el.run(move |event, _, flow| {
        let _ = (&ctx, &win);
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(600));
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => std::process::exit(1),
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let token = view.cookies_for_url("https://soundcloud.com/").ok().and_then(|cs| cs.into_iter().find(|c| c.name() == "oauth_token" && !c.value().is_empty()).map(|c| c.value().to_string()));
                if let Some(t) = token.filter(|t| old.as_deref() != Some(t.as_str())) {
                    let _ = std::fs::write(&out, t);
                    std::process::exit(0);
                }
                if quiet && started.elapsed() > Duration::from_secs(40) {
                    std::process::exit(3);
                }
            }
            _ => {}
        }
    })
}

/// Opens the sign-in window and waits for it: the token, or None if it was closed.
pub fn sign_in() -> anyhow::Result<Option<String>> {
    let out = std::env::temp_dir().join(format!("sc-login-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let status = std::process::Command::new(std::env::current_exe()?).arg("--login").arg(&out).status()?;
    if status.code() == Some(2) {
        anyhow::bail!("{}", tl("ログイン画面を開けませんでした（WebView2 が必要です）").to_string());
    }
    let token = std::fs::read_to_string(&out).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let _ = std::fs::remove_file(&out);
    Ok(token)
}

/// Another token from the saved sign-in's profile, not `old` (which may still be a stale
/// one: the site renews it a moment after loading, so check it). None: nothing new.
pub fn refresh(old: &str) -> Option<String> {
    let out = std::env::temp_dir().join(format!("sc-refresh-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let ok = std::process::Command::new(std::env::current_exe().ok()?).arg("--refresh").arg(&out).arg(old).status().ok()?.success();
    let token = std::fs::read_to_string(&out).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && t != old);
    let _ = std::fs::remove_file(&out);
    if !ok {
        return None;
    }
    token
}

/// Where the signed-in token is kept between runs.
pub fn token_path() -> PathBuf {
    crate::cache_root().join("token.txt")
}
