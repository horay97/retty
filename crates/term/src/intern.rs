use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use crate::cell::Color;

/// Values shared by many cells, stored once and referred to by index.
/// Unreferenced entries are reclaimed by [`Interner::collect`].
#[derive(Debug, Clone)]
pub(crate) struct Interner<T: Clone + Eq + Hash> {
    values: Vec<Option<T>>,
    index: HashMap<T, u32>,
    free: Vec<u32>,
    limit: usize,
    collect_at: usize,
}

impl<T: Clone + Eq + Hash> Interner<T> {
    pub(crate) fn new(limit: usize) -> Self {
        Self { values: Vec::new(), index: HashMap::new(), free: Vec::new(), limit, collect_at: 1024.min(limit) }
    }

    pub(crate) fn get(&self, id: u32) -> Option<&T> {
        self.values.get(id as usize)?.as_ref()
    }

    /// Interns `value`; `None` when the table is full.
    pub(crate) fn intern(&mut self, value: T) -> Option<u32> {
        if let Some(&id) = self.index.get(&value) {
            return Some(id);
        }
        let id = if let Some(id) = self.free.pop() {
            self.values[id as usize] = Some(value.clone());
            id
        } else {
            if self.values.len() >= self.limit {
                return None;
            }
            self.values.push(Some(value.clone()));
            (self.values.len() - 1) as u32
        };
        self.index.insert(value, id);
        Some(id)
    }

    pub(crate) fn wants_collection(&self) -> bool {
        self.index.len() >= self.collect_at
    }

    /// Keeps the entries `mark` reports in use and frees the rest.
    pub(crate) fn collect(&mut self, mark: impl FnOnce(&mut dyn FnMut(u32))) {
        let mut live = vec![false; self.values.len()];
        mark(&mut |id| {
            if let Some(slot) = live.get_mut(id as usize) {
                *slot = true;
            }
        });
        for (id, value) in self.values.iter_mut().enumerate() {
            if !live[id]
                && let Some(value) = value.take()
            {
                self.index.remove(&value);
                self.free.push(id as u32);
            }
        }
        self.collect_at = (self.index.len() * 2).clamp(1024.min(self.limit), self.limit);
    }
}

/// An OSC 8 hyperlink.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hyperlink {
    pub uri: Arc<str>,
    pub id: Option<Arc<str>>,
}

/// The rarely used per-cell properties that do not fit in [`crate::Cell`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Extra {
    pub underline_color: Option<Color>,
    pub link: Option<Hyperlink>,
}
