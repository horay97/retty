//! Child processes on pseudo-terminals.

mod integration;
mod process;
mod pty;
mod reaper;

use std::collections::BTreeMap;
use std::ffi::OsString;

pub use integration::apply as apply_shell_integration;
pub use process::{group_members, name as process_name, working_directory};
pub use pty::{Command, ExitStatus, Pty, WindowSize};
pub use reaper::shutdown;
pub use rustix::process::Signal;

/// Environment variables for a child process.
pub type Environment = BTreeMap<OsString, OsString>;
