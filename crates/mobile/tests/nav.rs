use soundpuff::ui::nav::{Nav, Screen};

#[test]
fn starts_on_home_and_back_there_closes_the_app() {
    let mut n = Nav::default();
    assert_eq!(n.top(), &Screen::Home);
    assert!(!n.back());
}

#[test]
fn a_tab_replaces_the_stack() {
    let mut n = Nav::default();
    n.push(Screen::List(5));
    n.tab(Screen::Search);
    assert_eq!(n.top(), &Screen::Search);
    // Back from a tab's root goes home, then closes.
    assert!(n.back());
    assert_eq!(n.top(), &Screen::Home);
    assert!(!n.back());
}

#[test]
fn back_closes_the_player_first() {
    let mut n = Nav::default();
    n.push(Screen::User(9));
    n.open_player();
    assert!(n.player_open());
    assert!(n.back());
    assert!(!n.player_open());
    assert_eq!(n.top(), &Screen::User(9));
    assert!(n.back());
    assert_eq!(n.top(), &Screen::Home);
}

#[test]
fn the_same_tab_again_returns_to_its_root() {
    let mut n = Nav::default();
    n.tab(Screen::Library);
    n.push(Screen::List(1));
    n.tab(Screen::Library);
    assert_eq!(n.top(), &Screen::Library);
}

#[test]
fn feed_is_a_tab_of_its_own() {
    let mut n = Nav::default();
    n.tab(Screen::Feed);
    assert_eq!(n.root(), &Screen::Feed);
    assert!(n.back());
    assert_eq!(n.top(), &Screen::Home);
}

