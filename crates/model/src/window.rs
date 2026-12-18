use std::time::{Duration, Instant};

use crate::tab::{Removed, Tab};
use crate::tree::{Border, Direction, Space};
use crate::{PaneId, TabId};

/// What the app has to do after a change to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Start a session for a new pane, in `from`'s directory if given.
    Spawn { pane: PaneId, from: Option<PaneId> },
    /// End the pane's session: it is gone for good.
    Release(PaneId),
    /// The last tab closed, so the window should.
    CloseWindow,
}

/// A tab or pane closed recently enough to be reopened.
#[derive(Debug, Clone)]
enum Closed {
    Pane { tab: TabId, pane: PaneId, removed: Removed, until: Instant },
    Tab { tab: Tab, index: usize, until: Instant },
}

impl Closed {
    fn until(&self) -> Instant {
        match self {
            Self::Pane { until, .. } | Self::Tab { until, .. } => *until,
        }
    }
}

/// A window's tabs, and the tabs and panes closed in it that can still be
/// reopened.
#[derive(Debug, Clone)]
pub struct Window {
    tabs: Vec<Tab>,
    active: usize,
    previous: Option<TabId>,
    closed: Vec<Closed>,
    keep: Duration,
}

impl Window {
    /// A window with one tab and one pane. Closed tabs and panes can be
    /// reopened for `keep`; zero ends them at once.
    pub fn new(keep: Duration) -> (Self, Vec<Effect>) {
        let pane = PaneId::next();
        let window =
            Self { tabs: vec![Tab::new(TabId::next(), pane)], active: 0, previous: None, closed: Vec::new(), keep };
        (window, vec![Effect::Spawn { pane, from: None }])
    }

    pub(crate) fn with_tabs(tabs: Vec<Tab>, active: usize, previous: Option<usize>, keep: Duration) -> Self {
        let previous = previous.filter(|&index| index != active).map(|index| tabs[index].id());
        Self { tabs, active, previous, closed: Vec::new(), keep }
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    /// The tab selected before the active one, while it is open.
    pub fn previous_index(&self) -> Option<usize> {
        self.tabs.iter().position(|tab| Some(tab.id()) == self.previous)
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_pane(&self) -> PaneId {
        self.active_tab().active()
    }

    pub fn tab_of(&self, pane: PaneId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.contains(pane))
    }

    /// Every pane with a session: in a tab, or closed and waiting.
    pub fn sessions(&self) -> Vec<PaneId> {
        let mut panes: Vec<PaneId> = self.tabs.iter().flat_map(Tab::panes).collect();
        for closed in &self.closed {
            match closed {
                Closed::Pane { pane, .. } => panes.push(*pane),
                Closed::Tab { tab, .. } => panes.extend(tab.panes()),
            }
        }
        panes
    }

    pub fn is_closed(&self, pane: PaneId) -> bool {
        self.tab_of(pane).is_none() && self.sessions().contains(&pane)
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// When the oldest closed tab or pane can no longer be reopened.
    pub fn next_expiry(&self) -> Option<Instant> {
        self.closed.iter().map(Closed::until).min()
    }

    pub fn new_tab(&mut self) -> Vec<Effect> {
        let from = self.active_pane();
        let pane = PaneId::next();
        self.tabs.push(Tab::new(TabId::next(), pane));
        self.select(self.tabs.len() - 1);
        vec![Effect::Spawn { pane, from: Some(from) }]
    }

    /// Moves a tab to the position occupied by another, keeping focus
    /// and the previous tab with their sessions.
    pub fn move_tab(&mut self, tab: TabId, target: TabId) -> bool {
        let index = |id| self.tabs.iter().position(|tab| tab.id() == id);
        let (Some(from), Some(to)) = (index(tab), index(target)) else { return false };
        if from == to {
            return false;
        }
        let moved = self.tabs.remove(from);
        self.tabs.insert(to, moved);
        if self.active == from {
            self.active = to;
        } else if (from..=to).contains(&self.active) {
            self.active -= 1;
        } else if (to..=from).contains(&self.active) {
            self.active += 1;
        }
        true
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() || index == self.active {
            return false;
        }
        self.previous = Some(self.active_tab().id());
        self.active = index;
        true
    }

    pub fn next_tab(&mut self) -> bool {
        self.select((self.active + 1) % self.tabs.len())
    }

    pub fn previous_tab(&mut self) -> bool {
        self.select((self.active + self.tabs.len() - 1) % self.tabs.len())
    }

    /// Goes back to the tab selected before this one.
    pub fn last_tab(&mut self) -> bool {
        self.previous_index().is_some_and(|index| self.select(index))
    }

    /// Names the active tab; a blank name goes back to the automatic one.
    pub fn rename(&mut self, title: &str) {
        self.tabs[self.active].rename(title);
    }

    /// Focuses `pane`, selecting its tab.
    pub fn focus(&mut self, pane: PaneId) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.contains(pane)) else { return false };
        let selected = self.select(index);
        self.tabs[index].focus(pane) || selected
    }

    pub fn focus_towards(&mut self, direction: Direction, space: Space) -> bool {
        self.tabs[self.active].focus_towards(direction, space)
    }

    pub fn cycle(&mut self, step: isize) -> bool {
        self.tabs[self.active].cycle(step)
    }

    /// Splits the active pane, putting a new one towards `direction`.
    pub fn split(&mut self, direction: Direction, space: Space) -> Vec<Effect> {
        let from = self.active_pane();
        let pane = PaneId::next();
        if self.tabs[self.active].split(direction, pane, space) {
            vec![Effect::Spawn { pane, from: Some(from) }]
        } else {
            Vec::new()
        }
    }

    pub fn resize(&mut self, direction: Direction, delta: u32, space: Space) -> bool {
        self.tabs[self.active].resize(direction, delta, space)
    }

    pub fn drag(&mut self, border: &Border, delta: i64, space: Space) -> bool {
        self.tabs[self.active].drag(border, delta, space)
    }

    /// Closes `pane`, or its tab when it is the tab's only pane. It can be
    /// reopened until `now` plus the keep time.
    pub fn close_pane(&mut self, pane: PaneId, now: Instant) -> Vec<Effect> {
        let Some(index) = self.tabs.iter().position(|tab| tab.contains(pane)) else { return Vec::new() };
        let tab = &mut self.tabs[index];
        let Some(removed) = tab.remove(pane) else { return self.close_tab(index, now) };
        if self.keep.is_zero() {
            return vec![Effect::Release(pane)];
        }
        self.closed.push(Closed::Pane { tab: tab.id(), pane, removed, until: now + self.keep });
        Vec::new()
    }

    /// Closes the tab at `index`; closing the last tab closes the window.
    pub fn close_tab(&mut self, index: usize, now: Instant) -> Vec<Effect> {
        if index >= self.tabs.len() {
            return Vec::new();
        }
        if self.tabs.len() == 1 {
            return vec![Effect::CloseWindow];
        }
        let tab = self.take_tab(index);
        if self.keep.is_zero() {
            let mut effects: Vec<Effect> = tab.panes().into_iter().map(Effect::Release).collect();
            effects.extend(self.release_closed_panes_of(tab.id()));
            return effects;
        }
        self.closed.push(Closed::Tab { tab, index, until: now + self.keep });
        Vec::new()
    }

    pub fn close_active_tab(&mut self, now: Instant) -> Vec<Effect> {
        self.close_tab(self.active, now)
    }

    /// Reopens the most recently closed tab or pane that still fits, and
    /// focuses it.
    pub fn reopen(&mut self, space: Space) -> bool {
        for position in (0..self.closed.len()).rev() {
            let reopened = match &self.closed[position] {
                Closed::Pane { tab, pane, removed, .. } => {
                    let (tab, pane) = (*tab, *pane);
                    match self.tabs.iter().position(|open| open.id() == tab) {
                        Some(index) if self.tabs[index].reopen(pane, removed, space) => {
                            self.select(index);
                            true
                        }
                        _ => false,
                    }
                }
                Closed::Tab { .. } => true,
            };
            if !reopened {
                continue;
            }
            if let Closed::Tab { tab, index, .. } = self.closed.remove(position) {
                let index = index.min(self.tabs.len());
                self.tabs.insert(index, tab);
                if index <= self.active {
                    self.active += 1;
                }
                self.select(index);
            }
            return true;
        }
        false
    }

    /// Ends the closed tabs and panes that have waited past `now`.
    pub fn expire(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        while let Some(position) = self.closed.iter().position(|closed| closed.until() <= now) {
            match self.closed.remove(position) {
                Closed::Pane { pane, .. } => effects.push(Effect::Release(pane)),
                Closed::Tab { tab, index, .. } => {
                    effects.extend(tab.panes().into_iter().map(Effect::Release));
                    self.orphan(&tab, index);
                }
            }
        }
        effects
    }

    /// Changes how long closed tabs and panes wait; zero ends those
    /// waiting now.
    pub fn set_keep(&mut self, keep: Duration) -> Vec<Effect> {
        self.keep = keep;
        if !keep.is_zero() {
            return Vec::new();
        }
        let sessions: Vec<PaneId> = self
            .closed
            .drain(..)
            .flat_map(|closed| match closed {
                Closed::Pane { pane, .. } => vec![pane],
                Closed::Tab { tab, .. } => tab.panes(),
            })
            .collect();
        sessions.into_iter().map(Effect::Release).collect()
    }

    /// Takes out a pane whose session ended. It is not kept to reopen.
    pub fn exited(&mut self, pane: PaneId) -> Vec<Effect> {
        if let Some(index) = self.tabs.iter().position(|tab| tab.contains(pane)) {
            if self.tabs[index].remove(pane).is_some() {
                return Vec::new();
            }
            if self.tabs.len() == 1 {
                return vec![Effect::CloseWindow];
            }
            let tab = self.take_tab(index);
            self.orphan(&tab, index);
            return Vec::new();
        }
        let Some(position) = self.closed.iter().position(|closed| match closed {
            Closed::Pane { pane: closed, .. } => *closed == pane,
            Closed::Tab { tab, .. } => tab.contains(pane),
        }) else {
            return Vec::new();
        };
        if let Closed::Tab { tab, .. } = &mut self.closed[position]
            && tab.remove(pane).is_some()
        {
            return Vec::new();
        }
        if let Closed::Tab { tab, index, .. } = self.closed.remove(position) {
            self.orphan(&tab, index);
        }
        Vec::new()
    }

    fn take_tab(&mut self, index: usize) -> Tab {
        let tab = self.tabs.remove(index);
        if self.previous == Some(tab.id()) {
            self.previous = None;
        }
        if index < self.active || self.active == self.tabs.len() {
            self.active -= 1;
        }
        tab
    }

    /// A tab left for good while some of its closed panes wait: the newest
    /// of them takes its place, so reopening it brings the tab back.
    fn orphan(&mut self, tab: &Tab, index: usize) {
        let newest =
            self.closed.iter().rposition(|closed| matches!(closed, Closed::Pane { tab: of, .. } if *of == tab.id()));
        if let Some(position) = newest
            && let Closed::Pane { pane, until, .. } = self.closed[position]
        {
            let mut heir = Tab::new(tab.id(), pane);
            heir.rename(tab.title().unwrap_or_default());
            self.closed[position] = Closed::Tab { tab: heir, index, until };
        }
    }

    fn release_closed_panes_of(&mut self, tab: TabId) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.closed.retain(|closed| match closed {
            Closed::Pane { tab: of, pane, .. } if *of == tab => {
                effects.push(Effect::Release(*pane));
                false
            }
            _ => true,
        });
        effects
    }
}
