use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use retty_input::{
    Key, KeyEvent, KeyOptions, KittyFlags, Mods, MouseAction, MouseButton, MouseEvent, MouseOptions, MouseReporter,
    SurfaceSize, encode_key, encode_paste,
};
use retty_terminal::{MouseEncoding, MouseTracking};

const EVENTS: u64 = 10_000;

fn keys(c: &mut Criterion) {
    let mut group = c.benchmark_group("key");
    group.throughput(Throughput::Elements(EVENTS));
    let text = KeyEvent { key: Key::KeyA, text: "a", unshifted: Some('a'), ..KeyEvent::default() };
    let arrow = KeyEvent { key: Key::ArrowUp, mods: Mods::CTRL | Mods::SHIFT, ..KeyEvent::default() };
    let all = KittyFlags::all();
    for (name, event, options) in [
        ("legacy-text", text, KeyOptions::default()),
        ("legacy-modified-arrow", arrow, KeyOptions::default()),
        ("kitty-text", text, KeyOptions { kitty_flags: all, ..KeyOptions::default() }),
        ("kitty-modified-arrow", arrow, KeyOptions { kitty_flags: all, ..KeyOptions::default() }),
    ] {
        group.bench_function(name, |b| {
            let mut out = Vec::with_capacity(1 << 20);
            b.iter(|| {
                out.clear();
                for _ in 0..EVENTS {
                    encode_key(black_box(&event), black_box(options), &mut out);
                }
                black_box(out.len())
            });
        });
    }
    group.finish();
}

fn mouse(c: &mut Criterion) {
    let mut group = c.benchmark_group("mouse");
    group.throughput(Throughput::Elements(EVENTS));
    let size = SurfaceSize { width: 1600, height: 1000, cell_width: 10, cell_height: 20, ..SurfaceSize::default() };
    for (name, encoding) in [("sgr-motion", MouseEncoding::Sgr), ("x10-motion", MouseEncoding::X10)] {
        let options = MouseOptions { tracking: MouseTracking::Motion, encoding, size, any_button_pressed: true };
        group.bench_function(name, |b| {
            let mut out = Vec::with_capacity(1 << 20);
            b.iter(|| {
                out.clear();
                let mut reporter = MouseReporter::default();
                for i in 0..EVENTS {
                    let event = MouseEvent {
                        action: MouseAction::Motion,
                        button: Some(MouseButton::Left),
                        x: (i % 1600) as f32,
                        y: ((i / 160) % 1000) as f32,
                        ..MouseEvent::default()
                    };
                    reporter.encode(black_box(&event), black_box(options), &mut out);
                }
                black_box(out.len())
            });
        });
    }
    group.finish();
}

fn paste(c: &mut Criterion) {
    let mut group = c.benchmark_group("paste");
    let line = "fn main() { println!(\"héllo, wörld\"); }\t// ünïcode ✓\n";
    let text = line.repeat((1 << 20) / line.len());
    group.throughput(Throughput::Bytes(text.len() as u64));
    for (name, bracketed) in [("1MiB-bracketed", true), ("1MiB-unbracketed", false)] {
        group.bench_function(name, |b| {
            let mut out = Vec::with_capacity(text.len() + 16);
            b.iter(|| {
                out.clear();
                encode_paste(black_box(&text), bracketed, &mut out);
                black_box(out.len())
            });
        });
    }
    group.finish();
}

criterion_group!(benches, keys, mouse, paste);
criterion_main!(benches);
