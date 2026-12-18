use std::time::{Duration, Instant};

use crate::{Action, Direction};

/// How long the prefix waits for the next key.
pub const PREFIX_TIMEOUT: Duration = Duration::from_millis(1500);

/// A key press as the prefix sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A key that types this character.
    Char(char),
    Arrow(Direction),
    /// A modifier on its own, which leaves the state as it is.
    Modifier,
    Other,
}

/// What to do with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Not the prefix's: the terminal gets it.
    Pass,
    /// The prefix took it.
    Taken,
    Run(Action),
    /// Select the tab with this index.
    SelectTab(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    /// The prefix was typed and waits for its binding.
    Waiting,
    /// The arrows resize the pane until another key is pressed.
    Resizing,
}

/// The prefix key: typed first, the next key runs a binding.
/// After the prefix, the arrows focus the pane that way, 1 to 9 select a
/// tab, and the prefix again goes back to the last tab.
#[derive(Debug, Clone)]
pub struct Prefix {
    key: char,
    bindings: Vec<(char, Action)>,
    state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Waiting { until: Instant },
    Resizing,
}

impl Prefix {
    pub fn new(key: char, bindings: impl IntoIterator<Item = (char, Action)>) -> Self {
        Self { key, bindings: bindings.into_iter().collect(), state: State::Normal }
    }

    pub fn key(&self) -> char {
        self.key
    }

    pub fn mode(&self, now: Instant) -> Mode {
        match self.state {
            State::Waiting { until } if now < until => Mode::Waiting,
            State::Resizing => Mode::Resizing,
            _ => Mode::Normal,
        }
    }

    /// When waiting for a binding stops, for the app to redraw.
    pub fn deadline(&self) -> Option<Instant> {
        match self.state {
            State::Waiting { until } => Some(until),
            _ => None,
        }
    }

    pub fn begin_resize(&mut self) {
        self.state = State::Resizing;
    }

    pub fn cancel(&mut self) {
        self.state = State::Normal;
    }

    pub fn press(&mut self, key: Key, now: Instant) -> Outcome {
        match self.mode(now) {
            Mode::Normal => {
                self.state = State::Normal;
                if key == Key::Char(self.key) {
                    self.state = State::Waiting { until: now + PREFIX_TIMEOUT };
                    return Outcome::Taken;
                }
                Outcome::Pass
            }
            Mode::Resizing => match key {
                Key::Arrow(direction) => Outcome::Run(Action::resize(direction)),
                Key::Modifier => Outcome::Taken,
                _ => {
                    self.state = State::Normal;
                    Outcome::Taken
                }
            },
            Mode::Waiting => {
                if key == Key::Modifier {
                    return Outcome::Taken;
                }
                self.state = State::Normal;
                match key {
                    Key::Arrow(direction) => Outcome::Run(Action::focus(direction)),
                    Key::Char(digit @ '1'..='9') => Outcome::SelectTab(digit as usize - '1' as usize),
                    Key::Char(char) if char == self.key => Outcome::Run(Action::LastTab),
                    Key::Char(char) => match self.bindings.iter().find(|(key, _)| *key == char) {
                        Some((_, Action::ResizeMode)) => {
                            self.state = State::Resizing;
                            Outcome::Taken
                        }
                        Some((_, action)) => Outcome::Run(*action),
                        None => Outcome::Taken,
                    },
                    _ => Outcome::Taken,
                }
            }
        }
    }
}
