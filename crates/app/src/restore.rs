//! Keeping the windows, tabs and panes between runs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use retty_config::{Geometry, SavedPane, SavedSession, SavedWindow, SessionStore};
use retty_model::SavedTabs;

use crate::Terminal;

/// A pane to restore: where it was and what it showed.
#[derive(Debug, Default)]
pub(crate) struct Restoring {
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) contents: Option<Vec<u8>>,
}

/// A window to restore.
pub(crate) struct Restore {
    pub(crate) geometry: Geometry,
    pub(crate) tabs: SavedTabs<Restoring>,
}

impl Restore {
    /// `window` with its panes' contents read from `store` when `contents`.
    pub(crate) fn read(window: SavedWindow, store: &SessionStore, contents: bool) -> Self {
        let tabs = window.tabs.map(|pane: SavedPane| Restoring {
            cwd: pane.cwd.filter(|cwd| cwd.is_dir()),
            contents: pane.contents.filter(|_| contents).and_then(|name| store.contents(&name)),
        });
        Self { geometry: window.geometry, tabs }
    }
}

/// Writes the session, the latest of overlapping saves winning.
pub(crate) struct Saver {
    store: SessionStore,
    generation: u64,
    written: Arc<Mutex<u64>>,
}

impl Saver {
    pub(crate) fn new(store: SessionStore) -> Self {
        Self { store, generation: 0, written: Arc::default() }
    }

    /// Saves `terminals`' windows, on a thread of its own when
    /// `background`.
    pub(crate) fn save<'a>(&mut self, terminals: impl IntoIterator<Item = &'a Terminal>, background: bool) {
        let mut contents = Vec::new();
        let windows = terminals.into_iter().filter_map(|terminal| terminal.saved(&mut contents)).collect();
        let session = SavedSession { windows };
        self.generation += 1;
        let (store, generation, written) = (self.store.clone(), self.generation, Arc::clone(&self.written));
        let write = move || {
            let Ok(mut written) = written.lock() else { return };
            if generation <= *written {
                return;
            }
            *written = generation;
            if let Err(error) = store.save(&session, &contents) {
                eprintln!("retty: cannot save the session in {}: {error}", store.dir().display());
            }
        };
        if background {
            std::thread::spawn(write);
        } else {
            write();
        }
    }
}

impl Terminal {
    /// The window as it is kept, adding each pane's screen and scrollback
    /// to `contents` when the settings ask; `None` once its programs ended.
    fn saved(&self, contents: &mut Vec<(String, Vec<u8>)>) -> Option<SavedWindow> {
        if self.ended {
            return None;
        }
        let keep = self.settings.tabs.restore_scrollback;
        let rows = self.settings.terminal.scrollback_lines as usize;
        let tabs = self.model.saved().map(|pane| {
            let session = self.panes.get(&pane).map(|pane| &pane.session);
            let name = session.filter(|_| keep).map(|session| {
                let name = format!("pane-{}", contents.len() + 1);
                contents.push((name.clone(), session.snapshot(rows)));
                name
            });
            SavedPane { cwd: session.and_then(retty_session::Session::current_dir), contents: name }
        });
        Some(SavedWindow { geometry: self.geometry(), tabs })
    }

    fn geometry(&self) -> Geometry {
        let scale = self.window.scale_factor();
        let size = self.window.inner_size().to_logical::<f64>(scale);
        let position = self.window.outer_position().ok().map(|position| {
            let position = position.to_logical::<i32>(scale);
            (position.x, position.y)
        });
        Geometry { position, size: (size.width, size.height), maximized: self.window.is_maximized() }
    }
}
