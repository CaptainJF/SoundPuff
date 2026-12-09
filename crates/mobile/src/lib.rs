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

/// The iOS app: called from the `soundpuff-ios` binary's `main` (winit starts UIKit there).
#[cfg(target_os = "ios")]
pub fn ios_main() {
    let _ = log::set_boxed_logger(Box::new(IosLog)).map(|()| log::set_max_level(log::LevelFilter::Info));
    std::panic::set_hook(Box::new(|p| log::error!("panic: {p}")));
    let dir = platform::ios::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    soundpuff_core::set_cache_root(dir);
    if let Some(l) = platform::ios::locale() {
        // Safety: set once at start, before any other thread runs.
        unsafe { std::env::set_var("LANG", l.replace('-', "_")) };
    }
    platform::ios::init_audio();
    platform::ios::full_screen_window();
    // Ask the GPU for only what it has: the simulator's Metal falls short of wgpu's defaults.
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = std::sync::Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
        label: Some("egui wgpu device"),
        required_limits: adapter.limits(),
        ..Default::default()
    });
    let wgpu_options = eframe::egui_wgpu::WgpuConfiguration { wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup), ..Default::default() };
    let options = eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, wgpu_options, ..Default::default() };
    if let Err(e) = eframe::run_native("SoundPuff", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc))))) {
        log::error!("eframe: {e}");
    }
}

/// Log lines go to stderr, which the simulator's console and `simctl launch --console` show.
#[cfg(target_os = "ios")]
struct IosLog;

#[cfg(target_os = "ios")]
impl log::Log for IosLog {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        eprintln!("SoundPuff {} {}", r.level(), r.args());
    }
    fn flush(&self) {}
}
