//! A newer release on GitHub: checked once at start, shown in Settings; tapping opens
//! its apk in the browser (Android then installs it, asking the person).

use std::sync::OnceLock;

pub use soundpuff_core::update_check::Update;

static NEWER: OnceLock<Option<Update>> = OnceLock::new();

pub fn check_in_background() {
    std::thread::spawn(|| {
        let found = soundpuff_core::update_check::latest_android(env!("CARGO_PKG_VERSION")).ok().flatten();
        let _ = NEWER.set(found);
    });
}

pub fn newer() -> Option<&'static Update> {
    NEWER.get().and_then(|u| u.as_ref())
}
