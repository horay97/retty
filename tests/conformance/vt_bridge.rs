use std::ffi::{CString, c_int};
use std::fs::File;
use std::io::{self, Write};
use std::process::ExitCode;
use std::ptr;
use std::time::{Duration, Instant};

use retty_terminal::{ColorSlot, Rgb, Terminal};

const LINES: usize = 25;
const COLUMNS: usize = 80;
const CELL: (u16, u16) = (10, 20);
const DEADLINE: Duration = Duration::from_secs(300);
/// xterm's `checksumExtension: 23`, the calculation esctest expects with
/// `--xterm-checksum` 334 or later.
const CHECKSUM: u8 = 23;

fn window(lines: usize, columns: usize) -> libc::winsize {
    libc::winsize {
        ws_row: lines as u16,
        ws_col: columns as u16,
        ws_xpixel: columns as u16 * CELL.0,
        ws_ypixel: lines as u16 * CELL.1,
    }
}

fn write_all(fd: c_int, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        bytes = &bytes[n as usize..];
    }
    Ok(())
}

fn wait(pid: libc::pid_t) -> ExitCode {
    let mut status = 0;
    unsafe { libc::waitpid(pid, &raw mut status, 0) };
    if libc::WIFEXITED(status) { ExitCode::from(libc::WEXITSTATUS(status) as u8) } else { ExitCode::from(1) }
}

/// Runs a program on a pseudo terminal whose output drives the engine, the
/// way the app does, and records that output.
fn main() -> io::Result<ExitCode> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: vt_bridge transcript program [args...]");
        return Ok(ExitCode::from(2));
    }
    let mut transcript = File::create(&args[1])?;
    let argv: Vec<CString> = args[2..].iter().map(|arg| CString::new(arg.as_str()).expect("no NUL")).collect();
    let mut argv_ptrs: Vec<*const libc::c_char> = argv.iter().map(|arg| arg.as_ptr()).collect();
    argv_ptrs.push(ptr::null());
    unsafe {
        std::env::set_var("TERM", "xterm-256color");
        std::env::set_var("COLORTERM", "truecolor");
        std::env::set_var("WINDOWID", "0");
    }

    let mut term = Terminal::new(LINES, COLUMNS, 1000);
    term.set_cell_pixels(u32::from(CELL.0), u32::from(CELL.1));
    term.set_default_checksum(CHECKSUM);
    term.colors_mut().set_default(ColorSlot::Foreground, Some(Rgb::new(0, 0, 0)));
    term.colors_mut().set_default(ColorSlot::Background, Some(Rgb::new(0xff, 0xff, 0xff)));
    let mut size = (LINES, COLUMNS);
    let mut master: c_int = -1;
    let mut winsize = window(LINES, COLUMNS);
    let pid = unsafe { libc::forkpty(&raw mut master, ptr::null_mut(), ptr::null_mut(), &raw mut winsize) };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid == 0 {
        unsafe {
            libc::execvp(argv_ptrs[0], argv_ptrs.as_ptr());
            libc::_exit(127);
        }
    }
    unsafe {
        let mut mode: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(master, &raw mut mode) == 0 {
            mode.c_iflag |= libc::IXOFF | libc::IXON | libc::IUTF8;
            libc::tcsetattr(master, libc::TCSANOW, &raw const mode);
        }
    }

    let start = Instant::now();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let Some(left) = DEADLINE.checked_sub(start.elapsed()) else {
            eprintln!("conformance runner timed out after 300 seconds");
            unsafe { libc::kill(pid, libc::SIGKILL) };
            let _ = wait(pid);
            return Ok(ExitCode::from(124));
        };
        let mut poll = libc::pollfd { fd: master, events: libc::POLLIN, revents: 0 };
        let ready = unsafe { libc::poll(&raw mut poll, 1, left.as_millis().min(1000) as c_int) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if ready == 0 {
            continue;
        }
        let n = unsafe { libc::read(master, buffer.as_mut_ptr().cast(), buffer.len()) };
        if n <= 0 {
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        let bytes = &buffer[..n as usize];
        transcript.write_all(bytes)?;
        term.advance(bytes);
        term.take_events();
        write_all(master, &term.take_replies())?;
        if (term.lines(), term.columns()) != size {
            size = (term.lines(), term.columns());
            let winsize = window(size.0, size.1);
            unsafe { libc::ioctl(master, libc::TIOCSWINSZ, &raw const winsize) };
        }
    }
    Ok(wait(pid))
}
