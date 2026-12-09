//! The play queue: what plays next, shuffle and repeat. Same rules as the desktop's
//! (shuffle reorders the list with the chosen song first; Previous steps back one).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug)]
pub struct Queue<T> {
    items: Vec<T>,
    current: Option<usize>,
    shuffle: bool,
    repeat: Repeat,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { items: Vec::new(), current: None, shuffle: false, repeat: Repeat::Off }
    }
}

impl<T: Clone> Queue<T> {
    /// A new queue starting at `start` (with shuffle on: that song first, the rest mixed).
    pub fn play_queue(&mut self, mut items: Vec<T>, start: usize) {
        if items.is_empty() {
            *self = Self { shuffle: self.shuffle, repeat: self.repeat, ..Self::default() };
            return;
        }
        let start = start.min(items.len() - 1);
        if self.shuffle {
            let first = items.remove(start);
            shuffle(&mut items);
            items.insert(0, first);
            self.current = Some(0);
        } else {
            self.current = Some(start);
        }
        self.items = items;
    }

    /// The same queue with fuller copies of its items (same order, same place).
    pub fn refill(&mut self, items: Vec<T>) {
        if items.len() == self.items.len() {
            self.items = items;
        }
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&T> {
        self.current.and_then(|i| self.items.get(i))
    }

    /// Jumps to `i` in the queue (a tap on a queue row).
    pub fn jump(&mut self, i: usize) -> Option<T> {
        (i < self.items.len()).then(|| {
            self.current = Some(i);
            self.items[i].clone()
        })
    }

    /// Next (the button): wraps to the start only with Repeat All.
    pub fn next(&mut self) -> Option<T> {
        let i = self.current?;
        if i + 1 < self.items.len() {
            self.jump(i + 1)
        } else if self.repeat == Repeat::All {
            self.jump(0)
        } else {
            None
        }
    }

    /// What `ended` would play next, without moving (None for repeat-one or at the end).
    pub fn upcoming(&self) -> Option<&T> {
        let i = self.current?;
        match self.repeat {
            Repeat::One => None,
            _ if i + 1 < self.items.len() => self.items.get(i + 1),
            Repeat::All => self.items.first(),
            Repeat::Off => None,
        }
    }

    pub fn prev(&mut self) -> Option<T> {
        let i = self.current?;
        if i == 0 { None } else { self.jump(i - 1) }
    }

    /// What plays when the current song ends by itself.
    pub fn ended(&mut self) -> Option<T> {
        if self.repeat == Repeat::One {
            return self.current().cloned();
        }
        self.next()
    }

    /// "Play next": right after the playing song (or the whole queue, if nothing is queued).
    pub fn play_next(&mut self, item: T) {
        match self.current {
            Some(i) => self.items.insert(i + 1, item),
            None => self.play_queue(vec![item], 0),
        }
    }

    /// "Add to queue": at the end (or the whole queue, if nothing is queued).
    pub fn add(&mut self, item: T) {
        match self.current {
            Some(_) => self.items.push(item),
            None => self.play_queue(vec![item], 0),
        }
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Turning shuffle on mixes what's after the playing song.
    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            if let Some(i) = self.current {
                shuffle(&mut self.items[i + 1..]);
            }
        }
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    /// Off → All → One → Off, like the desktop button.
    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }
}

fn shuffle<T>(v: &mut [T]) {
    let mut s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9e3779b9, |d| d.as_nanos() as u64) | 1;
    for i in (1..v.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        v.swap(i, (s % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_next_and_add() {
        let mut q = Queue::default();
        q.play_queue(vec![1, 2, 3], 0);
        q.play_next(9);
        q.add(7);
        assert_eq!(q.items(), &[1, 9, 2, 3, 7]);
        assert_eq!(q.next(), Some(9));
        let mut e: Queue<i32> = Queue::default();
        e.add(5);
        assert_eq!((e.items(), e.index()), (&[5][..], Some(0)));
    }
}
