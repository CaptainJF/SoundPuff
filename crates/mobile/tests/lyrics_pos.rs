use soundpuff::ui::lyric_scroll_target;
use soundpuff_core::lyrics::parse_lrc;

#[test]
fn the_sung_line_follows_the_position() {
    let lines = parse_lrc("[00:01.00]one\n[00:05.00]two\n[00:10.00]three\n");
    assert_eq!(lyric_scroll_target(&lines, 0.5), None);
    assert_eq!(lyric_scroll_target(&lines, 1.2).map(|i| lines[i].text.as_str()), Some("one"));
    assert_eq!(lyric_scroll_target(&lines, 6.0).map(|i| lines[i].text.as_str()), Some("two"));
    assert_eq!(lyric_scroll_target(&lines, 99.0).map(|i| lines[i].text.as_str()), Some("three"));
}
