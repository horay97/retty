//! The application model: windows, tabs and split panes, focus, closing
//! with undo and the prefix key. It knows nothing of sessions, windows or
//! drawing; changes say what the app has to do through [`Effect`]s.

mod action;
mod chord;
mod prefix;
mod saved;
mod tab;
mod tree;
mod window;

use std::sync::atomic::{AtomicU64, Ordering};

pub use action::Action;
pub use chord::{Chord, ChordKey, NamedKey};
pub use prefix::{Key, Mode, Outcome, PREFIX_TIMEOUT, Prefix};
pub use saved::{Restored, SavedNode, SavedTab, SavedTabs};
pub use tab::Tab;
pub use tree::{Axis, BORDER, Border, Direction, Layout, Node, Rect, Space, Split};
pub use window::{Effect, Window};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A pane, unique for the life of the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PaneId(u64);

/// A tab, unique for the life of the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabId(u64);

impl PaneId {
    pub(crate) fn next() -> Self {
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl TabId {
    pub(crate) fn next() -> Self {
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}
