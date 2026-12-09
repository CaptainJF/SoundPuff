//! Where the phone app is: a stack of screens under the bottom tabs, and the full player
//! over them. The system Back button walks it back.

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Home,
    Feed,
    Search,
    Library,
    /// A list of tracks opened from a card or a playlist (index into the app's opened lists).
    List(usize),
    User(u64),
    Settings,
}

pub struct Nav {
    stack: Vec<Screen>,
    player: bool,
}

impl Default for Nav {
    fn default() -> Self {
        Self { stack: vec![Screen::Home], player: false }
    }
}

impl Nav {
    pub fn top(&self) -> &Screen {
        self.stack.last().expect("never empty")
    }

    /// The bottom tab that's lit: the stack's root.
    pub fn root(&self) -> &Screen {
        &self.stack[0]
    }

    pub fn push(&mut self, s: Screen) {
        self.player = false;
        if self.top() != &s {
            self.stack.push(s);
        }
    }

    pub fn tab(&mut self, s: Screen) {
        self.player = false;
        self.stack = vec![s];
    }

    pub fn open_player(&mut self) {
        self.player = true;
    }

    pub fn close_player(&mut self) {
        self.player = false;
    }

    pub fn player_open(&self) -> bool {
        self.player
    }

    /// The system Back button: false when there's nowhere left (the app may close).
    pub fn back(&mut self) -> bool {
        if self.player {
            self.player = false;
        } else if self.stack.len() > 1 {
            self.stack.pop();
        } else if self.stack[0] != Screen::Home {
            self.stack = vec![Screen::Home];
        } else {
            return false;
        }
        true
    }
}
