use soundpuff_core::queue::{Queue, Repeat};

fn q(n: u32) -> Queue<u32> {
    let mut q = Queue::default();
    q.play_queue((0..n).collect(), 0);
    q
}

#[test]
fn repeat_all_wraps_to_the_start() {
    let mut q = q(3);
    q.cycle_repeat(); // Off -> All
    assert_eq!(q.repeat(), Repeat::All);
    assert_eq!(q.next(), Some(1));
    assert_eq!(q.next(), Some(2));
    assert_eq!(q.next(), Some(0));
}

#[test]
fn repeat_off_stops_at_the_end() {
    let mut q = q(3);
    q.next();
    q.next();
    assert_eq!(q.next(), None);
    assert_eq!(q.current(), Some(&2));
}

#[test]
fn ended_with_repeat_one_plays_the_same_song() {
    let mut q = q(3);
    q.cycle_repeat();
    q.cycle_repeat();
    assert_eq!(q.repeat(), Repeat::One);
    assert_eq!(q.ended(), Some(0));
    // A tap on Next still moves on.
    assert_eq!(q.next(), Some(1));
}

#[test]
fn prev_goes_back_one_and_stops_at_the_first() {
    let mut q = q(3);
    q.next();
    assert_eq!(q.prev(), Some(0));
    assert_eq!(q.prev(), None);
}

#[test]
fn shuffle_keeps_the_playing_song_first_and_every_song_once() {
    let mut q = Queue::default();
    q.toggle_shuffle();
    q.play_queue((0..50).collect(), 7);
    assert_eq!(q.current(), Some(&7));
    let mut all: Vec<u32> = q.items().to_vec();
    all.sort();
    assert_eq!(all, (0..50).collect::<Vec<_>>());
    // Back from the second shuffled song is the one played before it.
    q.next();
    assert_eq!(q.prev(), Some(7));
}

#[test]
fn empty_queue_does_nothing() {
    let mut q: Queue<u32> = Queue::default();
    assert_eq!(q.next(), None);
    assert_eq!(q.prev(), None);
    assert_eq!(q.ended(), None);
    q.play_queue(vec![], 0);
    assert_eq!(q.current(), None);
}
