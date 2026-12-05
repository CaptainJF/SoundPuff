// The exe's icon (Explorer, taskbar pin, Alt+Tab before the window sets its own).
fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "SoundPuff");
        res.set("FileDescription", "SoundPuff");
        res.compile().expect("icon resource");
    }
}
