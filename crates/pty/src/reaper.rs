use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use log::info;
use rustix::event::{PollFd, PollFlags};
use rustix::process::Signal;

use crate::Pty;

const CLOSE_GRACE: Duration = Duration::from_secs(2);
const QUIT_GRACE: Duration = Duration::from_secs(1);

static REAPERS: Mutex<Reapers> = Mutex::new(Reapers { threads: Vec::new(), quit: None });

struct Reapers {
    threads: Vec<JoinHandle<()>>,
    quit: Option<Instant>,
}

impl Pty {
    /// Hangs up a child that is still running and kills it if it has not
    /// exited after a grace period, draining its output meanwhile so it
    /// cannot block on a full terminal.
    pub fn retire(self: Arc<Self>) {
        if self.status().is_some() {
            return;
        }
        if self.signal(Signal::HUP) {
            info!("Sending SIGHUP to process {}", self.pid());
        }
        let mut reapers = REAPERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        reapers.threads.retain(|thread| !thread.is_finished());
        let pty = Arc::clone(&self);
        if let Ok(thread) =
            std::thread::Builder::new().name(format!("pty-reap-{}", self.pid())).spawn(move || reap(&pty))
        {
            reapers.threads.push(thread);
        } else {
            drop(reapers);
            reap(&self);
        }
    }
}

/// Gives every retired child at most a second more, then kills it. Call
/// before the application exits.
pub fn shutdown() {
    let threads = {
        let mut reapers = REAPERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        reapers.quit.get_or_insert_with(|| Instant::now() + QUIT_GRACE);
        std::mem::take(&mut reapers.threads)
    };
    for thread in threads {
        let _ = thread.join();
    }
}

fn quit_deadline() -> Option<Instant> {
    REAPERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).quit
}

fn reap(pty: &Pty) {
    let close = Instant::now() + CLOSE_GRACE;
    let mut buffer = vec![0; 64 * 1024];
    let grace = loop {
        let drained = pty.read(&mut buffer).is_ok_and(|n| n > 0);
        if pty.status().is_some() {
            return;
        }
        let quit = quit_deadline().filter(|&quit| quit < close);
        let deadline = quit.unwrap_or(close);
        let now = Instant::now();
        if now >= deadline {
            break if quit.is_some() { QUIT_GRACE } else { CLOSE_GRACE };
        }
        if !drained {
            let master = pty.master();
            let mut fds = [PollFd::new(&master, PollFlags::IN)];
            let wait = (deadline - now).min(Duration::from_millis(5));
            let _ = rustix::event::poll(&mut fds, Some(&wait.try_into().unwrap_or_default()));
        }
    };
    if pty.signal(Signal::KILL) {
        info!("Process {} did not exit within {} ms of SIGHUP; sending SIGKILL", pty.pid(), grace.as_millis());
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while pty.status().is_none() && Instant::now() < deadline {
        let _ = pty.read(&mut buffer);
        pty.wait_timeout(Duration::from_millis(5));
    }
}
