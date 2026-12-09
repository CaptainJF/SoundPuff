use soundpuff_core::update_check::{newer_than, pick_android};

const RELEASE: &str = r#"{
  "tag_name": "v0.2.0",
  "assets": [
    {"name": "SoundPuff-Setup.exe", "browser_download_url": "https://github.com/x/SoundPuff-Setup.exe"},
    {"name": "soundpuff-android-arm64.apk", "browser_download_url": "https://github.com/x/soundpuff-android-arm64.apk"}
  ]
}"#;

#[test]
fn finds_the_android_apk_and_its_version() {
    let u = pick_android(&serde_json::from_str(RELEASE).unwrap()).unwrap();
    assert_eq!(u.version, "0.2.0");
    assert_eq!(u.apk_url, "https://github.com/x/soundpuff-android-arm64.apk");
}

#[test]
fn a_release_without_an_apk_is_not_offered() {
    let j: serde_json::Value = serde_json::from_str(r#"{"tag_name":"v0.3.0","assets":[]}"#).unwrap();
    assert!(pick_android(&j).is_none());
}

#[test]
fn versions_compare_by_number_not_text() {
    assert!(newer_than("0.1.10", "0.1.9"));
    assert!(newer_than("v0.2.0", "0.1.21"));
    assert!(!newer_than("0.1.21", "0.1.21"));
    assert!(!newer_than("0.1.20", "0.1.21"));
    assert!(!newer_than("garbage", "0.1.21"));
}
