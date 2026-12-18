use super::{ms, now, pct};
use retty_app::{
    Config, FrameStage, Keyboard,
    probe::{PaneState, State},
};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn measure_metal();
    fn mark_frame(frame: u64);
    fn presented(frame: u64) -> u64;
    fn gpu_time(frame: u64) -> u64;
}

static METAL: AtomicBool = AtomicBool::new(false);
static SERIAL: AtomicU64 = AtomicU64::new(0);
static SUBMITTED: AtomicU64 = AtomicU64::new(0);
static CLOSED: AtomicBool = AtomicBool::new(false);
static LOST: AtomicBool = AtomicBool::new(false);
static FOCUS_LOSS_ALLOWED: AtomicBool = AtomicBool::new(false);
/// When each frame was submitted, by its number.
static SUBMITS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

pub fn enable_metal() {
    unsafe {
        measure_metal();
    }
    METAL.store(true, SeqCst);
}

/// The scenario opens windows of its own, which take the focus.
pub fn allow_focus_loss() {
    FOCUS_LOSS_ALLOWED.store(true, SeqCst);
}

pub fn closed() -> bool {
    CLOSED.load(SeqCst)
}

pub fn serial() -> u64 {
    SERIAL.load(SeqCst)
}

pub fn submitted() -> u64 {
    SUBMITTED.load(SeqCst)
}

/// The first frame that showed `marker`, or `None` when more than one
/// frame started since `before`, the frame count of a state without it.
pub fn first_frame(k: &Keyboard, marker: &str, mut before: u64) -> Option<u64> {
    let start = Instant::now();
    loop {
        let s = k.inspect().expect("window closed while waiting for echo");
        if active(&s).frame.contains(marker) {
            return (s.frames == before + 1).then_some(s.frames);
        }
        before = s.frames;
        assert!(start.elapsed() < Duration::from_secs(8), "timeout waiting for {marker}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// When frame `n` was submitted, waiting for it.
pub fn submitted_at(n: u64) -> u64 {
    let start = Instant::now();
    loop {
        if let Some(&(_, at)) = SUBMITS.lock().unwrap().iter().rev().find(|(frame, _)| *frame == n) {
            return at;
        }
        assert!(start.elapsed() < Duration::from_secs(2), "frame {n} was not submitted");
        thread::sleep(Duration::from_millis(1));
    }
}

pub fn display(n: u64) -> u64 {
    let start = Instant::now();
    loop {
        let at = unsafe { presented(n) };
        if at > 0 {
            return at;
        }
        assert!(start.elapsed() < Duration::from_secs(2), "no Metal presentation for frame {n}");
        thread::sleep(Duration::from_millis(1));
    }
}

pub fn gpu(n: u64) -> f64 {
    ms(unsafe { gpu_time(n) })
}

pub fn stats(name: &str, values: &[f64]) {
    println!("{name}.samples {} p50 {:.3} ms p95 {:.3} ms", values.len(), pct(values, 0.5), pct(values, 0.95));
}

pub fn active(s: &State) -> &PaneState {
    s.panes.iter().find(|p| p.id == s.active).expect("active pane")
}

pub fn point(k: &Keyboard, s: &State, x: f64, y: f64) -> bool {
    let origin = active(s).placement.origin;
    k.move_pointer(
        (origin.0 as f64 + s.cell.0 as f64 * x) * s.scale.0,
        (origin.1 as f64 + s.cell.1 as f64 * y) * s.scale.1,
    )
}

pub fn until(k: &Keyboard, what: &str, ready: impl Fn(&State) -> bool) -> State {
    let start = Instant::now();
    loop {
        let s = k.inspect().expect("window closed or unresponsive");
        if ready(&s) {
            return s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "timeout waiting for {what}, tabs {} panes {} active {:?} grid {:?} title {:?}",
            s.tabs,
            s.panes.len(),
            s.active,
            active(&s).grid,
            active(&s).title
        );
        thread::sleep(Duration::from_millis(2));
    }
}

pub fn run(mut config: Config) {
    let (started, watch) = mpsc::channel::<()>();
    let (stopped, exit) = mpsc::channel::<()>();
    thread::spawn(move || {
        if watch.recv_timeout(Duration::from_secs(30)).is_err()
            || (watch.recv().is_ok() && exit.recv_timeout(Duration::from_secs(15)).is_err())
        {
            eprintln!("appbench window failed to start or stop");
            std::process::exit(1);
        }
    });
    let probe = config.probe.as_mut().unwrap();
    let frame = std::mem::replace(&mut probe.frame, Box::new(|_| {}));
    let mut observer = frame;
    let mut focused = false;
    probe.frame = Box::new(move |stage| {
        match stage {
            FrameStage::Focus(value) => {
                if focused && !value {
                    LOST.store(true, SeqCst);
                }
                focused = value;
                return;
            }
            FrameStage::Started => {
                let n = SERIAL.fetch_add(1, SeqCst) + 1;
                if METAL.load(SeqCst) {
                    unsafe {
                        mark_frame(n);
                    }
                }
            }
            FrameStage::Submitted => {
                let at = now();
                SUBMITTED.store(at, SeqCst);
                SUBMITS.lock().unwrap().push((serial(), at));
            }
        }
        observer(stage);
    });
    let driver = std::mem::replace(&mut probe.driver, Box::new(|_| {}));
    let (tx, rx) = mpsc::channel();
    probe.driver = Box::new(move |k| {
        let _ = started.send(());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver(k.clone())));
        if result.is_err() {
            k.quit();
        }
        let _ = tx.send(result);
        let _ = started.send(());
    });
    retty_app::run(config);
    CLOSED.store(true, SeqCst);
    let _ = stopped.send(());
    assert!(!LOST.load(SeqCst) || FOCUS_LOSS_ALLOWED.load(SeqCst), "benchmark invalid: window lost focus");
    if let Err(payload) = rx.recv_timeout(Duration::from_secs(12)).expect("driver did not finish") {
        std::panic::resume_unwind(payload);
    }
}
