//! Runs the pinned esctest through `vt_bridge`, a real pseudo-terminal and
//! the engine: `cargo test --release --test conformance [-- <regex>]`.
//! The log, the inputs of failed cases and `results.txt` go under
//! `target/conformance/<UTC time>`. It fails on any failed test, and on an
//! empty or incomplete run.

use std::fmt::Write;
use std::path::Path;
use std::process::{Command, ExitCode};

const ESCTEST: &str = "2798f12149a19c3295e9b4853ab2da4b2eff1b2b";

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join(format!("third_party/esctest2-{ESCTEST}/esctest/esctest.py"));
    if !source.is_file() {
        eprintln!("missing the pinned esctest: {}; see README.md", source.display());
        return ExitCode::from(2);
    }
    let filter = std::env::args().skip(1).find(|arg| !arg.starts_with("--")).unwrap_or_else(|| ".*".into());
    let time = Command::new("date").args(["-u", "+%Y%m%d-%H%M%S"]).output().expect("date").stdout;
    let output = root.join("target/conformance").join(String::from_utf8_lossy(&time).trim());
    let cases = output.join("cases");
    std::fs::create_dir_all(&cases).expect("the output folder");
    let log = output.join("esctest.log");
    let runner = std::fs::File::create(output.join("runner.log")).expect("the runner log");
    let status = Command::new(env!("CARGO_BIN_EXE_vt_bridge"))
        .arg(output.join("terminal.vt"))
        .arg("python3")
        .arg(&source)
        .args(["--expected-terminal=xterm", "--xterm-checksum=411", "--xterm-reverse-wrap=411", "--max-vt-level=5"])
        .args(["--timeout=0.2", "--no-print-logs"])
        .arg(format!("--logfile={}", log.display()))
        .arg(format!("--test-case-dir={}", cases.display()))
        .arg(format!("--include={filter}"))
        .stdout(runner.try_clone().expect("the runner log"))
        .stderr(runner)
        .status()
        .expect("vt_bridge");

    let content = std::fs::read_to_string(&log).unwrap_or_default();
    let counts = content.lines().find(|line| line.contains(" passed, ")).map(|line| {
        let numbers: Vec<u32> = line.split_whitespace().filter_map(|word| word.parse().ok()).collect();
        (numbers[0], numbers[1], numbers[2])
    });
    let failures: Vec<&str> =
        content.lines().filter_map(|line| line.strip_prefix("*** TEST ")?.strip_suffix(" FAILED:")).collect();

    let mut report = format!("esctest {ESCTEST}, filter {filter}\n");
    match counts {
        Some((passed, known, failed)) => {
            let _ = writeln!(report, "{passed} passed, {known} known bugs or skipped, {failed} failed");
        }
        None => report += "no tally: the run did not finish\n",
    }
    let mut groups: Vec<&str> = failures.iter().filter_map(|test| test.split('.').next()).collect();
    groups.sort_unstable();
    groups.dedup();
    for group in groups {
        let count = failures.iter().filter(|test| test.starts_with(&format!("{group}."))).count();
        let _ = writeln!(report, "  {group}: {count}");
    }
    for test in &failures {
        let _ = writeln!(report, "FAILED {test}");
    }
    if !status.success() {
        let _ = writeln!(report, "vt_bridge exited with {status}");
    }
    std::fs::write(output.join("results.txt"), &report).expect("the results");
    print!("{report}");
    println!("logs and input traces: {}", output.display());
    let passed = counts.is_some_and(|(passed, _, failed)| passed > 0 && failed == 0);
    if status.success() && passed && failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
