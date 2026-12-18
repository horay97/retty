use std::sync::mpsc::channel;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use retty_pty::{Command, Pty, WindowSize};
use retty_session::{Options, Session, SessionEvent};
use retty_terminal::{Clipboard, ClipboardData};

const WORKLOADS: [&str; 3] = ["ascii", "sgr", "unicode"];
const LINES: usize = 50;
const COLUMNS: usize = 160;

struct NoClipboard;

impl Clipboard for NoClipboard {
    fn read(&mut self, _: bool) -> ClipboardData {
        ClipboardData::new()
    }

    fn write(&mut self, _: bool, _: ClipboardData) {}
}

/// `cat` of a workload through a pseudo-terminal: into a session, and into
/// a bare reader that only drains it, which bounds what a session can do.
fn output(c: &mut Criterion) {
    let mut group = c.benchmark_group("pty");
    group.sample_size(10).measurement_time(Duration::from_secs(20));
    for name in WORKLOADS {
        let path = retty_tests::workload::path(name);
        group.throughput(Throughput::Bytes(std::fs::metadata(&path).unwrap().len()));
        let cat = Command::new("/bin/cat").args([&path]);
        group.bench_function(format!("session/{name}"), |b| {
            b.iter(|| {
                let (sender, events) = channel();
                let options = Options { lines: LINES, columns: COLUMNS, ..Options::default() };
                let mut session = Session::new(options, Box::new(NoClipboard), move |event| {
                    if matches!(event, SessionEvent::Exited(_)) {
                        let _ = sender.send(());
                    }
                });
                assert!(session.run(&cat));
                events.recv().unwrap();
            });
        });
        group.bench_function(format!("drain/{name}"), |b| {
            b.iter(|| {
                let size = WindowSize { rows: LINES as u16, columns: COLUMNS as u16, ..WindowSize::default() };
                let pty = Pty::spawn(&cat, size, |_| {}).unwrap();
                let mut buffer = vec![0; 64 * 1024];
                loop {
                    let status = pty.status();
                    while pty.read(&mut buffer).is_ok_and(|n| n > 0) {}
                    if status.is_some() {
                        break;
                    }
                    let master = pty.master();
                    let mut fds = [rustix::event::PollFd::new(&master, rustix::event::PollFlags::IN)];
                    let _ = rustix::event::poll(&mut fds, Some(&Duration::from_millis(5).try_into().unwrap()));
                }
            });
        });
    }
    group.finish();
}

criterion_group!(benches, output);
criterion_main!(benches);
