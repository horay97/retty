//! A program the session tests run on a pseudo-terminal. It puts its
//! terminal in raw mode and exits after 15 seconds whatever happens.
//!
//! - `gate`: prints READY, reads one byte and prints `EXIT:<byte>`.
//! - `read <n>`: prints READY, reads `n` bytes slowly and prints their hash.
//! - `hold`: ignores SIGHUP, prints READY and waits.
//! - `size`: prints READY, then the window size as `SIZE:<rows> <columns>
//!   <width> <height>` for each byte it reads, exiting after a `q`.
//! - `tree <default|ignore>`: starts a child in its own process group, makes
//!   it the foreground group and prints `TREE:<pid>`; `ignore` makes the
//!   child ignore SIGHUP.

use std::io::{Read as _, Write as _};
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // SAFETY: plain libc calls on this process and its standard input.
    unsafe {
        libc::alarm(15);
        let mut mode: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &raw mut mode) != 0 {
            return ExitCode::from(3);
        }
        libc::cfmakeraw(&raw mut mode);
        if libc::tcsetattr(0, libc::TCSANOW, &raw const mode) != 0 {
            return ExitCode::from(4);
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["tree", mode] => tree(mode == "ignore"),
        ["hold"] => {
            // SAFETY: ignoring a signal.
            unsafe { libc::signal(libc::SIGHUP, libc::SIG_IGN) };
            print("READY\n");
            pause()
        }
        ["size"] => {
            print("READY\n");
            let mut byte = [0];
            while std::io::stdin().read_exact(&mut byte).is_ok() {
                // SAFETY: TIOCGWINSZ fills a winsize.
                let size = unsafe {
                    let mut size: libc::winsize = std::mem::zeroed();
                    libc::ioctl(0, libc::TIOCGWINSZ, &raw mut size);
                    size
                };
                print(&format!("SIZE:{} {} {} {}\n", size.ws_row, size.ws_col, size.ws_xpixel, size.ws_ypixel));
                if byte[0] == b'q' {
                    return ExitCode::SUCCESS;
                }
            }
            ExitCode::from(11)
        }
        ["gate"] => {
            print("READY\n");
            let mut byte = [0];
            if std::io::stdin().read_exact(&mut byte).is_err() {
                return ExitCode::from(11);
            }
            print(&format!("EXIT:{}\n", char::from(byte[0])));
            ExitCode::SUCCESS
        }
        ["read", size] => {
            let Ok(mut remaining) = size.parse::<usize>() else { return ExitCode::from(13) };
            print("READY\n");
            std::thread::sleep(Duration::from_millis(150));
            let mut hash = Fnv::default();
            let mut buffer = [0; 4096];
            while remaining > 0 {
                match std::io::stdin().read(&mut buffer[..remaining.min(4096)]) {
                    Ok(0) | Err(_) => return ExitCode::from(14),
                    Ok(n) => {
                        hash.update(&buffer[..n]);
                        remaining -= n;
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            print(&format!("HASH:{:016x}\n", hash.0));
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(12),
    }
}

fn tree(ignore_hangup: bool) -> ExitCode {
    let mut ready = [0; 2];
    // SAFETY: the child only calls async-signal-safe functions before it
    // pauses for good.
    unsafe {
        if libc::pipe(ready.as_mut_ptr()) != 0 {
            return ExitCode::from(5);
        }
        let child = libc::fork();
        if child < 0 {
            return ExitCode::from(6);
        }
        if child == 0 {
            libc::close(ready[0]);
            libc::setpgid(0, 0);
            libc::alarm(15);
            if ignore_hangup {
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
            }
            libc::write(ready[1], b"R".as_ptr().cast(), 1);
            libc::close(ready[1]);
            loop {
                libc::pause();
            }
        }
        libc::close(ready[1]);
        let mut token = 0u8;
        let n = libc::read(ready[0], (&raw mut token).cast(), 1);
        libc::close(ready[0]);
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
        if n != 1 || libc::tcsetpgrp(0, child) != 0 {
            libc::kill(child, libc::SIGKILL);
            return ExitCode::from(8);
        }
        print(&format!("TREE:{child}\n"));
    }
    pause()
}

fn pause() -> ExitCode {
    loop {
        // SAFETY: waits for a signal.
        unsafe { libc::pause() };
    }
}

fn print(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

/// 64-bit FNV-1a, which the tests compute too.
#[derive(Debug)]
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
