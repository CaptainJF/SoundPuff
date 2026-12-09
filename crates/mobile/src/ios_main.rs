//! The iOS app's entry point: winit starts UIKit from `main`. Elsewhere this does nothing
//! (the Android app starts from `android_main` in the library).

#[cfg(target_os = "ios")]
fn main() {
    soundpuff::ios_main();
}

#[cfg(not(target_os = "ios"))]
fn main() {}
