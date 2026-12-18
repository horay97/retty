use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use log::{info, warn};
use rustix::fs::{Access, Mode, OFlags};
use rustix::io::{Errno, FdFlags};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, WaitOptions};
use rustix::pty::OpenptFlags;
use rustix::termios::{InputModes, OptionalActions, Winsize};

use crate::{Environment, integration, process};

const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "ash", "ksh", "mksh", "oksh", "yash", "csh", "tcsh", "nu", "elvish", "xonsh",
    "pwsh",
];

/// What to run in a new pseudo-terminal.
#[derive(Debug, Clone)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Falls back to the home directory when it is not a usable directory.
    pub cwd: Option<PathBuf>,
    pub environment: Environment,
    /// Where the bash and zsh integration scripts live.
    pub integration: Option<PathBuf>,
}

impl Command {
    /// Runs `program` with this process's environment; an empty program
    /// means the user's shell.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        let mut program = program.into();
        if program.as_os_str().is_empty() {
            program = std::env::var_os("SHELL")
                .filter(|shell| !shell.is_empty())
                .map_or_else(|| "/bin/bash".into(), PathBuf::from);
        }
        Self { program, args: Vec::new(), cwd: None, environment: std::env::vars_os().collect(), integration: None }
    }

    #[must_use]
    pub fn args<I: IntoIterator<Item = S>, S: Into<OsString>>(mut self, args: I) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }
}

/// The terminal size the child sees, in cells and pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowSize {
    pub rows: u16,
    pub columns: u16,
    pub width: u16,
    pub height: u16,
}

impl From<WindowSize> for Winsize {
    fn from(size: WindowSize) -> Self {
        Self { ws_row: size.rows, ws_col: size.columns, ws_xpixel: size.width, ws_ypixel: size.height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    Code(i32),
    Signal(i32),
}

impl ExitStatus {
    pub fn success(self) -> bool {
        self == Self::Code(0)
    }
}

/// A child process on a pseudo-terminal. The master side is non-blocking.
#[derive(Debug)]
pub struct Pty {
    master: OwnedFd,
    _slave: OwnedFd,
    pid: Pid,
    program: PathBuf,
    status: Mutex<Option<ExitStatus>>,
    exited: Condvar,
}

impl Pty {
    /// Starts `command`. `on_exit` runs on another thread once the child
    /// has exited and been reaped. Keep reading the output: on macOS a
    /// child cannot finish exiting while its output waits unread.
    ///
    /// # Errors
    /// When no pseudo-terminal is available or the program cannot start.
    pub fn spawn(
        command: &Command,
        size: WindowSize,
        on_exit: impl FnOnce(ExitStatus) + Send + 'static,
    ) -> io::Result<Arc<Self>> {
        let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        rustix::io::fcntl_setfd(&master, FdFlags::CLOEXEC)?;
        rustix::pty::grantpt(&master)?;
        rustix::pty::unlockpt(&master)?;
        let name = rustix::pty::ptsname(&master, Vec::new())?;
        let slave = rustix::fs::open(name.as_c_str(), OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC, Mode::empty())?;
        let mut termios = rustix::termios::tcgetattr(&master)?;
        termios.input_modes |= InputModes::IXON | InputModes::IXOFF | InputModes::IUTF8;
        if let Err(error) = rustix::termios::tcsetattr(&master, OptionalActions::Now, &termios) {
            warn!("Unable to set terminal attributes: {error}");
        }
        rustix::termios::tcsetwinsize(&master, size.into())?;
        rustix::fs::fcntl_setfl(&master, OFlags::NONBLOCK)?;

        let mut args = command.args.clone();
        let mut environment = command.environment.clone();
        environment.insert("TERM".into(), "xterm-256color".into());
        environment.insert("WINDOWID".into(), "0".into());
        environment.insert("COLORTERM".into(), "truecolor".into());
        environment.entry("LANGUAGE".into()).or_default();
        if let Some(directory) = &command.integration
            && integration::apply(directory, &command.program, &mut args, &mut environment)
        {
            info!("Shell integration enabled for \"{}\"", command.program.display());
        }

        let mut child = std::process::Command::new(&command.program);
        child.args(&args).env_clear().envs(&environment);
        child
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave.try_clone()?));
        let cwd = match &command.cwd {
            Some(requested) => {
                let cwd = usable_directory(requested);
                child.current_dir(&cwd);
                cwd
            }
            None => std::env::current_dir().unwrap_or_default(),
        };
        let pid = start(&mut child)?;
        info!(
            "Started \"{}\" (pid {}) in \"{}\" at {}x{}",
            command.program.display(),
            pid.as_raw_nonzero(),
            cwd.display(),
            size.columns,
            size.rows
        );

        let pty = Arc::new(Self {
            master,
            _slave: slave,
            pid,
            program: command.program.clone(),
            status: Mutex::new(None),
            exited: Condvar::new(),
        });
        let waiter = Arc::clone(&pty);
        std::thread::Builder::new().name(format!("pty-wait-{}", pid.as_raw_nonzero())).spawn(move || {
            let status = waiter.reap();
            on_exit(status);
        })?;
        Ok(pty)
    }

    pub fn pid(&self) -> u32 {
        self.pid.as_raw_nonzero().get() as u32
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn master(&self) -> BorrowedFd<'_> {
        self.master.as_fd()
    }

    /// # Errors
    /// `WouldBlock` when there is nothing to read.
    pub fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        Ok(rustix::io::read(&self.master, buffer)?)
    }

    /// # Errors
    /// `WouldBlock` when the child is not reading its input.
    pub fn write(&self, bytes: &[u8]) -> io::Result<usize> {
        Ok(rustix::io::write(&self.master, bytes)?)
    }

    pub fn resize(&self, size: WindowSize) {
        let _ = rustix::termios::tcsetwinsize(&self.master, size.into());
    }

    /// The terminal's foreground process group.
    pub fn foreground_group(&self) -> Option<u32> {
        rustix::termios::tcgetpgrp(&self.master).ok().map(|group| group.as_raw_nonzero().get() as u32)
    }

    pub fn status(&self) -> Option<ExitStatus> {
        *self.lock()
    }

    pub fn wait_timeout(&self, timeout: Duration) -> Option<ExitStatus> {
        *self
            .exited
            .wait_timeout_while(self.lock(), timeout, |status| status.is_none())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0
    }

    /// Sends `signal` to the child unless it has exited. Returns whether it
    /// was sent.
    pub fn signal(&self, signal: Signal) -> bool {
        let status = self.lock();
        status.is_none() && rustix::process::kill_process(self.pid, signal).is_ok()
    }

    /// Whether something other than an idle shell runs in the terminal.
    pub fn has_running_process(&self) -> bool {
        if self.status().is_some() {
            return false;
        }
        let Some(group) = self.foreground_group() else { return false };
        let pid = self.pid();
        if group != pid {
            return true;
        }
        if process::name(pid).is_some_and(|name| !SHELLS.contains(&name.as_str())) {
            return true;
        }
        process::group_members(group).into_iter().any(|member| member != pid)
    }

    /// The name of the program in the foreground, else the shell's.
    pub fn foreground_process_name(&self) -> String {
        let shell = self.pid();
        let group = self.foreground_group().unwrap_or(shell);
        let mut name = process::name(group);
        if name.is_none() && group != shell {
            name = process::group_members(group).into_iter().filter(|&pid| pid != group).find_map(process::name);
            name = name.or_else(|| process::name(shell));
        }
        name.unwrap_or_else(|| self.program.file_name().unwrap_or(OsStr::new("")).to_string_lossy().into_owned())
    }

    /// The working directory of the foreground process, else the shell's.
    pub fn current_dir(&self) -> Option<PathBuf> {
        let shell = self.pid();
        process::working_directory(self.foreground_group().unwrap_or(shell))
            .or_else(|| process::working_directory(shell))
    }

    fn lock(&self) -> MutexGuard<'_, Option<ExitStatus>> {
        self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits for the child to exit, then reaps it while holding the status
    /// lock, so `signal` never reaches a reused pid.
    fn reap(&self) -> ExitStatus {
        while let Err(Errno::INTR) =
            rustix::process::waitid(WaitId::Pid(self.pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT)
        {}
        let mut guard = self.lock();
        let status = loop {
            match rustix::process::waitpid(Some(self.pid), WaitOptions::empty()) {
                Err(Errno::INTR) => {}
                Ok(Some((_, status))) => match (status.exit_status(), status.terminating_signal()) {
                    (_, Some(signal)) => break ExitStatus::Signal(signal),
                    (code, None) => break ExitStatus::Code(code.unwrap_or(-1)),
                },
                _ => break ExitStatus::Code(-1),
            }
        };
        match status {
            ExitStatus::Code(code) => info!("Process {} exited with code {code}", self.pid()),
            ExitStatus::Signal(signal) => info!("Process {} terminated by signal {signal}", self.pid()),
        }
        *guard = Some(status);
        drop(guard);
        self.exited.notify_all();
        status
    }
}

fn usable_directory(requested: &Path) -> PathBuf {
    let problem = match std::fs::metadata(requested) {
        Err(_) => "does not exist",
        Ok(meta) if !meta.is_dir() => "is not a directory",
        Ok(_) if rustix::fs::access(requested, Access::EXEC_OK).is_err() => "is not accessible",
        Ok(_) => return requested.to_owned(),
    };
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    info!("Working directory \"{}\" {problem}; using \"{}\"", requested.display(), home.display());
    home
}

#[expect(unsafe_code, reason = "the child must become a session leader before exec")]
fn start(child: &mut std::process::Command) -> io::Result<Pid> {
    // SAFETY: the closure runs between fork and exec and calls only
    // async-signal-safe functions.
    unsafe {
        child.pre_exec(|| {
            rustix::process::setsid()?;
            let tty = BorrowedFd::borrow_raw(0);
            rustix::process::ioctl_tiocsctty(tty)?;
            let _ = rustix::termios::tcsetpgrp(tty, rustix::process::getpid());
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = libc::SIG_DFL;
            for signal in 1..65 {
                libc::sigaction(signal, &raw const action, std::ptr::null_mut());
            }
            Ok(())
        });
    }
    let child = child.spawn()?;
    Pid::from_raw(child.id() as i32).ok_or_else(|| io::Error::other("no child pid"))
}
