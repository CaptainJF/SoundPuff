use soundpuff::ui::art::max_side;

#[test]
fn banners_load_large_covers_at_500() {
    assert_eq!(max_side("https://i1.sndcdn.com/visuals-000123-abc-original.jpg"), 2048);
    // Covers and avatars are kept at 500 px (a small copy is made for rows): the 300 px ones
    // SoundCloud serves are compressed too hard and look grainy blown up.
    assert_eq!(max_side("https://i1.sndcdn.com/artworks-abc-large.jpg"), 500);
    assert_eq!(max_side("https://i1.sndcdn.com/avatars-abc-t300x300.jpg"), 500);
}
