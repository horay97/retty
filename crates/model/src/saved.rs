//! Tabs and their split panes as they are kept between runs, with what the
//! app keeps of each pane.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tab::Tab;
use crate::tree::{Axis, Node, Split};
use crate::window::{Effect, Window};
use crate::{PaneId, TabId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SavedNode<T> {
    Pane(T),
    Split { axis: Axis, children: Vec<SavedNode<T>>, weights: Vec<f64> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTab<T> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The focused pane, in reading order.
    #[serde(default)]
    pub active: usize,
    pub root: SavedNode<T>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTabs<T> {
    #[serde(default)]
    pub active: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<usize>,
    pub tabs: Vec<SavedTab<T>>,
}

/// A window made from saved tabs.
#[derive(Debug)]
pub struct Restored<T> {
    pub window: Window,
    /// Each new pane and the saved pane it stands for.
    pub panes: Vec<(PaneId, T)>,
    pub effects: Vec<Effect>,
}

impl<T> SavedNode<T> {
    fn map<U>(self, f: &mut impl FnMut(T) -> U) -> SavedNode<U> {
        match self {
            Self::Pane(pane) => SavedNode::Pane(f(pane)),
            Self::Split { axis, children, weights } => {
                SavedNode::Split { axis, children: children.into_iter().map(|child| child.map(f)).collect(), weights }
            }
        }
    }

    /// Whether every split has two or more children with a positive,
    /// finite weight each.
    fn valid(&self) -> bool {
        match self {
            Self::Pane(_) => true,
            Self::Split { children, weights, .. } => {
                children.len() >= 2
                    && weights.len() == children.len()
                    && weights.iter().all(|weight| weight.is_finite() && *weight > 0.0)
                    && children.iter().all(Self::valid)
            }
        }
    }
}

impl SavedNode<PaneId> {
    fn of(node: &Node) -> Self {
        match node {
            Node::Pane(pane) => Self::Pane(*pane),
            Node::Split(split) => Self::Split {
                axis: split.axis,
                children: split.children.iter().map(Self::of).collect(),
                weights: split.weights.clone(),
            },
        }
    }

    fn node(self) -> Node {
        match self {
            Self::Pane(pane) => Node::Pane(pane),
            Self::Split { axis, children, weights } => {
                Node::Split(Split { axis, children: children.into_iter().map(Self::node).collect(), weights })
            }
        }
    }
}

impl<T> SavedTabs<T> {
    /// Applies `f` to every pane, in reading order tab by tab.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> SavedTabs<U> {
        SavedTabs {
            active: self.active,
            previous: self.previous,
            tabs: self
                .tabs
                .into_iter()
                .map(|tab| SavedTab { title: tab.title, active: tab.active, root: tab.root.map(&mut f) })
                .collect(),
        }
    }
}

impl Window {
    /// The open tabs and their layouts; closed ones waiting for undo are left
    /// out.
    pub fn saved(&self) -> SavedTabs<PaneId> {
        let tabs = self
            .tabs()
            .iter()
            .map(|tab| SavedTab {
                title: tab.title().map(str::to_owned),
                active: tab.panes().iter().position(|&pane| pane == tab.active()).unwrap_or(0),
                root: SavedNode::of(tab.root()),
            })
            .collect();
        SavedTabs { active: self.active_index(), previous: self.previous_index(), tabs }
    }

    /// A window with `saved`'s tabs, each pane new. Tabs whose layout does
    /// not hold together are left out; `None` when none is left.
    pub fn restore<T>(saved: SavedTabs<T>, keep: Duration) -> Option<Restored<T>> {
        let mut panes = Vec::new();
        let mut tabs = Vec::new();
        let (mut active, mut previous) = (0, None);
        for (index, tab) in saved.tabs.into_iter().enumerate() {
            if !tab.root.valid() {
                continue;
            }
            if index == saved.active {
                active = tabs.len();
            }
            if Some(index) == saved.previous {
                previous = Some(tabs.len());
            }
            let root = tab.root.map(&mut |pane| {
                let id = PaneId::next();
                panes.push((id, pane));
                id
            });
            let mut restored = Tab::with_root(TabId::next(), root.node());
            if let Some(title) = &tab.title {
                restored.rename(title);
            }
            if let Some(&pane) = restored.panes().get(tab.active) {
                restored.focus(pane);
            }
            tabs.push(restored);
        }
        if tabs.is_empty() {
            return None;
        }
        let effects = panes.iter().map(|&(pane, _)| Effect::Spawn { pane, from: None }).collect();
        Some(Restored { window: Self::with_tabs(tabs, active, previous, keep), panes, effects })
    }
}
