use soundpuff_core::api::RenewMemo;
use std::time::{Duration, Instant};

#[test]
fn a_token_that_just_failed_to_renew_is_not_tried_again() {
    let mut m = RenewMemo::default();
    let now = Instant::now();
    assert!(!m.recent("old", now));
    m.note("old", now);
    assert!(m.recent("old", now + Duration::from_secs(30)));
}

#[test]
fn another_token_or_a_minute_later_is_tried() {
    let mut m = RenewMemo::default();
    let now = Instant::now();
    m.note("old", now);
    assert!(!m.recent("new", now));
    assert!(!m.recent("old", now + Duration::from_secs(61)));
}
