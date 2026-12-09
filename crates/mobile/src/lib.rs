//! SoundPuff for phones. On Android the system starts `android_main`; the screens live in `ui`.

pub mod platform;
pub mod playback;
pub mod ui;
pub mod update;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("SoundPuff"));
    std::panic::set_hook(Box::new(|p| log::error!("panic: {p}")));
    if let Some(dir) = app.internal_data_path() {
        soundpuff_core::set_cache_root(dir);
    }
    platform::android::init(&app);
    // "Same as the device" reads LANG.
    if let Some(l) = platform::android::locale() {
        // Safety: set once at start, before any other thread runs.
        unsafe { std::env::set_var("LANG", l) };
    }
    update::check_in_background();
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    if let Err(e) = eframe::run_native("SoundPuff", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc))))) {
        log::error!("eframe: {e}");
    }
}
