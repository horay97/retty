//! The benchmark workloads: about 32 MB of terminal output each, generated
//! once into `target/workloads-v1` from a fixed seed, so every run and
//! revision reads the same bytes.

use std::fmt::Write;
use std::path::PathBuf;

pub const NAMES: [&str; 7] = ["ascii", "sgr", "unicode", "cursor", "osc8", "osc133", "tui"];

const BYTES: usize = 32 * 1024 * 1024;

const WORDS: [&str; 24] = [
    "the", "quick", "brown", "fox", "jumps", "over", "lazy", "dog", "terminal", "render", "glyph", "cursor", "scroll",
    "buffer", "kernel", "process", "thread", "signal", "socket", "packet", "commit", "branch", "merge", "rebase",
];

const UNICODE: [&str; 15] = [
    "\u{65e5}\u{672c}\u{8a9e}",
    "\u{4e2d}\u{6587}\u{5b57}",
    "\u{d55c}\u{ad6d}\u{c5b4}",
    "\u{dc}n\u{ef}c\u{f6}d\u{e9}",
    "na\u{ef}ve",
    "e\u{301}",
    "a\u{308}\u{323}",
    "\u{1f642}",
    "\u{1f44d}\u{1f3fd}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "\u{1f1ef}\u{1f1f5}",
    "\u{2500}\u{253c}\u{2500}",
    "\u{2502}\u{2588}\u{2593}\u{2592}\u{2591}",
    "\u{3bb}\u{2192}\u{2200}\u{2203}",
    "\u{3a9}\u{3bc}\u{3c0}",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.next(items.len() as u64) as usize]
    }

    fn word(&mut self) -> &'static str {
        self.pick(&WORDS)
    }
}

fn line(rng: &mut Rng, decorate: fn(&mut Rng, &str) -> String) -> String {
    let target = 20 + rng.next(130);
    let mut words = Vec::new();
    while (words.len() as u64) * 8 < target {
        let word = rng.word();
        words.push(decorate(rng, word));
    }
    words.join(" ") + "\r\n"
}

fn ascii(rng: &mut Rng) -> String {
    line(rng, |_, word| word.to_owned())
}

fn sgr(rng: &mut Rng) -> String {
    line(rng, |rng, word| match rng.next(4) {
        0 => format!("\x1b[38;5;{}m{word}\x1b[0m", rng.next(256)),
        1 => format!("\x1b[38;2;{};{};{}m{word}\x1b[0m", rng.next(256), rng.next(256), rng.next(256)),
        2 => format!("\x1b[1;4;48;5;{}m{word}\x1b[0m", rng.next(256)),
        _ => word.to_owned(),
    })
}

fn unicode(rng: &mut Rng) -> String {
    line(rng, |rng, word| if rng.next(2) == 0 { word.to_owned() } else { rng.pick(&UNICODE).to_owned() })
}

fn cursor(rng: &mut Rng) -> String {
    let (rows, columns) = (50, 160);
    let mut frame = String::from("\x1b[H");
    for row in 1..=rows {
        let text = (0..12).map(|_| rng.word()).collect::<Vec<_>>().join(" ");
        let text = &text[..text.len().min(columns - 10)];
        let _ = write!(frame, "\x1b[{row};1H\x1b[38;5;{}m{row:3} {text}\x1b[0m\x1b[K", rng.next(256));
    }
    let (row, column) = (rng.next(rows as u64) + 1, rng.next(columns as u64) + 1);
    let _ = write!(frame, "\x1b[5;{}r\x1b[5;1H\x1bM\x1b[r\x1b[{row};{column}H", rows - 5);
    frame
}

/// A full-screen program's redraw inside synchronized output: a framed
/// list with one row selected and a status line, as an editor or top draws.
fn tui(rng: &mut Rng) -> String {
    let (rows, columns) = (50, 160);
    let inner = columns - 2;
    let mut frame = format!("\x1b[?2026h\x1b[H\x1b[38;5;244m\u{250c}{}\u{2510}", "\u{2500}".repeat(inner));
    let selected = 2 + rng.next(rows as u64 - 3) as usize;
    for row in 2..rows {
        let text = (0..20).map(|_| rng.word()).collect::<Vec<_>>().join(" ");
        let style = if row == selected { "\x1b[7m".to_owned() } else { format!("\x1b[38;5;{}m", rng.next(256)) };
        let _ =
            write!(frame, "\x1b[{row};1H\x1b[38;5;244m\u{2502}{style}{text:<inner$.inner$}\x1b[0;38;5;244m\u{2502}");
    }
    let status = format!(" NORMAL  {} lines  row {selected}", rng.next(100_000));
    let _ = write!(frame, "\x1b[{rows};1H\x1b[1;37;44m{status:<columns$}\x1b[0m\x1b[?2026l");
    frame
}

fn osc8(rng: &mut Rng) -> String {
    let n = rng.next(100_000);
    format!("\x1b]8;;https://example.com/item/{n}\x1b\\link {n}\x1b]8;;\x1b\\ ") + &ascii(rng)
}

fn osc133(rng: &mut Rng) -> String {
    let mut out = format!("\x1b]133;A\x1b\\user@host ~/src $ \x1b]133;B\x1b\\{}\r\n\x1b]133;C\x1b\\", rng.word());
    for _ in 0..1 + rng.next(8) {
        out += &ascii(rng);
    }
    let _ = write!(out, "\x1b]133;D;{}\x1b\\", rng.next(2));
    out
}

/// The workload `name`, one of [`NAMES`], generated on first use.
pub fn path(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/workloads-v1");
    let path = directory.join(format!("{name}.vt"));
    if path.is_file() {
        return path;
    }
    let generate: fn(&mut Rng) -> String = match name {
        "ascii" => ascii,
        "sgr" => sgr,
        "unicode" => unicode,
        "cursor" => cursor,
        "osc8" => osc8,
        "osc133" => osc133,
        "tui" => tui,
        _ => panic!("no workload {name}"),
    };
    let mut rng = Rng(name.bytes().map(u64::from).sum());
    let mut data = String::new();
    let alternate = matches!(name, "cursor" | "tui");
    if alternate {
        data += "\x1b[?1049h";
    }
    let start = data.len();
    while data.len() - start < BYTES {
        data += &generate(&mut rng);
    }
    if alternate {
        data += "\x1b[?1049l";
    }
    std::fs::create_dir_all(&directory).expect("the workload folder");
    let partial = path.with_extension("tmp");
    std::fs::write(&partial, data).expect("the workload");
    std::fs::rename(&partial, &path).expect("the workload");
    path
}
