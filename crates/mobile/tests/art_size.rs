use soundpuff::ui::art::max_side;

#[test]
fn banners_load_large_covers_small() {
    assert_eq!(max_side("https://i1.sndcdn.com/visuals-000123-abc-original.jpg"), 2048);
    assert_eq!(max_side("https://i1.sndcdn.com/artworks-abc-large.jpg"), 300);
    assert_eq!(max_side("https://i1.sndcdn.com/avatars-abc-t300x300.jpg"), 300);
}
