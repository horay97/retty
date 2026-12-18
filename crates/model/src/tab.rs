use crate::tree::{Direction, Layout, Node, Placement, Space};
use crate::{PaneId, TabId};

/// A tab's panes and which of them has focus.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    id: TabId,
    title: Option<String>,
    root: Node,
    /// Every pane, most recently focused first.
    recent: Vec<PaneId>,
}

impl Tab {
    pub(crate) fn new(id: TabId, pane: PaneId) -> Self {
        Self::with_root(id, Node::Pane(pane))
    }

    pub(crate) fn with_root(id: TabId, root: Node) -> Self {
        let recent = root.panes();
        Self { id, title: None, root, recent }
    }

    pub fn id(&self) -> TabId {
        self.id
    }

    /// The name the user gave the tab.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn active(&self) -> PaneId {
        self.recent[0]
    }

    /// The panes in reading order.
    pub fn panes(&self) -> Vec<PaneId> {
        self.root.panes()
    }

    pub fn contains(&self, pane: PaneId) -> bool {
        self.recent.contains(&pane)
    }

    pub fn layout(&self, space: Space) -> Layout {
        self.root.layout(space)
    }

    pub(crate) fn rename(&mut self, title: &str) {
        let title = title.trim();
        self.title = (!title.is_empty()).then(|| title.to_owned());
    }

    /// Focuses `pane`; false when it is not in the tab or already focused.
    pub(crate) fn focus(&mut self, pane: PaneId) -> bool {
        let Some(position) = self.recent.iter().position(|&id| id == pane) else { return false };
        self.recent[..=position].rotate_right(1);
        position > 0
    }

    pub(crate) fn focus_towards(&mut self, direction: Direction, space: Space) -> bool {
        let neighbor = self.layout(space).neighbor(self.active(), direction, &self.recent);
        neighbor.is_some_and(|pane| self.focus(pane))
    }

    /// Focuses the pane `step` places on from the active one in reading
    /// order, wrapping around.
    pub(crate) fn cycle(&mut self, step: isize) -> bool {
        let panes = self.panes();
        if panes.len() < 2 {
            return false;
        }
        let index = panes.iter().position(|&pane| pane == self.active()).unwrap_or(0);
        let next = (index as isize + step).rem_euclid(panes.len() as isize) as usize;
        self.focus(panes[next])
    }

    pub(crate) fn split(&mut self, direction: Direction, new: PaneId, space: Space) -> bool {
        if !self.root.split(self.active(), direction, new, space) {
            return false;
        }
        self.recent.insert(0, new);
        true
    }

    pub(crate) fn resize(&mut self, direction: Direction, delta: u32, space: Space) -> bool {
        self.root.resize(self.active(), direction, delta, space)
    }

    pub(crate) fn drag(&mut self, border: &crate::Border, delta: i64, space: Space) -> bool {
        self.root.drag(border, delta, space)
    }

    /// Takes `pane` out, focusing the one focused before it if it had
    /// focus. Returns where it was, or `None` when it is the last pane or
    /// not in the tab.
    pub(crate) fn remove(&mut self, pane: PaneId) -> Option<Removed> {
        let before = self.root.clone();
        let placement = self.root.placement(pane)?;
        self.root.remove(pane);
        self.recent.retain(|&id| id != pane);
        Some(Removed { before, after: self.root.clone(), placement })
    }

    /// Puts a removed pane back: as it was if nothing changed since, or
    /// else beside the pane it was next to, trying the other axis when it
    /// no longer fits.
    pub(crate) fn reopen(&mut self, pane: PaneId, removed: &Removed, space: Space) -> bool {
        if self.root == removed.after {
            self.root = removed.before.clone();
        } else {
            let place = removed.placement;
            let beside = if self.contains(place.neighbor) { place.neighbor } else { self.active() };
            let direction = |axis| match (axis, place.before) {
                (crate::Axis::Horizontal, true) => Direction::Left,
                (crate::Axis::Horizontal, false) => Direction::Right,
                (crate::Axis::Vertical, true) => Direction::Up,
                (crate::Axis::Vertical, false) => Direction::Down,
            };
            let other = match place.axis {
                crate::Axis::Horizontal => crate::Axis::Vertical,
                crate::Axis::Vertical => crate::Axis::Horizontal,
            };
            if ![place.axis, other].into_iter().any(|axis| self.root.split(beside, direction(axis), pane, space)) {
                return false;
            }
        }
        self.recent.insert(0, pane);
        true
    }
}

/// What it takes to put a removed pane back.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Removed {
    before: Node,
    after: Node,
    placement: Placement,
}
