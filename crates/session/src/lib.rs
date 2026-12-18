//! A terminal session: a child process on a pseudo-terminal, read on its own
//! I/O thread into a [`Terminal`] the UI thread renders from.

mod host;
mod io;
mod search;

use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use log::warn;
use retty_pty::{Pty, WindowSize};
use retty_terminal::{Clipboard, ClipboardPolicy, Notification, SnapshotError, Terminal};

pub use retty_pty::{Command, ExitStatus};
pub use search::{SearchResult, SearchStatus};

/// The size and scrollback of a new session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub lines: usize,
    pub columns: usize,
    pub history: usize,
    /// The cell size in pixels.
    pub cell: (u32, u32),
}

impl Default for Options {
    fn default() -> Self {
        Self { lines: 24, columns: 80, history: 10_000, cell: (0, 0) }
    }
}

/// What a session tells the UI. Delivered on the session's threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The terminal changed. Sent once until [`Session::take_output`].
    Output,
    /// The program wrote output for the first time since
    /// [`Session::rearm_activity`].
    Activity,
    Bell,
    Title(String),
    /// OSC 7 named a directory on this host.
    WorkingDirectory(PathBuf),
    Progress {
        state: u8,
        percent: Option<u8>,
    },
    Notification(Notification),
    /// A command marked by OSC 133 finished.
    CommandCompleted {
        command: String,
        exit_code: Option<u8>,
        elapsed: Duration,
    },
    ResizeRequest {
        rows: u16,
        columns: u16,
    },
    ScreenSwitched {
        alternate: bool,
    },
    Search(SearchResult),
    Exited(ExitStatus),
}

type Events = dyn Fn(SessionEvent) + Send + Sync;

pub(crate) struct Shared {
    terminal: Mutex<Terminal>,
    host: Mutex<host::Host>,
    events: Box<Events>,
    search: search::Search,
    output: AtomicBool,
    stop: AtomicBool,
}

impl Shared {
    fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.terminal.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn host(&self) -> MutexGuard<'_, host::Host> {
        self.host.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn emit(&self, event: SessionEvent) {
        (self.events)(event);
    }

    fn output(&self) {
        if !self.output.swap(true, Ordering::AcqRel) {
            self.emit(SessionEvent::Output);
        }
    }
}

/// A terminal and, once [`Session::run`] succeeds, the process it shows.
/// Dropping it hangs the process up.
pub struct Session {
    shared: Arc<Shared>,
    pty: Option<Arc<Pty>>,
    io: Option<(JoinHandle<()>, UnixStream)>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("pid", &self.pid()).finish_non_exhaustive()
    }
}

impl Session {
    /// `events` runs on the session's threads; it must not block on the
    /// session.
    pub fn new(
        options: Options,
        clipboard: Box<dyn Clipboard + Send>,
        events: impl Fn(SessionEvent) + Send + Sync + 'static,
    ) -> Self {
        let mut terminal = Terminal::new(options.lines, options.columns, options.history);
        terminal.set_cell_pixels(options.cell.0, options.cell.1);
        let shared = Arc::new(Shared {
            terminal: Mutex::new(terminal),
            host: Mutex::new(host::Host::new(clipboard)),
            events: Box::new(events),
            search: search::Search::default(),
            output: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        Self { shared, pty: None, io: None }
    }

    /// Starts `command` unless a process already started. On failure the
    /// terminal shows why.
    pub fn run(&mut self, command: &Command) -> bool {
        if self.pty.is_some() {
            return true;
        }
        let started = UnixStream::pair().and_then(|(reader, writer)| {
            reader.set_nonblocking(true)?;
            writer.set_nonblocking(true)?;
            let exited = writer.try_clone()?;
            let size = window_size(&self.shared.terminal());
            let pty = Pty::spawn(command, size, move |_| {
                let _ = (&exited).write(&[0]);
            })?;
            let io = io::spawn(Arc::clone(&self.shared), Arc::clone(&pty), reader)?;
            Ok((pty, io, writer))
        });
        match started {
            Ok((pty, io, writer)) => {
                self.pty = Some(pty);
                self.io = Some((io, writer));
                true
            }
            Err(error) => {
                self.report_startup_error(&command.program.to_string_lossy(), &error.to_string());
                false
            }
        }
    }

    /// Shows that `program` could not start, as [`Session::run`] does.
    pub fn report_startup_error(&self, program: &str, error: &str) {
        warn!("Unable to start terminal shell {program:?} - {error}");
        let message = format!("\r\n\x1b[1;91mUnable to start {program}\x1b[0m\r\n{error}\r\n");
        self.shared.terminal().advance(message.as_bytes());
        self.shared.output();
    }

    /// The terminal, locked against the I/O thread: hold it briefly.
    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.shared.terminal()
    }

    /// Whether the terminal changed since the last call, re-arming
    /// [`SessionEvent::Output`].
    pub fn take_output(&self) -> bool {
        self.shared.output.swap(false, Ordering::AcqRel)
    }

    pub fn pid(&self) -> Option<u32> {
        self.pty.as_ref().map(|pty| pty.pid())
    }

    pub fn exit_status(&self) -> Option<ExitStatus> {
        self.pty.as_ref().and_then(|pty| pty.status())
    }

    /// Sends `bytes` to the program, as typed input.
    pub fn write(&self, bytes: &[u8]) {
        let Some((_, wake)) = &self.io else { return };
        if bytes.is_empty() {
            return;
        }
        self.shared.host().input.extend_from_slice(bytes);
        let _ = (&*wake).write(&[0]);
    }

    /// Resizes the terminal and tells the program.
    pub fn resize(&self, lines: usize, columns: usize) {
        let size = {
            let mut terminal = self.shared.terminal();
            terminal.resize(lines, columns);
            self.forward_replies(&mut terminal);
            window_size(&terminal)
        };
        if let Some(pty) = &self.pty {
            pty.resize(size);
        }
        self.shared.search.resized(&self.shared);
        self.shared.output();
    }

    /// The cell size in pixels, for image placement and the window size the
    /// program sees.
    pub fn set_cell_size(&self, width: u32, height: u32) {
        let size = {
            let mut terminal = self.shared.terminal();
            terminal.set_cell_pixels(width, height);
            self.forward_replies(&mut terminal);
            window_size(&terminal)
        };
        if let Some(pty) = &self.pty {
            pty.resize(size);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        let mut terminal = self.shared.terminal();
        terminal.set_visible(visible);
        self.forward_replies(&mut terminal);
    }

    pub fn set_history_size(&self, lines: usize) {
        self.shared.terminal().set_max_history(lines);
        self.shared.search.invalidate(&self.shared);
        self.shared.output();
    }

    /// The Clear Buffer action; see [`Terminal::clear_buffer`].
    pub fn clear_scrollback(&self) {
        let form_feed = self.shared.terminal().clear_buffer();
        if form_feed {
            self.write(b"\x0c");
        }
        self.shared.search.invalidate(&self.shared);
        self.shared.output();
    }

    pub fn snapshot(&self, max_rows: usize) -> Vec<u8> {
        self.shared.terminal().snapshot(max_rows)
    }

    /// # Errors
    /// When `bytes` is not a snapshot; the terminal is then unchanged.
    pub fn restore(&self, bytes: &[u8]) -> Result<(), SnapshotError> {
        self.shared.terminal().restore(bytes)?;
        self.shared.search.invalidate(&self.shared);
        self.shared.output();
        Ok(())
    }

    pub fn set_clipboard_policy(&self, policy: ClipboardPolicy) {
        self.shared.host().policy = policy;
    }

    /// Tells a program that asked for paste events (mode 5522) that the
    /// user pasted.
    pub fn send_paste_event(&self, primary: bool) {
        let reply = {
            let mut host = self.shared.host();
            let host::Host { kitty, clipboard, .. } = &mut *host;
            kitty.paste_event(primary, clipboard.as_mut())
        };
        self.write(&reply);
    }

    pub fn rearm_activity(&self) {
        self.shared.host().activity = false;
    }

    /// Whether something other than an idle shell runs in the terminal.
    pub fn has_running_process(&self) -> bool {
        self.pty.as_ref().is_some_and(|pty| pty.has_running_process())
    }

    pub fn foreground_process_name(&self) -> Option<String> {
        self.pty.as_ref().map(|pty| pty.foreground_process_name())
    }

    /// The foreground process's directory, else the last one OSC 7 named.
    pub fn current_dir(&self) -> Option<PathBuf> {
        self.pty.as_ref().and_then(|pty| pty.current_dir()).or_else(|| self.shared.host().cwd.clone())
    }

    /// Finds `pattern`, or moves to the next match when it is unchanged.
    /// Results arrive as [`SessionEvent::Search`].
    pub fn find(&self, pattern: &str, mode: retty_terminal::SearchMode, forwards: bool) {
        search::Search::find(&self.shared, pattern, mode, forwards);
    }

    pub fn cancel_search(&self) {
        self.shared.search.cancel();
    }

    /// A hidden search stops working until it is shown again.
    pub fn set_search_visible(&self, visible: bool) {
        self.shared.search.set_visible(&self.shared, visible);
    }

    fn forward_replies(&self, terminal: &mut Terminal) {
        if terminal.has_replies() {
            let replies = terminal.take_replies();
            self.write(&replies);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.search.shutdown();
        if let Some((thread, wake)) = self.io.take() {
            self.shared.stop.store(true, Ordering::Release);
            let _ = (&wake).write(&[0]);
            let _ = thread.join();
        }
        if let Some(pty) = self.pty.take() {
            pty.retire();
        }
    }
}

fn window_size(terminal: &Terminal) -> WindowSize {
    let (width, height) = terminal.cell_pixels();
    let pixels = |cells: usize, size: u32| (cells as u64 * u64::from(size)).min(u64::from(u16::MAX)) as u16;
    WindowSize {
        rows: terminal.lines().min(usize::from(u16::MAX)) as u16,
        columns: terminal.columns().min(usize::from(u16::MAX)) as u16,
        width: pixels(terminal.columns(), width),
        height: pixels(terminal.lines(), height),
    }
}
