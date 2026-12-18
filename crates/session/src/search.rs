use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use retty_terminal::{Point, Query, SearchMatch, SearchMode};

use crate::{SessionEvent, Shared};

/// How long a search waits for output to settle before running again.
const REFRESH: Duration = Duration::from_millis(40);
/// Rows searched per hold of the terminal lock.
const CHUNK: u64 = 2048;
/// Restarts while output keeps arriving before a pass is allowed to finish
/// on stale contents.
const MAX_RESTARTS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchStatus {
    /// Nothing to report beyond the match, if any.
    Ready,
    Searching,
    NoMatch,
    /// Navigation went past the first or last match.
    NoMoreMatches,
    InvalidRegex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    /// The current match, in absolute rows.
    pub current: Option<SearchMatch>,
    /// The current match's position, counting from 1; 0 without one.
    pub index: usize,
    pub total: usize,
    pub status: SearchStatus,
}

#[derive(Default)]
pub(crate) struct Search {
    state: Mutex<State>,
    wake: Condvar,
    worker: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Default)]
struct State {
    pattern: String,
    mode: Option<SearchMode>,
    query: Option<Query>,
    active: bool,
    valid: bool,
    forwards: bool,
    busy: bool,
    stale: bool,
    suspended: bool,
    shutdown: bool,
    restarts: u32,
    /// The start of the last match reported, which a new pass reselects.
    anchor: Option<Point>,
    alternate: bool,
    matches: Vec<SearchMatch>,
    index: Option<usize>,
    queued: Vec<bool>,
    /// A pass should start.
    start: bool,
    /// When to begin a new pass after output.
    refresh: Option<Instant>,
    /// Bumped whenever a running pass becomes useless.
    generation: u64,
    outbox: Vec<SearchResult>,
}

impl Search {
    pub(crate) fn find(shared: &Arc<Shared>, pattern: &str, mode: SearchMode, forwards: bool) {
        let search = &shared.search;
        search.start_worker(shared);
        search.update(shared, |state| {
            state.configure(pattern, mode);
            if state.active && (state.busy || state.refresh.is_some()) {
                state.queued.push(forwards);
                return;
            }
            state.active = true;
            state.forwards = forwards;
            if state.valid {
                state.select(true);
            } else {
                state.begin();
            }
        });
    }

    pub(crate) fn cancel(&self) {
        let mut state = self.lock();
        state.active = false;
        state.stop();
        state.queued.clear();
        state.restarts = 0;
        state.valid = false;
        state.anchor = None;
        state.index = None;
        state.matches.clear();
    }

    pub(crate) fn set_visible(&self, shared: &Shared, visible: bool) {
        self.update(shared, |state| {
            if state.suspended != visible {
                return;
            }
            state.suspended = !visible;
            if !visible {
                state.stop();
            } else if state.active && !state.valid {
                state.begin();
            }
        });
    }

    /// The terminal changed: matches are out of date.
    pub(crate) fn invalidate(&self, shared: &Shared) {
        self.update(shared, State::invalidate);
    }

    /// Rows moved, so the anchor no longer means anything.
    pub(crate) fn resized(&self, shared: &Shared) {
        self.update(shared, |state| {
            state.anchor = None;
            state.restarts = 0;
            state.stale = false;
            state.invalidate();
        });
    }

    pub(crate) fn shutdown(&self) {
        self.lock().shutdown = true;
        self.wake.notify_all();
        let worker = self.worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn update(&self, shared: &Shared, change: impl FnOnce(&mut State)) {
        let results = {
            let mut state = self.lock();
            change(&mut state);
            std::mem::take(&mut state.outbox)
        };
        self.wake.notify_all();
        for result in results {
            shared.emit(SessionEvent::Search(result));
        }
    }

    fn start_worker(&self, shared: &Arc<Shared>) {
        let mut worker = self.worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if worker.is_none() {
            let shared = Arc::clone(shared);
            *worker = std::thread::Builder::new().name("session-search".into()).spawn(move || run(&shared)).ok();
        }
    }
}

fn run(shared: &Shared) {
    let search = &shared.search;
    loop {
        let (query, generation, results) = {
            let mut state = search.lock();
            loop {
                if state.shutdown {
                    return;
                }
                let now = Instant::now();
                if state.refresh.is_some_and(|due| due <= now) {
                    state.refresh = None;
                    state.begin();
                }
                if state.start {
                    break;
                }
                state = match state.refresh {
                    Some(due) => {
                        search.wake.wait_timeout(state, due - now).unwrap_or_else(std::sync::PoisonError::into_inner).0
                    }
                    None => search.wake.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner),
                };
            }
            state.start = false;
            (state.query.clone(), state.generation, std::mem::take(&mut state.outbox))
        };
        for result in results {
            shared.emit(SessionEvent::Search(result));
        }
        let Some(query) = query else { continue };
        let (rows, alternate) = {
            let terminal = shared.terminal();
            (terminal.search_rows(), terminal.is_alternate())
        };
        let mut matches = Vec::new();
        let mut row = rows.start;
        while row < rows.end && search.lock().generation == generation {
            let (found, next) = shared.terminal().search(&query, row..(row + CHUNK).min(rows.end));
            matches.extend(found);
            row = next.max(row + 1);
        }
        let switched = shared.terminal().is_alternate() != alternate;
        search.update(shared, |state| {
            if state.generation != generation || !state.active {
                return;
            }
            if switched {
                state.begin();
                return;
            }
            if state.alternate != alternate {
                state.alternate = alternate;
                state.anchor = None;
            }
            state.matches = matches;
            state.busy = false;
            state.valid = !state.stale;
            if !state.stale {
                state.restarts = 0;
            }
            state.select(false);
            if state.stale {
                state.stale = false;
                state.refresh = Some(Instant::now() + REFRESH);
            }
        });
    }
}

impl State {
    fn configure(&mut self, pattern: &str, mode: SearchMode) {
        if self.pattern != pattern || self.mode != Some(mode) {
            self.stop();
            self.queued.clear();
            self.valid = false;
            self.anchor = None;
            self.index = None;
            self.matches.clear();
            self.restarts = 0;
            pattern.clone_into(&mut self.pattern);
            self.mode = Some(mode);
            self.query = Query::new(pattern, mode).ok();
        }
    }

    fn stop(&mut self) {
        self.start = false;
        self.refresh = None;
        self.generation += 1;
        self.busy = false;
        self.stale = false;
    }

    fn begin(&mut self) {
        self.stop();
        self.valid = false;
        self.matches.clear();
        self.index = None;
        if self.pattern.is_empty() {
            self.report(SearchStatus::Ready);
            return;
        }
        if self.query.is_none() {
            self.report(SearchStatus::InvalidRegex);
            return;
        }
        self.busy = true;
        self.start = true;
        self.report(SearchStatus::Searching);
    }

    fn invalidate(&mut self) {
        self.valid = false;
        if !self.active || self.suspended {
            self.matches.clear();
            self.index = None;
            return;
        }
        if self.refresh.is_some() || self.stale {
            return;
        }
        if self.busy && self.restarts >= MAX_RESTARTS {
            self.stale = true;
            return;
        }
        if self.busy {
            self.restarts += 1;
        }
        self.stop();
        self.matches.clear();
        self.index = None;
        self.report(SearchStatus::Searching);
        self.refresh = Some(Instant::now() + REFRESH);
    }

    fn select(&mut self, advance: bool) {
        if self.matches.is_empty() {
            self.queued.clear();
            self.index = None;
            self.report(SearchStatus::NoMatch);
            return;
        }
        let last = self.matches.len() - 1;
        let step = |index: usize, forwards: bool| {
            if forwards { index.checked_add(1).filter(|&i| i <= last) } else { index.checked_sub(1) }
        };
        let mut status = SearchStatus::Ready;
        let mut index = match (advance, self.index, self.anchor) {
            (true, Some(index), _) => {
                if let Some(next) = step(index, self.forwards) {
                    next
                } else {
                    self.report(SearchStatus::NoMoreMatches);
                    return;
                }
            }
            (_, _, Some(anchor)) => self.matches.partition_point(|found| found.start < anchor).min(last),
            _ if self.forwards => 0,
            _ => last,
        };
        for forwards in std::mem::take(&mut self.queued) {
            match step(index, forwards) {
                Some(next) => {
                    index = next;
                    status = SearchStatus::Ready;
                }
                None => status = SearchStatus::NoMoreMatches,
            }
        }
        self.index = Some(index);
        self.report(status);
    }

    fn report(&mut self, status: SearchStatus) {
        let current = self.index.and_then(|index| self.matches.get(index)).copied();
        if let Some(current) = current {
            self.anchor = Some(current.start);
        }
        self.outbox.push(SearchResult {
            current,
            index: self.index.map_or(0, |index| index + 1),
            total: self.matches.len(),
            status,
        });
    }
}
