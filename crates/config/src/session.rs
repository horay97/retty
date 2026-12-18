//! The windows, tabs and panes open when the app last ended, kept in the
//! user's data folder.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use retty_model::SavedTabs;
use serde::{Deserialize, Serialize};

use crate::store::write_atomically;

/// What is kept of a pane.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedPane {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// The file in the session folder holding the pane's screen and
    /// scrollback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contents: Option<String>,
}

/// Where a window was, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    /// The top left corner; Wayland does not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<(i32, i32)>,
    pub size: (f64, f64),
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub geometry: Geometry,
    #[serde(flatten)]
    pub tabs: SavedTabs<SavedPane>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedSession {
    #[serde(default)]
    pub windows: Vec<SavedWindow>,
}

/// The session folder.
#[derive(Debug, Clone)]
pub struct SessionStore {
    dir: PathBuf,
}

const FILE: &str = "session.toml";
const CONTENTS: &str = "contents";

impl SessionStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The user's data folder for the app, if their home is known.
    pub fn user() -> Option<Self> {
        let home = std::env::home_dir();
        let data = if cfg!(target_os = "macos") {
            home?.join("Library/Application Support")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
                .or_else(|| home.map(|home| home.join(".local/share")))?
        };
        Some(Self::new(data.join("retty")))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The saved session, and what was wrong with it; nothing when there
    /// is none.
    pub fn load(&self) -> (Option<SavedSession>, Option<String>) {
        let path = self.dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(session) => (Some(session), None),
                Err(error) => (None, Some(format!("{}: {}", path.display(), error.message()))),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (None, None),
            Err(error) => (None, Some(format!("{}: {error}", path.display()))),
        }
    }

    /// A pane's saved screen and scrollback.
    pub fn contents(&self, name: &str) -> Option<Vec<u8>> {
        valid_name(name).then(|| std::fs::read(self.dir.join(CONTENTS).join(name)).ok()).flatten()
    }

    /// Saves `session` and the panes' `contents`, named as the session
    /// names them, and removes contents it no longer names.
    ///
    /// # Errors
    /// When a file cannot be written.
    pub fn save(&self, session: &SavedSession, contents: &[(String, Vec<u8>)]) -> io::Result<()> {
        let folder = self.dir.join(CONTENTS);
        for (name, bytes) in contents {
            if valid_name(name) {
                write_atomically(&folder.join(name), bytes)?;
            }
        }
        let text = toml::to_string(session).map_err(io::Error::other)?;
        write_atomically(&self.dir.join(FILE), &text)?;
        let kept: HashSet<&str> = contents.iter().map(|(name, _)| name.as_str()).collect();
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries.flatten() {
                if entry.file_name().to_str().is_none_or(|name| !kept.contains(name)) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.')
        && !name.starts_with('.')
}
