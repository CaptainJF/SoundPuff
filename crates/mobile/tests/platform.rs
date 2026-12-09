use soundpuff::platform::{MediaAction, Settings};
use soundpuff_core::i18n::Lang;

#[test]
fn media_codes_from_java_map_to_actions() {
    assert_eq!(MediaAction::from_code(0, 0), Some(MediaAction::Play));
    assert_eq!(MediaAction::from_code(1, 0), Some(MediaAction::Pause));
    assert_eq!(MediaAction::from_code(2, 0), Some(MediaAction::Toggle));
    assert_eq!(MediaAction::from_code(3, 0), Some(MediaAction::Next));
    assert_eq!(MediaAction::from_code(4, 0), Some(MediaAction::Prev));
    assert_eq!(MediaAction::from_code(5, 61_500), Some(MediaAction::Seek(61_500)));
    assert_eq!(MediaAction::from_code(5, -3), Some(MediaAction::Seek(0)));
    assert_eq!(MediaAction::from_code(6, 0), Some(MediaAction::FocusLost));
    assert_eq!(MediaAction::from_code(7, 0), Some(MediaAction::FocusBack));
    assert_eq!(MediaAction::from_code(99, 0), None);
}

#[test]
fn settings_survive_a_round_trip_and_bad_files() {
    let s = Settings { theme: 4, lang: Lang::Ko };
    assert_eq!(Settings::parse(&s.to_text()), s);
    let fallback = Settings::parse("theme=banana\nnonsense\n");
    assert_eq!(fallback.theme, soundpuff_core::themes::PUFF);
    assert_eq!(fallback.lang, Lang::System);
}
