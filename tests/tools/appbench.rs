//! Measures the Rust window: throughput and latency through `bench_tool`
//! stamps and sink, in a 1280×800 window.
//!
//!   appbench output <workload>      throughput and CPU per MB, for a
//!                                   workload name or a `.vt` file
//!   appbench latency [keys]         key-to-pty and key-to-frame latency
//!   appbench snapshot <profile> <out.png> <script>
//!                                   a frame of `script`'s output, with the
//!                                   effects' clock stopped at 1000 s
//!   appbench idle <profile> <seconds> <script>
//!                                   `script`'s output in `profile` for a
//!                                   while, to trace the effects' frames
//!   appbench compare <a.png> <b.png> [diff.png]
//!                                   how far two frames differ
//!
//! One measurement per process, since a window's event loop runs once.
//! `bench_tool` is the one built beside `appbench`
//! (`cargo build --release --bins`).

mod measure;
mod scenarios;
use measure::{active, until};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use retty_app::{Config, FrameStage, Keyboard, Probe};
use retty_config::{Profile, Settings};
use retty_input::Key;

#[global_allocator]
static HEAP: retty_tests::heap::Counting = retty_tests::heap::Counting;

const WINDOW: (f64, f64) = (1280.0, 800.0);
const KEY_INTERVAL: Duration = Duration::from_millis(150);

/// `CLOCK_UPTIME_RAW` in nanoseconds, the clock `bench_tool` stamps with.
fn now() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &raw mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

/// CPU time of this process, user and system, in nanoseconds.
fn cpu() -> u64 {
    // SAFETY: getrusage fills the struct it is given.
    let usage = unsafe {
        let mut usage = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &raw mut usage);
        usage
    };
    let nanos = |time: libc::timeval| time.tv_sec as u64 * 1_000_000_000 + time.tv_usec as u64 * 1000;
    nanos(usage.ru_utime) + nanos(usage.ru_stime)
}

fn tool() -> PathBuf {
    let tool = std::env::current_exe().expect("appbench's path").with_file_name("bench_tool");
    assert!(tool.is_file(), "{} is missing: cargo build --release --bins", tool.display());
    tool
}

fn quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// The time of the first `label` line in `stamps`, waiting for it.
fn stamp(stamps: &Path, label: &str) -> u64 {
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(30), "timeout waiting for {label}");
        if let Ok(text) = std::fs::read_to_string(stamps)
            && let Some((complete, _)) = text.rsplit_once('\n')
            && let Some(time) = complete.lines().find_map(|line| line.strip_prefix(&format!("{label} ")))
        {
            return time.trim().parse().expect("a stamp time");
        }
        assert!(!measure::closed(), "window closed before the child reported {label}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pct(values: &[f64], q: f64) -> f64 {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    assert!(!values.is_empty(), "no samples");
    values[((q * (values.len() - 1) as f64).round() as usize).min(values.len() - 1)]
}

fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

/// Runs the window on `script` with `driver` on its own thread, and
/// returns when each frame started and was submitted.
fn run(script: String, driver: impl FnOnce(Keyboard) + Send + 'static) -> Vec<(u64, u64)> {
    run_with_frame(script, driver, |_| {})
}

fn run_with_frame(
    script: String,
    driver: impl FnOnce(Keyboard) + Send + 'static,
    mut submitted: impl FnMut(u64) + 'static,
) -> Vec<(u64, u64)> {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&frames);
    let mut started = 0;
    let frame = move |stage| match stage {
        FrameStage::Started => started = now(),
        FrameStage::Focus(_) => unreachable!(),
        FrameStage::Submitted => {
            let end = now();
            recorded.borrow_mut().push((started, end));
            submitted(end);
        }
    };
    let probe = Probe { driver: Box::new(driver), frame: Box::new(frame), snapshot: Box::new(|_| {}) };
    let command = Some(["/bin/sh", "-c", &script].map(Into::into).to_vec());
    let profile = Profile::builtin("Simple").cloned().expect("the Simple profile");
    measure::run(Config {
        command,
        workdir: None,
        size: WINDOW,
        settings: settings(),
        profile,
        store: None,
        problems: Vec::new(),
        session: None,
        restore: None,
        probe: Some(probe),
    });
    frames.take()
}

fn bell(home: &Path) {
    let stamps = home.join("stamps");
    let script = format!("sleep 1; {} stamp {} bell; printf '\\007'; sleep 1", quote(&tool()), quote(&stamps));
    let watched = stamps.clone();
    let mut delayed = false;
    let submitted = move |end: u64| {
        if !delayed && watched.exists() && (80.0..180.0).contains(&ms(end.saturating_sub(stamp(&watched, "bell")))) {
            delayed = true;
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    let frames = run_with_frame(script, |_| {}, submitted);
    assert!(stamps.exists(), "bell command did not run");
    let start = stamp(&stamps, "bell");
    let times: Vec<_> = frames.iter().filter(|(at, _)| *at >= start).map(|(_, end)| ms(end - start)).collect();
    println!("bell.frame_ms {times:.1?}");
    assert!(times.iter().any(|t| (80.0..180.0).contains(t)), "no flash frame to delay");
    assert!(times.iter().any(|t| (280.0..600.0).contains(t)), "no redraw after the delayed bell");
}

fn output(home: &Path, workload: &Path) {
    let bytes = std::fs::metadata(workload).expect("workload").len();
    assert!(bytes > 0, "empty workload");
    let stamps = home.join("stamps");
    let tool = quote(&tool());
    let script = format!(
        "{tool} stamp {stamps} start && cat {workload} && {tool} stamp {stamps} end",
        stamps = quote(&stamps),
        workload = quote(workload)
    );
    let cpu_times = Arc::new(Mutex::new((0, 0)));
    let measured = Arc::clone(&cpu_times);
    let watched = stamps.clone();
    let frames = run(script, move |_| {
        stamp(&watched, "start");
        let before = cpu();
        stamp(&watched, "end");
        *measured.lock().unwrap() = (before, cpu());
    });
    let (start, end) = (stamp(&stamps, "start"), stamp(&stamps, "end"));
    let (before, after) = *cpu_times.lock().unwrap();
    let size = bytes as f64 / f64::from(1 << 20);
    assert!(end > start && after > before, "incomplete output measurement");
    let seconds = (end - start) as f64 / 1e9;
    let name = workload.file_stem().unwrap_or_default().to_string_lossy();
    let drawn = frames.iter().filter(|&&(_, submitted)| (start..=end).contains(&submitted)).count();
    assert!(drawn > 0, "no output frames submitted");
    println!("output.{name}.throughput {:.2} MB/s", size / seconds);
    println!("output.{name}.cpu_per_mb {:.2} ms/MB", ms(after - before) / size);
    println!("output.{name}.fps {:.1} frames/s", drawn as f64 / seconds);
}

fn latency(home: &Path, keys: usize) {
    let stamps = home.join("stamps");
    let sink = home.join("sink.txt");
    let script = format!("{} sink {} {keys} {}", quote(&tool()), quote(&sink), quote(&stamps));
    assert!(keys > 0, "latency needs at least one key");
    measure::enable_metal();
    let results = Arc::new(Mutex::new(Vec::new()));
    let recorded = results.clone();
    let watched = sink.clone();
    run(script, move |keyboard| {
        stamp(&stamps, "ready");
        until(&keyboard, "focus", |s| s.focused && measure::submitted() != 0);
        for i in 0..keys {
            let marker = format!("key-{i:08}");
            let before = keyboard.inspect().unwrap().frames;
            let sent = now();
            assert!(keyboard.press(Key::KeyA, "a"));
            let frame = measure::first_frame(&keyboard, &marker, before);
            let recv = stamp(&watched, &format!("recv-{i}"));
            let times = frame.map(|n| (measure::submitted_at(n), measure::display(n)));
            if let Some((submitted, shown)) = times {
                assert!(
                    sent <= recv && recv <= submitted && submitted <= shown,
                    "invalid event order {sent} {recv} {submitted} {shown}"
                );
            }
            recorded.lock().unwrap().push((ms(recv - sent), times.map(|(a, b)| [ms(a - sent), ms(b - sent)])));
            std::thread::sleep(KEY_INTERVAL.saturating_sub(Duration::from_nanos(now() - sent)));
        }
        keyboard.quit();
    });
    let results = results.lock().unwrap();
    assert_eq!(results.len(), keys);
    assert_eq!(std::fs::read_to_string(sink).unwrap().lines().count(), keys);
    measure::stats("latency.key_to_pty", &results.iter().map(|r| r.0).collect::<Vec<_>>());
    let frames: Vec<[f64; 2]> = results.iter().filter_map(|r| r.1).collect();
    for (i, label) in ["submitted", "presented"].iter().enumerate() {
        measure::stats(&format!("latency.key_to_{label}"), &frames.iter().map(|r| r[i]).collect::<Vec<_>>());
    }
    println!("latency.unattributed {}", keys - frames.len());
}

/// A snapshot step: an action by its settings name, `move:X,Y` to move the
/// pointer to window pixels, `press` and `release` of the left button,
/// `rpress` and `rrelease` of the right, `type:TEXT` to enter text, or
/// `wait:MS` to pause.
enum Step {
    Run(retty_model::Action),
    Move(f64, f64),
    Cell(f64, f64),
    Expect(String),
    Selected(String),
    Button(bool),
    Right(bool),
    Type(String),
    Wait(u64),
}

impl Step {
    fn parse(step: &str) -> Self {
        match step {
            "press" => return Self::Button(true),
            "release" => return Self::Button(false),
            "rpress" => return Self::Right(true),
            "rrelease" => return Self::Right(false),
            _ => {}
        }
        if let Some(ms) = step.strip_prefix("wait:") {
            return Self::Wait(ms.parse().expect("milliseconds"));
        }
        if let Some(text) = step.strip_prefix("type:") {
            return Self::Type(text.to_owned());
        }
        if let Some(text) = step.strip_prefix("selected:") {
            return Self::Selected(text.into());
        }
        if let Some(text) = step.strip_prefix("expect:") {
            return Self::Expect(text.into());
        }
        if let Some((x, y)) = step.strip_prefix("cell:").and_then(|at| at.split_once(',')) {
            return Self::Cell(x.parse().unwrap(), y.parse().unwrap());
        }
        if let Some((x, y)) = step.strip_prefix("move:").and_then(|at| at.split_once(',')) {
            return Self::Move(x.parse().expect("a pixel"), y.parse().expect("a pixel"));
        }
        let parsed =
            toml::from_str::<std::collections::BTreeMap<String, retty_model::Action>>(&format!("a = {step:?}"));
        Self::Run(parsed.unwrap_or_else(|error| panic!("no action {step}: {error}"))["a"])
    }
}

/// Draws `script`'s output in `profile`, in the system font
/// `APPBENCH_SYSTEM_FONT` when set, once it stamps `ready`, and saves the
/// frame to `out`.
fn snapshot(home: &Path, profile: &str, out: &Path, script: &str, actions: &[String]) {
    let steps: Vec<Step> = actions.iter().map(|step| Step::parse(step)).collect();
    let mut profile = Profile::builtin(profile).cloned().unwrap_or_else(|| panic!("no built-in profile {profile}"));
    if let Ok(family) = std::env::var("APPBENCH_SYSTEM_FONT") {
        profile.font.source = retty_config::FontSource::System;
        profile.font.name = family;
    }
    let stamps = home.join("stamps");
    let script = format!("{script}\n[ $? -eq 0 ] && exec {} sync {}", quote(&tool()), quote(&stamps));
    let (done, finished) = std::sync::mpsc::channel();
    let out = out.to_owned();
    let save = move |snapshot: retty_app::Snapshot| {
        image::RgbaImage::from_raw(snapshot.width, snapshot.height, snapshot.rgba)
            .expect("a whole frame")
            .save(&out)
            .expect("the snapshot saved");
        let _ = done.send(());
    };
    let driver = move |keyboard: Keyboard| {
        stamp(&stamps, "ready");
        until(&keyboard, "focused frame", |s| s.focused && measure::submitted() > 0);
        for step in steps {
            let ok = match step {
                Step::Run(action) => keyboard.run(action),
                Step::Selected(text) => {
                    assert_eq!(active(&keyboard.inspect().unwrap()).selected.as_ref(), Some(&text));
                    continue;
                }
                Step::Expect(text) => {
                    until(&keyboard, &text, |s| active(s).frame.contains(&text));
                    continue;
                }
                Step::Cell(x, y) => measure::point(&keyboard, &keyboard.inspect().unwrap(), x, y),
                Step::Move(x, y) => keyboard.move_pointer(x, y),
                Step::Button(pressed) => keyboard.left_button(pressed),
                Step::Right(pressed) => keyboard.right_button(pressed),
                Step::Type(text) => keyboard.type_text(&text),
                Step::Wait(ms) => {
                    std::thread::sleep(Duration::from_millis(ms));
                    continue;
                }
            };
            assert!(ok, "snapshot action failed");
            keyboard.inspect().expect("snapshot action was not processed");
        }
        if let Ok(delay) = std::env::var("APPBENCH_SETTLE_MS") {
            std::thread::sleep(Duration::from_millis(delay.parse().expect("milliseconds")));
        }
        assert!(keyboard.snapshot(1000.0));
        finished.recv_timeout(Duration::from_secs(10)).expect("snapshot did not finish");
        keyboard.quit();
    };
    let probe = Probe { driver: Box::new(driver), frame: Box::new(|_| {}), snapshot: Box::new(save) };
    let command = Some(["/bin/sh", "-c", &script].map(Into::into).to_vec());
    let session = std::env::var_os("APPBENCH_SESSION").map(retty_config::SessionStore::new);
    measure::run(Config {
        command,
        workdir: None,
        size: WINDOW,
        settings: settings(),
        profile,
        store: None,
        problems: std::env::var("APPBENCH_PROBLEMS")
            .map(|text| text.split(';').map(str::to_owned).collect())
            .unwrap_or_default(),
        session: session.clone(),
        restore: session.and_then(|session| session.load().0),
        probe: Some(probe),
    });
}

/// Shows `script`'s output in `profile` for `seconds`, then quits.
fn idle(profile: &str, seconds: u64, script: &str) {
    let profile = Profile::builtin(profile).cloned().unwrap_or_else(|| panic!("no built-in profile {profile}"));
    let driver = move |keyboard: Keyboard| {
        until(&keyboard, "focused frame", |s| s.focused && measure::submitted() > 0);
        std::thread::sleep(Duration::from_secs(seconds));
        keyboard.quit();
    };
    let probe = Probe { driver: Box::new(driver), frame: Box::new(|_| {}), snapshot: Box::new(|_| {}) };
    let command = Some(["/bin/sh", "-c", script].map(Into::into).to_vec());
    measure::run(Config {
        command,
        workdir: None,
        size: WINDOW,
        settings: settings(),
        profile,
        store: None,
        problems: Vec::new(),
        session: None,
        restore: None,
        probe: Some(probe),
    });
}

/// Prints how far two frames of the same size differ: the mean absolute
/// difference of the channels, and the share of pixels whose largest
/// channel difference exceeds 16 levels; writes the differences, scaled up
/// four times, to `diff` when given.
fn compare(a: &Path, b: &Path, diff: Option<&Path>) {
    let (a, b) =
        (image::open(a).expect("the first frame").to_rgb8(), image::open(b).expect("the second frame").to_rgb8());
    assert_eq!(a.dimensions(), b.dimensions(), "frames of different sizes");
    let mut total = 0u64;
    let mut far = 0u64;
    let mut out = image::RgbImage::new(a.width(), a.height());
    for ((x, y, pa), pb) in a.enumerate_pixels().zip(b.pixels()) {
        let deltas = [0, 1, 2].map(|c| pa[c].abs_diff(pb[c]));
        total += deltas.iter().map(|&d| u64::from(d)).sum::<u64>();
        far += u64::from(deltas.iter().any(|&d| d > 16));
        out.put_pixel(x, y, image::Rgb(deltas.map(|d| d.saturating_mul(4))));
    }
    let pixels = u64::from(a.width()) * u64::from(a.height());
    println!(
        "mean {:.2} levels, far {:.2}% of pixels",
        total as f64 / (pixels * 3) as f64,
        100.0 * far as f64 / pixels as f64
    );
    if let Some(diff) = diff {
        out.save(diff).expect("the difference saved");
    }
    let limit: f64 = std::env::var("APPBENCH_MAX_DIFF_PERCENT").map_or(0.0, |v| v.parse().expect("diff percentage"));
    assert!((0.0..=100.0).contains(&limit));
    assert!(100.0 * far as f64 / pixels as f64 <= limit, "image difference exceeds {limit}%");
}

/// The default settings, without the status bar when `APPBENCH_STATUS_BAR`
/// is `hidden`.
fn settings() -> Settings {
    let mut settings = Settings::default();
    settings.bell.audible = false;
    settings.window.allow_resize = std::env::var_os("APPBENCH_ALLOW_RESIZE").is_some();
    settings.tabs.restore_scrollback = std::env::var_os("APPBENCH_RESTORE_SCROLLBACK").is_some();
    settings.window.menu_bar = std::env::var_os("APPBENCH_MENU_BAR").is_some();
    if let Ok(bar) = std::env::var("APPBENCH_STATUS_BAR") {
        settings.status_bar.classic_tabs = bar == "classic";
        if bar == "hidden" {
            settings.status_bar.position = retty_config::StatusBarPosition::Hidden;
        }
    }
    settings
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let home =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("appbench-{}-{}", std::process::id(), now()));
    std::fs::create_dir_all(&home).expect("a scratch directory");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["output", workload] if retty_tests::workload::NAMES.contains(&workload) => {
            output(&home, &retty_tests::workload::path(workload));
        }
        ["output", workload] => output(&home, Path::new(workload)),
        ["bell"] => bell(&home),
        ["latency"] => latency(&home, 40),
        ["latency", keys] => latency(&home, keys.parse().expect("a key count")),
        ["idle", profile, seconds, script] => idle(profile, seconds.parse().expect("seconds"), script),
        ["compare", a, b] => compare(Path::new(a), Path::new(b), None),
        ["compare", a, b, diff] => compare(Path::new(a), Path::new(b), Some(Path::new(diff))),
        ["snapshot", profile, out, script, ref actions @ ..] => {
            let actions: Vec<String> = actions.iter().map(|action| (*action).to_owned()).collect();
            snapshot(&home, profile, Path::new(out), script, &actions);
        }
        [name, ref rest @ ..] if scenarios::NAMES.contains(&name) => scenarios::run(&home, name, rest),
        _ => panic!(
            "usage: appbench output <workload> | latency [keys] | bell | snapshot <profile> <out.png> <script> [action | move:X,Y | press | release | rpress | rrelease | type:TEXT ...] | idle <profile> <seconds> <script> | compare <a.png> <b.png> [diff.png] | scenarios {:?} (profiles [name], multi-output [2|4|8], loaded-latency [keys] [2|4|8])",
            scenarios::NAMES
        ),
    }
    let _ = std::fs::remove_dir_all(&home);
}
