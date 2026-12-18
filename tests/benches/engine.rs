use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use retty_terminal::{Query, SearchMode, Terminal};
use retty_tests::workload::NAMES as WORKLOADS;
use retty_vt::{Handler, Parser};

const CHUNK: usize = 64 * 1024;
const LINES: usize = 50;
const COLUMNS: usize = 160;
const HISTORY: usize = 10_000;

struct Sink(usize);

impl Handler for Sink {
    fn print(&mut self, c: char) {
        self.0 += c as usize;
    }
    fn print_ascii(&mut self, text: &str) {
        self.0 += text.len();
    }
    fn execute(&mut self, byte: u8) {
        self.0 += usize::from(byte);
    }
}

fn workload(name: &str) -> Vec<u8> {
    std::fs::read(retty_tests::workload::path(name)).expect("the workload")
}

fn parse(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse");
    group.sample_size(10);
    for name in WORKLOADS {
        let data = workload(name);
        group.throughput(Throughput::Bytes(data.len() as u64));
        group.bench_function(name, |b| {
            b.iter(|| {
                let mut parser = Parser::new();
                let mut sink = Sink(0);
                for chunk in data.chunks(CHUNK) {
                    parser.advance(&mut sink, chunk);
                }
                sink.0
            });
        });
    }
    group.finish();
}

fn terminal() -> Terminal {
    Terminal::new(LINES, COLUMNS, HISTORY)
}

fn feed(term: &mut Terminal, data: &[u8]) {
    for chunk in data.chunks(CHUNK) {
        term.advance(chunk);
    }
}

fn term(c: &mut Criterion) {
    let mut group = c.benchmark_group("term");
    group.sample_size(10);
    for name in WORKLOADS {
        let data = workload(name);
        group.throughput(Throughput::Bytes(data.len() as u64));
        group.bench_function(name, |b| {
            b.iter_batched_ref(terminal, |term| feed(term, &data), BatchSize::LargeInput);
        });
    }
    group.finish();
}

fn lines(count: usize, line: impl Fn(usize) -> String) -> Vec<u8> {
    (0..count).map(line).collect::<String>().into_bytes()
}

/// A terminal with 12,000 long lines.
fn reflow_terminal(tail: &str, line: impl Fn(usize) -> String) -> Terminal {
    let mut term = terminal();
    feed(&mut term, &lines(12_000, line));
    feed(&mut term, tail.as_bytes());
    term
}

/// Narrows the terminal to `width` and widens it back, two reflows.
fn reflow(c: &mut Criterion, name: &str, term: Terminal, widths: &[usize]) {
    let mut group = c.benchmark_group("reflow");
    group.sample_size(10);
    let mut term = term;
    let mut round = 0;
    group.bench_function(name, |b| {
        b.iter(|| {
            term.resize(LINES, widths[round % widths.len()]);
            term.resize(LINES, COLUMNS);
            round += 1;
        });
    });
    group.finish();
}

fn reflows(c: &mut Criterion) {
    let wide = "w".repeat(230);
    let long = |i: usize| format!("{i} {wide}\r\n");
    reflow(c, "resize", reflow_terminal("", long), &[100]);
    let screenful = String::from_utf8(lines(LINES - 4, long)).unwrap();
    let cursor_inside = format!("{screenful}{}\x1b[30A\x1b[7G", "c".repeat(400));
    reflow(c, "cursor_inside", reflow_terminal(&cursor_inside, long), &[100]);
    let prompt = format!("{screenful}\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\{}", "c".repeat(400));
    reflow(c, "prompt", reflow_terminal(&prompt, long), &[100]);
    let mixed = "A界B漢字x中文テスト終 ".repeat(6);
    reflow(c, "wide", reflow_terminal("", |i| format!("{i} {mixed}\r\n")), &[77, 63, 101]);
}

fn plain_line(i: usize) -> String {
    format!("{i:06} the quick brown fox jumps over the lazy dog 0123456789 lorem ipsum dolor sit amet\r\n")
}

/// Find in scrollback over a nearly full history: a match at the top, no
/// match, and a match on every line.
fn search(c: &mut Criterion) {
    let mut term = terminal();
    feed(&mut term, b"needle-0001 at the very top\r\n");
    feed(&mut term, &lines(9900, plain_line));
    let mut group = c.benchmark_group("search");
    group.sample_size(10);
    for (name, pattern) in [("hit", "needle-0001"), ("miss", "absent-pattern"), ("count", "fox")] {
        let query = Query::new(pattern, SearchMode::Exact).unwrap();
        group.bench_function(name, |b| b.iter(|| term.search(&query, term.search_rows())));
    }
    group.finish();
}

/// Saves the last 5,000 rows of styled output and restores them.
fn snapshot(c: &mut Criterion) {
    let mut term = terminal();
    feed(
        &mut term,
        &lines(12_000, |i| {
            format!("\x1b[1;38;5;{}m{i}\x1b[0m \x1b[48;2;20;40;60mcolored\x1b[0m {}", i % 256, plain_line(i))
        }),
    );
    let saved = term.snapshot(5000);
    eprintln!("snapshot of 5000 rows: {} KB uncompressed", saved.len() / 1024);
    let mut group = c.benchmark_group("snapshot");
    group.sample_size(10);
    group.bench_function("save", |b| b.iter(|| term.snapshot(5000)));
    group.bench_function("restore", |b| {
        b.iter_batched_ref(terminal, |target| target.restore(&saved).unwrap(), BatchSize::LargeInput);
    });
    group.finish();
}

criterion_group!(benches, parse, term, reflows, search, snapshot);
criterion_main!(benches);
