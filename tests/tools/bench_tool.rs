//! Helpers the app benchmarks run inside the terminal, kept apart from
//! `appbench` so they start quickly. Times are `CLOCK_UPTIME_RAW`
//! nanoseconds.
//!
//!   bench_tool stamp <file> <label>         append "<label> <time>" to file
//!   bench_tool sink <file> <count> <ready>  raw tty: echo <count> bytes,
//!                                           logging when each arrived

use std::fs::{File, OpenOptions};
use std::io::{BufRead, Read, Write};

fn now() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &raw mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

fn stamp(path: &str, label: &str) {
    let time = now();
    let mut file = OpenOptions::new().create(true).append(true).open(path).expect("the stamp file");
    writeln!(file, "{label} {time}").expect("the stamp");
}

fn raw() -> libc::termios {
    // SAFETY: tcgetattr and tcsetattr fill and read the termios they are given.
    unsafe {
        let mut saved = std::mem::zeroed::<libc::termios>();
        assert_eq!(libc::tcgetattr(libc::STDIN_FILENO, &raw mut saved), 0);
        let mut raw = saved;
        libc::cfmakeraw(&raw mut raw);
        assert_eq!(libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const raw), 0);
        saved
    }
}

fn sync(ready: &str) {
    let saved = raw();
    print!("\x1b[5n");
    std::io::stdout().flush().unwrap();
    let mut reply = Vec::new();
    let mut input = std::io::stdin().lock();
    while !reply.ends_with(b"\x1b[0n") && !reply.ends_with(b"\x9b0n") {
        assert!(input.read_until(b'n', &mut reply).unwrap() > 0);
    }
    unsafe {
        libc::tcsetattr(0, libc::TCSANOW, &raw const saved);
    }
    stamp(ready, "ready");
    std::thread::park();
}

fn sink(path: &str, count: usize, ready: &str, input: &mut impl Read, output: &mut impl Write) {
    let mut log = File::create(path).expect("the sink log");
    let saved = raw();
    stamp(ready, "ready");
    let mut byte = [0];
    for i in 0..count {
        if input.read_exact(&mut byte).is_err() {
            break;
        }
        let received = now();
        assert_eq!(byte, [b'a']);
        write!(output, "\rkey-{i:08}").unwrap();
        output.flush().unwrap();
        writeln!(log, "recv-{i} {received}").unwrap();
    }
    let _ = input.read(&mut byte);
    // SAFETY: restores the termios read above.
    unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const saved) };
}

fn pane(home: &std::path::Path) {
    raw();
    let pid = std::process::id();
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let mut label = "ready".to_owned();
    loop {
        write!(out, "\r\n{label}-{pid}\r\n\x1b]2;{label}-{pid}\x07").unwrap();
        if label == "prompt" {
            write!(out, "\x1b]133;A\x07$ \x1b]133;B\x07pending").unwrap();
        }
        out.flush().unwrap();
        let mut line = Vec::new();
        if input.read_until(b'\r', &mut line).unwrap() == 0 {
            return;
        }
        assert_eq!(line.pop(), Some(b'\r'));
        label = match line.as_slice() {
            b"size" => {
                let mut size = libc::winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
                assert_eq!(unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut size) }, 0);
                format!("size-{}-{}", size.ws_row, size.ws_col)
            }
            b"burst" => {
                std::fs::write(home.join(format!("armed-{pid}")), []).unwrap();
                let start = std::time::Instant::now();
                while !home.join("go").exists() {
                    assert!(start.elapsed().as_secs() < 30);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                out.write_all(&b"012345678901234567890123456789\r\n".repeat(32768)).unwrap();
                "done".into()
            }
            b"history" => {
                for i in 0..4000 {
                    write!(out, "line {i:04} needle\r\n").unwrap();
                }
                "history".into()
            }
            b"stream" => {
                for i in 0..80 {
                    write!(out, "output {i:04}\r\n").unwrap();
                    out.flush().unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(12));
                }
                "finished".into()
            }
            b"flood" => {
                let mut n = 0u64;
                while !home.join("stop").exists() {
                    for _ in 0..64 {
                        write!(out, "\x1b[3{}mflood {n:08} 0123456789abcdef\x1b[0m\r\n", n % 8).unwrap();
                        n += 1;
                    }
                    out.flush().unwrap();
                }
                "flooded".into()
            }
            bytes if bytes.starts_with(b"sink ") => {
                let count = std::str::from_utf8(&bytes[5..]).unwrap().parse().unwrap();
                let (log, ready) = (home.join("sink.txt"), home.join("stamps"));
                sink(log.to_str().unwrap(), count, ready.to_str().unwrap(), &mut input, &mut out);
                "sunk".into()
            }
            bytes if bytes.starts_with(b"progress ") => {
                let report = std::str::from_utf8(&bytes[9..]).unwrap();
                write!(out, "\x1b]9;4;{report}\x07").unwrap();
                format!("progress-{}", report.replace(';', "-"))
            }
            b"mouse" => {
                write!(out, "\x1b[?1000h\x1b[?1006h").unwrap();
                "mouse".into()
            }
            bytes if bytes.starts_with(b"\x1b[<") => {
                let reports = std::str::from_utf8(bytes).unwrap().split("\x1b[<").skip(1);
                let buttons: Vec<&str> = reports.map(|report| report.split(';').next().unwrap()).collect();
                format!("wheel-{}", buttons.join("-"))
            }
            b"words" => {
                write!(out, "\x1b[2J\x1b[Habc def\r\nghi").unwrap();
                "words".into()
            }
            b"prompt" => {
                write!(out, "{}END", "0123456789".repeat(11)).unwrap();
                "prompt".into()
            }
            b"image" => {
                let png = retty_tests::encode::png(256, 256, [0, 128, 255, 255]);
                write!(out, "\x1b_Ga=T,f=100,i=1,q=2,c=4,r=2;{}\x1b\\", retty_tests::encode::base64(&png)).unwrap();
                "image".into()
            }
            b"sixel" => {
                write!(out, "\x1bPq\"1;1;256;256#1;2;100;50;0{}\x1b\\", "#1!256~-".repeat(43)).unwrap();
                "sixel".into()
            }
            b"reset" => {
                write!(out, "\x1bc").unwrap();
                "reset".into()
            }
            b"delete" => {
                write!(out, "\x1b_Ga=d,d=A,q=2\x1b\\").unwrap();
                "deleted".into()
            }
            bytes if bytes.len() > 128 => {
                assert!(bytes.iter().all(|&b| b == b'x'));
                format!("paste-{}", bytes.len())
            }
            bytes => String::from_utf8(bytes.to_vec()).unwrap(),
        };
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["sync", ready] => sync(ready),
        ["pane", home] => pane(home.as_ref()),
        ["stamp", file, label] => stamp(file, label),
        ["sink", file, count, ready] => sink(
            file,
            count.parse().expect("a byte count"),
            ready,
            &mut std::io::stdin().lock(),
            &mut std::io::stdout().lock(),
        ),
        _ => {
            eprintln!("usage: bench_tool stamp <file> <label> | sink <file> <count> <ready>");
            std::process::exit(2);
        }
    }
}
