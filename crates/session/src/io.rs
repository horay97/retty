use std::io::{self, ErrorKind, Read as _};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use log::warn;
use retty_pty::Pty;
use retty_terminal::Event;
use rustix::event::{PollFd, PollFlags};
use rustix::io::Errno;

use crate::{SessionEvent, Shared, host};

const READ_SIZE: usize = 64 * 1024;
/// How many buffers to read after the child exits, in case something it
/// left behind keeps writing.
const MAX_FINAL_READS: usize = 64;
/// How long synchronized output (mode 2026) may hold back a frame.
const SYNC_TIMEOUT: Duration = Duration::from_secs(1);

pub(crate) fn spawn(shared: Arc<Shared>, pty: Arc<Pty>, wake: UnixStream) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new().name(format!("session-{}", pty.pid())).spawn(move || {
        Io { shared, pty, wake, input: Vec::new(), written: 0, held: None, buffer: vec![0; READ_SIZE] }.run();
    })
}

struct Io {
    shared: Arc<Shared>,
    pty: Arc<Pty>,
    wake: UnixStream,
    /// Bytes for the program; `written` of them have been sent.
    input: Vec<u8>,
    written: usize,
    /// When synchronized output began holding frames back.
    held: Option<Instant>,
    buffer: Vec<u8>,
}

impl Io {
    fn run(&mut self) {
        loop {
            self.take_input();
            let mut master = PollFlags::IN;
            if self.written < self.input.len() {
                master |= PollFlags::OUT;
            }
            let timeout = self.held.map(|since| (since + SYNC_TIMEOUT).saturating_duration_since(Instant::now()));
            let timeout = timeout.and_then(|timeout| timeout.try_into().ok());
            let fd = self.pty.master();
            let mut fds = [PollFd::new(&fd, master), PollFd::new(&self.wake, PollFlags::IN)];
            match rustix::event::poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(error) => {
                    warn!("Unable to wait for terminal output: {error}");
                    return;
                }
            }
            while self.wake.read(&mut self.buffer).is_ok_and(|n| n > 0) {}
            if self.shared.stop.load(Ordering::Acquire) {
                return;
            }
            self.take_input();
            self.send_input();
            let exited = self.pty.status();
            let mut reads = if exited.is_some() { MAX_FINAL_READS } else { 1 };
            while self.read() == READ_SIZE && reads > 1 {
                reads -= 1;
            }
            if self.held.is_some_and(|since| since.elapsed() >= SYNC_TIMEOUT) {
                self.held = None;
                self.shared.output();
            }
            if let Some(status) = exited {
                self.shared.output();
                self.shared.emit(SessionEvent::Exited(status));
                return;
            }
        }
    }

    fn take_input(&mut self) {
        let mut host = self.shared.host();
        if !host.input.is_empty() {
            if self.written == self.input.len() {
                self.input.clear();
                self.written = 0;
            }
            self.input.append(&mut host.input);
        }
    }

    fn send_input(&mut self) {
        while self.written < self.input.len() {
            match self.pty.write(&self.input[self.written..]) {
                Ok(n) => self.written += n,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => {
                    warn!("Could not send input to the terminal process: {error}");
                    self.written = self.input.len();
                }
            }
        }
        if self.written == self.input.len() {
            self.input.clear();
            self.written = 0;
        } else if self.written > self.input.len() / 2 {
            self.input.drain(..self.written);
            self.written = 0;
        }
    }

    /// Reads and processes up to one buffer of output; returns its length.
    fn read(&mut self) -> usize {
        let mut length = 0;
        while length < self.buffer.len() {
            match self.pty.read(&mut self.buffer[length..]) {
                Ok(0) => break,
                Ok(n) => length += n,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        if length > 0 {
            let output = std::mem::take(&mut self.buffer);
            self.process(&output[..length]);
            self.buffer = output;
        }
        length
    }

    fn process(&mut self, bytes: &[u8]) {
        let (events, replies, jobs) = {
            let mut terminal = self.shared.terminal();
            terminal.advance(bytes);
            let jobs: Vec<_> = std::iter::from_fn(|| terminal.next_decode_job()).collect();
            (terminal.take_events(), terminal.take_replies(), jobs)
        };
        self.input.extend_from_slice(&replies);
        let activity = !std::mem::replace(&mut self.shared.host().activity, true);
        if activity {
            self.shared.emit(SessionEvent::Activity);
        }
        for event in events {
            self.handle(event);
        }
        for job in jobs {
            let shared = Arc::clone(&self.shared);
            let _ = std::thread::Builder::new().name("image-decode".into()).spawn(move || {
                let image = job.decode();
                shared.terminal().finish_decode(job.id(), image);
                shared.output();
            });
        }
        self.send_input();
        self.shared.search.invalidate(&self.shared);
        if self.held.is_none() {
            self.shared.output();
        }
    }

    fn handle(&mut self, event: Event) {
        let shared = &*self.shared;
        match event {
            Event::Bell => shared.emit(SessionEvent::Bell),
            Event::TitleChanged(title) => shared.emit(SessionEvent::Title(title)),
            Event::WorkingDirectory(url) => {
                if let Some(directory) = host::local_directory(&url) {
                    shared.host().cwd = Some(directory.clone());
                    shared.emit(SessionEvent::WorkingDirectory(directory));
                }
            }
            Event::Progress { state, percent } => shared.emit(SessionEvent::Progress { state, percent }),
            Event::Notification(notification) => shared.emit(SessionEvent::Notification(notification)),
            Event::Clipboard { selection, data, terminator } => {
                let reply = shared.host().osc52(&selection, data.as_deref(), terminator);
                self.input.extend_from_slice(&reply);
            }
            Event::KittyClipboard { request, terminator } => {
                let reply = shared.host().kitty_clipboard(&request, terminator);
                self.input.extend_from_slice(&reply);
            }
            Event::CommandPrompt => shared.host().command = None,
            Event::CommandStarted { command } => {
                shared.host().command.get_or_insert_with(|| (Instant::now(), command));
            }
            Event::CommandFinished { exit_code } => {
                let started = shared.host().command.take();
                if let Some((start, command)) = started {
                    let command = if command.is_empty() { String::from("Command") } else { command };
                    shared.emit(SessionEvent::CommandCompleted { command, exit_code, elapsed: start.elapsed() });
                }
            }
            Event::ResizeRequest { rows, columns } => shared.emit(SessionEvent::ResizeRequest { rows, columns }),
            Event::HistoryCleared => {}
            Event::SynchronizedOutput(on) => {
                if on {
                    self.held.get_or_insert_with(Instant::now);
                } else {
                    self.held = None;
                }
            }
            Event::ScreenSwitched { alternate } => shared.emit(SessionEvent::ScreenSwitched { alternate }),
        }
    }
}
