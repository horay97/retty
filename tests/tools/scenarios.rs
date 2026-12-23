use super::*;
use retty_app::probe::{PaneState, State};
use retty_config::SessionStore;
use retty_model::{
    Action::{self, *},
    PaneId,
};
use retty_tests::heap;
use std::{process::Command, thread};

pub const NAMES: &[&str] = &[
    "split",
    "tabs",
    "multi-output",
    "background",
    "resize",
    "lifecycle",
    "leaks",
    "close",
    "close-confirm",
    "restore",
    "startup",
    "scroll",
    "search",
    "selection",
    "paste",
    "graphics",
    "profiles",
    "visual",
    "zoom",
    "split-resize",
    "loaded-latency",
    "pointer",
    "ime",
    "wheel",
    "paste-confirm",
    "progress",
    "deep-press",
    "hide-pointer",
];

fn action(k: &Keyboard, a: Action) {
    assert!(k.run(a), "failed to send {a:?}");
}

fn send(k: &Keyboard, line: &str) {
    assert!(k.type_text(&format!("{line}\r")));
}

fn marked(p: &PaneState, name: &str) -> bool {
    p.pid.is_some_and(|pid| p.title == format!("{name}-{pid}") && (!p.visible || p.frame.contains(&p.title)))
}

fn wait(k: &Keyboard, name: &str) -> State {
    until(k, name, |s| marked(active(s), name))
}

fn create(k: &Keyboard, a: Action) -> State {
    let old = k.inspect().unwrap();
    action(k, a);
    until(k, "new PTY", |s| {
        !old.panes.iter().any(|p| p.id == s.active)
            && s.active != old.active
            && active(s).visible
            && marked(active(s), "ready")
    })
}

fn switch(k: &Keyboard, a: Action) -> State {
    let old = k.inspect().unwrap().active;
    action(k, a);
    until(k, "switch", |s| s.active != old && active(s).visible)
}

fn route(k: &Keyboard, label: &str) {
    let before = k.inspect().unwrap();
    send(k, label);
    let after = wait(k, label);
    assert_eq!(before.active, after.active);
    for p in before.panes.iter().filter(|p| p.id != before.active) {
        assert_eq!(after.panes.iter().find(|q| q.id == p.id).unwrap().title, p.title);
    }
}

fn size(k: &Keyboard, s: &State) {
    let p = active(s);
    assert_eq!(p.grid, p.placement.grid);
    send(k, "size");
    wait(k, &format!("size-{}-{}", p.grid.0, p.grid.1));
}

fn layout(s: &State, count: usize) {
    let panes: Vec<_> = s.panes.iter().filter(|p| p.visible).collect();
    assert_eq!(panes.len(), count);
    for (i, p) in panes.iter().enumerate() {
        let [x, y, w, h] = p.placement.clip;
        assert!(w > 0 && h > 0);
        for q in &panes[..i] {
            let [a, b, c, d] = q.placement.clip;
            assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
            assert_ne!(p.pid, q.pid);
        }
    }
}

fn split(k: &Keyboard, initial: &State) {
    let mut times = Vec::new();
    for a in [SplitRight, SplitDown] {
        let at = now();
        let s = create(k, a);
        times.push(ms(now() - at));
        layout(&s, times.len() + 1);
        size(k, &s);
        route(k, &format!("pane{}", times.len()));
    }
    measure::stats("split.open", &times);
    let s = switch(k, FocusUp);
    let grid = active(&s).grid;
    let at = now();
    action(k, ResizeDown);
    let s = until(k, "pane resize", |s| active(s).grid != grid);
    size(k, &s);
    println!("split.resize_ack {:.3} ms", ms(now() - at));
    let s = switch(k, FocusLeft);
    assert_eq!(s.active, initial.active);
    route(k, "left");
    action(k, ClosePane);
    until(k, "pane closed", |s| s.active != initial.active);
    action(k, ReopenClosed);
    let s = until(k, "pane reopened", |s| s.active == initial.active && marked(active(s), "left"));
    assert_eq!(active(&s).pid, active(initial).pid);
    layout(&s, 3);
}

fn tabs(k: &Keyboard, initial: &State) {
    route(k, "first");
    let at = now();
    let second = create(k, NewTab);
    println!("tab.open {:.3} ms", ms(now() - at));
    route(k, "second");
    let mut times = Vec::new();
    for i in 0..12 {
        let at = now();
        let s = switch(k, if i % 2 == 0 { PreviousTab } else { NextTab });
        let (expected, word) = if i % 2 == 0 { (initial, "first") } else { (&second, "second") };
        assert_eq!(s.active, expected.active);
        layout(&s, 1);
        route(k, &format!("{word}{i}"));
        times.push(ms(now() - at));
    }
    measure::stats("tab.switch_and_echo", &times);
    action(k, CloseTab);
    until(k, "tab closed", |s| s.tabs == 1 && s.active == initial.active);
    action(k, ReopenClosed);
    let s = until(k, "tab reopened", |s| s.tabs == 2 && s.active == second.active);
    assert_eq!(active(&s).pid, active(&second).pid);
    assert!(marked(active(&s), "second11"));
}

fn focus(k: &Keyboard, id: PaneId) -> State {
    let mut s = k.inspect().unwrap();
    for _ in 0..s.panes.len() {
        if s.active == id {
            return s;
        }
        s = switch(k, NextPane);
    }
    panic!("cannot focus {id:?}");
}

fn burst(k: &Keyboard, home: &Path, count: usize, background: bool) {
    let s = if background {
        let s = create(k, NewTab);
        let before = cpu();
        thread::sleep(Duration::from_secs(1));
        println!("background.idle_cpu {:.3} ms/s", ms(cpu() - before));
        s
    } else {
        grow(k, count)
    };
    for p in &s.panes {
        if !background {
            size(k, &focus(k, p.id));
        }
        send(k, "burst");
        until(k, "armed writer", |s| home.join(format!("armed-{}", active(s).pid.unwrap())).is_file());
        if background {
            switch(k, NextTab);
        }
    }
    let at = now();
    let before = cpu();
    let frames = measure::serial();
    std::fs::write(home.join("go"), []).unwrap();
    let s = until(k, "all writers", |s| s.panes.len() == count && s.panes.iter().all(|p| marked(p, "done")));
    let elapsed = ms(now() - at);
    println!(
        "writers.{count} {:.2} MiB/s cpu {:.2} ms/MiB frames {}",
        count as f64 * 1000. / elapsed,
        ms(cpu() - before) / count as f64,
        measure::serial() - frames
    );
    if background {
        layout(&s, 1);
        switch(k, NextTab);
        wait(k, "done");
    }
}

fn grow(k: &Keyboard, count: usize) -> State {
    let mut s = k.inspect().unwrap();
    while s.panes.len() < count {
        let largest = s.panes.iter().max_by_key(|p| p.grid.0 * p.grid.1).unwrap();
        focus(k, largest.id);
        s = create(k, if largest.grid.1 >= largest.grid.0 * 2 { SplitRight } else { SplitDown });
    }
    layout(&s, count);
    s
}

fn pane(s: &State, id: PaneId) -> &PaneState {
    s.panes.iter().find(|p| p.id == id).expect("pane")
}

fn label(k: &Keyboard, count: usize) -> Vec<(PaneId, String)> {
    let s = grow(k, count);
    s.panes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            focus(k, p.id);
            let name = format!("pane{i}");
            route(k, &name);
            (p.id, name)
        })
        .collect()
}

fn reflowed(s: &State) -> bool {
    s.panes.iter().all(|p| !p.visible || (p.grid == p.placement.grid && p.grid == p.drawn))
}

fn kept(s: &State, labels: &[(PaneId, String)]) {
    layout(s, labels.len());
    for (id, name) in labels {
        assert!(marked(pane(s, *id), name), "{name} lost its output");
    }
}

fn sizes(k: &Keyboard, labels: &[(PaneId, String)]) {
    for (id, _) in labels {
        size(k, &focus(k, *id));
    }
}

fn zoom(k: &Keyboard) {
    let labels = label(k, 3);
    let initial = k.inspect().unwrap().cell;
    let mut times = Vec::new();
    for a in [ZoomIn; 4].into_iter().chain([ZoomOut; 8]).chain([ZoomReset]) {
        let old = k.inspect().unwrap().cell;
        let at = now();
        action(k, a);
        let s = until(k, "zoom reflow", |s| s.cell != old && reflowed(s));
        times.push(ms(now() - at));
        kept(&s, &labels);
    }
    measure::stats("zoom.reflow", &times);
    assert_eq!(k.inspect().unwrap().cell, initial);
    sizes(k, &labels);
}

fn split_resize(k: &Keyboard) {
    let labels = label(k, 4);
    let mut times = Vec::new();
    for i in (0..10).chain((0..10).rev().skip(1)) {
        let old = k.inspect().unwrap();
        let at = now();
        assert!(k.resize(1200 - i * 50, 760 - i * 24));
        let s = until(k, "split reflow", |s| {
            reflowed(s) && s.panes.iter().any(|p| p.placement.grid != pane(&old, p.id).placement.grid)
        });
        times.push(ms(now() - at));
        kept(&s, &labels);
    }
    measure::stats("split_resize.reflow", &times);
    sizes(k, &labels);
}

/// The middle of `p` in window pixels.
fn center(s: &State, p: &PaneState) -> (f64, f64) {
    let [x, y, w, h] = p.placement.clip.map(f64::from);
    ((x + w / 2.0) * s.scale.0, (y + h / 2.0) * s.scale.1)
}

/// Clicks focus panes, and dragging the border between them resizes both.
fn pointer(k: &Keyboard) {
    let left = k.inspect().unwrap().active;
    let right = create(k, SplitRight).active;
    let mut times = Vec::new();
    for (target, label) in [(left, "clickedLeft"), (right, "clickedRight"), (left, "clickedAgain")] {
        let s = k.inspect().unwrap();
        let (x, y) = center(&s, pane(&s, target));
        let at = now();
        assert!(k.move_pointer(x, y) && k.left_button(true) && k.left_button(false));
        until(k, "click focus", |s| s.active == target);
        times.push(ms(now() - at));
        route(k, label);
    }
    measure::stats("pointer.click_focus", &times);
    let s = k.inspect().unwrap();
    let (l, r) = (pane(&s, left), pane(&s, right));
    let border = f64::from(l.placement.clip[0] + l.placement.clip[2] + r.placement.clip[0]) / 2.0;
    let (y, widths) = (center(&s, l).1, (l.grid.1, r.grid.1));
    assert!(k.move_pointer(border * s.scale.0, y) && k.left_button(true));
    let at = now();
    for step in 1..=10 {
        assert!(k.move_pointer((border + f64::from(step) * 20.0) * s.scale.0, y));
    }
    assert!(k.left_button(false));
    let s =
        until(k, "border drag", |s| pane(s, left).grid.1 > widths.0 && pane(s, right).grid.1 < widths.1 && reflowed(s));
    println!("pointer.drag_reflow {:.3} ms", ms(now() - at));
    layout(&s, 2);
    for id in [left, right] {
        assert!(pane(&s, id).selected.is_none(), "the drag selected text");
        size(k, &focus(k, id));
    }
}

/// The input method is told where the cursor is: in the active pane, and
/// in the status bar while a prompt is open.
fn ime(k: &Keyboard) {
    let window = |s: &State, x: u32, y: u32| {
        let corner = |x: u32, y: u32| ((f64::from(x) * s.scale.0).round(), (f64::from(y) * s.scale.1).round());
        let ((left, top), (right, bottom)) = (corner(x, y), corner(x + s.cell.0, y + s.cell.1));
        [left, top, right - left, bottom - top]
    };
    let at_cursor = |s: &State| {
        let p = active(s);
        let (column, line) = (p.cursor.0.min(p.grid.1 - 1) as u32, p.cursor.1 as u32);
        let expected = window(s, p.placement.origin.0 + column * s.cell.0, p.placement.origin.1 + line * s.cell.1);
        s.ime.is_some_and(|area| area.iter().zip(expected).all(|(&a, e)| (f64::from(a) - e).abs() <= 1.0))
    };
    until(k, "input method at the cursor", at_cursor);
    send(k, "prompt");
    let s = until(k, "input method after the prompt", |s| {
        marked(active(s), "prompt") && active(s).cursor.0 == 9 && at_cursor(s)
    });
    let left = s.ime.unwrap();
    let s = create(k, SplitRight);
    let s = until(k, "input method in the new pane", |n| n.active == s.active && at_cursor(n));
    assert!(s.ime.unwrap()[0] > left[0], "the right pane's cursor is right of the left one's");
    action(k, Find);
    let bar = |s: &State| {
        let bottom = s.panes.iter().map(|p| p.placement.clip[1] + p.placement.clip[3]).max().unwrap();
        (f64::from(bottom - s.cell.1) * s.scale.1).round()
    };
    let s = until(k, "input method in the prompt", |s| s.ime.is_some_and(|a| (f64::from(a[1]) - bar(s)).abs() <= 1.0));
    let empty = s.ime.unwrap();
    let step = f64::from(s.cell.0) * s.scale.0;
    for (text, typed) in [("ab", 2.0), ("c", 3.0)] {
        assert!(k.type_text(text));
        until(k, "input method after typing", |s| {
            s.ime.is_some_and(|a| {
                a[1] == empty[1] && (f64::from(a[0]) - f64::from(empty[0]) - typed * step).abs() <= 1.0
            })
        });
    }
    println!("ime.ok");
}

/// A wheel or swipe across reaches a program that takes the mouse as
/// buttons 6 and 7, and does nothing otherwise. A slow notch, which macOS
/// reports as a tenth of a line, still scrolls a full notch, also right
/// after a fast one the other way.
fn wheel(k: &Keyboard) {
    let s = k.inspect().unwrap();
    let (x, y) = center(&s, active(&s));
    assert!(k.move_pointer(x, y));
    assert!(k.tilt(1.0) && k.swipe(-4.0 * f64::from(s.cell.0) * s.scale.0, 0.0));
    send(k, "plain");
    let s = wait(k, "plain");
    assert_eq!(active(&s).scroll, 0, "scrolling across moved the view");
    send(k, "mouse");
    wait(k, "mouse");
    let (cell, scale) = (s.cell, s.scale);
    let across = 3.4 * f64::from(cell.0) * scale.0;
    assert!(k.tilt(1.0) && k.tilt(-1.0));
    assert!(k.scroll(0.1) && k.scroll(-0.1));
    assert!(k.scroll(1.3) && k.scroll(-0.1));
    assert!(k.swipe(across, across * 20f64.to_radians().tan()));
    assert!(k.swipe(f64::from(cell.0) * scale.0, 2.4 * f64::from(cell.1) * scale.1));
    send(k, "");
    wait(k, "wheel-66-66-66-67-67-67-64-64-64-65-65-65-64-64-64-65-65-65-66-66-66-64-64");
    println!("wheel.ok");
}

/// A paste that could run commands waits in the confirmation dialog:
/// Return sends it, Esc drops it, and a safe paste does not ask.
fn paste_confirm(k: &Keyboard) {
    let asking = |s: &State| s.confirming.as_deref().is_some_and(|c| c.starts_with("Paste"));
    assert!(k.paste("confirmed\n".into()));
    until(k, "paste confirmation", asking);
    send(k, "typed");
    thread::sleep(Duration::from_millis(200));
    let s = k.inspect().unwrap();
    assert!(asking(&s) && marked(active(&s), "ready"), "the pane got input behind the dialog");
    assert!(k.answer(true));
    wait(k, "confirmed");
    assert!(k.paste("dropped\n".into()));
    until(k, "second confirmation", asking);
    assert!(k.answer(false));
    until(k, "dismissed", |s| s.confirming.is_none());
    assert!(k.paste("kept".into()));
    assert!(k.inspect().unwrap().confirming.is_none(), "a safe paste asked");
    send(k, "");
    wait(k, "kept");
    println!("paste-confirm.ok");
}

/// OSC 9;4 shows a bar on the pane that sent it, which sweeps while busy,
/// redraws only while it moves, and goes away when removed.
fn progress(k: &Keyboard) {
    use retty_app::progress::Look;
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    let left = k.inspect().unwrap().active;
    send(k, "progress 1;40");
    wait(k, "progress-1-40");
    until(k, "a set bar", |s| active(s).progress.is_some_and(|b| near(b.width, 0.4) && b.look == Look::Normal));
    let s = create(k, SplitRight);
    assert!(active(&s).progress.is_none(), "a new pane has no bar");
    assert!(pane(&s, left).progress.is_some_and(|b| near(b.width, 0.4)), "the first pane keeps its bar");
    let frames = |ms: u64| {
        let before = k.inspect().unwrap().frames;
        thread::sleep(Duration::from_millis(ms));
        k.inspect().unwrap().frames - before
    };
    let still = frames(300);
    send(k, "progress 3");
    wait(k, "progress-3");
    until(k, "a sweep", |s| active(s).progress.is_some_and(|b| b.moving && near(b.width, 0.3)));
    let sweeping = frames(300);
    assert!(sweeping >= 10 && sweeping > still + 5, "the sweep redraws: {sweeping} frames, {still} while still");
    send(k, "progress 2");
    wait(k, "progress-2");
    until(k, "an error sweep", |s| active(s).progress.is_some_and(|b| b.moving && b.look == Look::Error));
    send(k, "progress 0");
    wait(k, "progress-0");
    until(k, "no bar", |s| active(s).progress.is_none());
    thread::sleep(Duration::from_millis(100));
    let after = frames(300);
    assert!(after <= still + 2, "redraws stop with the bar: {after} frames, {still} before");
    println!("progress.frames still {still} sweeping {sweeping} after {after}");
    println!("progress.ok");
}

/// A force click during a press selects the word pressed and ends the
/// drag; another in the same press does nothing.
fn deep_press(k: &Keyboard) {
    send(k, "words");
    let s = wait(k, "words");
    let selected = |s: &State| active(s).selected.as_deref().map(|text| text.trim_end().to_owned());
    let held = |word: &str| {
        thread::sleep(Duration::from_millis(150));
        assert_eq!(selected(&k.inspect().unwrap()).as_deref(), Some(word));
    };
    assert!(measure::point(k, &s, 5.5, 0.5) && k.left_button(true));
    assert!(k.pressure(1) && k.pressure(2));
    until(k, "the pressed word", |s| selected(s).as_deref() == Some("def"));
    assert!(measure::point(k, &s, 1.5, 1.5) && k.pressure(1) && k.pressure(2));
    held("def");
    assert!(k.left_button(false));
    held("def");
    assert!(measure::point(k, &s, 1.5, 0.5) && k.left_button(true) && k.pressure(2));
    until(k, "a word in a new press", |s| selected(s).as_deref() == Some("abc"));
    assert!(k.left_button(false));
    held("abc");
    println!("deep-press.ok");
}

/// Typing into a pane hides the pointer until the mouse moves, clicks or
/// scrolls; keys that type nothing leave it shown.
fn hide_pointer(k: &Keyboard) {
    let s = k.inspect().unwrap();
    let (x, y) = center(&s, active(&s));
    assert!(k.move_pointer(x, y));
    let hidden = || k.inspect().unwrap().pointer_hidden;
    assert!(k.press(Key::ArrowLeft, ""));
    assert!(!hidden(), "a key without text hid the pointer");
    let uses: [(&str, &dyn Fn() -> bool); 3] = [
        ("moving", &|| k.move_pointer(x + 1.0, y)),
        ("clicking", &|| k.left_button(true) && k.left_button(false)),
        ("scrolling", &|| k.scroll(1.0)),
    ];
    for (name, mouse) in uses {
        assert!(k.press(Key::KeyA, "a"));
        assert!(hidden(), "typing did not hide the pointer before {name}");
        assert!(mouse());
        assert!(!hidden(), "{name} did not show the pointer");
    }
    assert!(k.type_text("a"));
    assert!(hidden(), "an input method's text did not hide the pointer");
    println!("hide-pointer.ok");
}

/// The frames each `loaded-latency` phase ran, by name.
static PHASES: std::sync::Mutex<Vec<(String, std::ops::Range<u64>)>> = std::sync::Mutex::new(Vec::new());

fn keys(k: &Keyboard, sink: &Path, name: &str, keys: std::ops::Range<usize>) {
    let (mut pty, mut presented, mut unknown) = (Vec::new(), Vec::new(), 0);
    let first = measure::serial();
    for i in keys {
        let marker = format!("key-{i:08}");
        let before = k.inspect().unwrap().frames;
        let sent = now();
        assert!(k.press(Key::KeyA, "a"));
        let frame = measure::first_frame(k, &marker, before).map(measure::display);
        let recv = stamp(sink, &format!("recv-{i}"));
        assert!(sent <= recv && frame.is_none_or(|at| recv <= at), "invalid event order {sent} {recv} {frame:?}");
        pty.push(ms(recv - sent));
        match frame {
            Some(at) => presented.push(ms(at - sent)),
            None => unknown += 1,
        }
        thread::sleep(KEY_INTERVAL.saturating_sub(Duration::from_nanos(now() - sent)));
    }
    PHASES.lock().unwrap().push((name.to_owned(), first + 1..measure::serial() + 1));
    measure::stats(&format!("loaded.{name}.key_to_pty"), &pty);
    measure::stats(&format!("loaded.{name}.key_to_presented"), &presented);
    println!("loaded.{name}.unattributed {unknown}");
}

/// Types into the first pane while the others show still text, then while
/// they all write as fast as they can.
fn loaded(k: &Keyboard, home: &Path, count: usize, panes: usize) {
    let initial = k.inspect().unwrap();
    let writers: Vec<PaneId> = grow(k, panes).panes.iter().map(|p| p.id).filter(|&id| id != initial.active).collect();
    for &id in &writers {
        focus(k, id);
        send(k, "history");
        until(k, "history", |s| marked(pane(s, id), "history"));
    }
    focus(k, initial.active);
    send(k, &format!("sink {}", 2 * count));
    stamp(&home.join("stamps"), "ready");
    let sink = home.join("sink.txt");
    keys(k, &sink, &format!("{panes}.idle"), 0..count);
    for &id in &writers {
        focus(k, id);
        send(k, "flood");
        until(k, "flood", |s| pane(s, id).frame.contains("flood "));
    }
    focus(k, initial.active);
    keys(k, &sink, &format!("{panes}.flood"), count..2 * count);
    std::fs::write(home.join("stop"), []).unwrap();
    until(k, "flood stopped", |s| writers.iter().all(|&id| marked(pane(s, id), "flooded")));
}

/// CPU time of the calling thread, in nanoseconds.
fn thread_cpu() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

fn rss() -> i64 {
    let out = Command::new("/bin/ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().parse().unwrap()
}

fn lifecycle(k: &Keyboard) {
    let before = rss();
    let mut pids = Vec::new();
    let mut times = Vec::new();
    for _ in 0..8 {
        let at = now();
        for a in [NewTab, SplitRight] {
            pids.push(active(&create(k, a)).pid.unwrap());
        }
        action(k, ClosePane);
        until(k, "release split", |s| s.panes.iter().filter(|p| p.visible).count() == 1);
        action(k, CloseTab);
        until(k, "release tab", |s| s.tabs == 1);
        times.push(ms(now() - at));
    }
    until(k, "reap children", |s| {
        s.panes.len()==1 && pids.iter().all(|&pid| unsafe{libc::kill(pid as i32,0)}==-1 && std::io::Error::last_os_error().raw_os_error()==Some(libc::ESRCH))
    });
    measure::stats("lifecycle.cycle", &times);
    println!("lifecycle.reaped {} rss_delta {} KiB", pids.len(), rss() - before);
}

#[derive(Debug, Clone, Copy)]
struct Usage {
    heap: i64,
    blocks: i64,
    malloc: i64,
    footprint: i64,
}

fn usage() -> Usage {
    heap::release_free_pages();
    let live = heap::live();
    Usage {
        heap: live.bytes as i64,
        blocks: live.blocks as i64,
        malloc: heap::malloc_in_use() as i64,
        footprint: heap::footprint() as i64,
    }
}

/// Waits out the undo time and the children, then draws so the GPU frees
/// what the frames before used.
fn settle(k: &Keyboard, n: &mut usize) {
    thread::sleep(Duration::from_millis(1200));
    until(k, "released panes", |s| s.panes.len() == 1 && s.tabs == 1);
    for _ in 0..2 {
        *n += 1;
        route(k, &format!("settled{n}"));
    }
    thread::sleep(Duration::from_millis(100));
}

fn leak_cycle(k: &Keyboard, name: &str) {
    match name {
        "tabs" => {
            for _ in 0..10 {
                create(k, NewTab);
            }
            for left in (1..=10).rev() {
                action(k, CloseTab);
                until(k, "tab closed", |s| s.tabs == left);
            }
        }
        "splits" => {
            for a in [SplitRight, SplitDown, SplitLeft] {
                create(k, a);
            }
            for left in (1..=3).rev() {
                action(k, ClosePane);
                until(k, "pane closed", |s| s.panes.iter().filter(|p| p.visible).count() == left);
            }
        }
        "settings" => {
            action(k, Settings);
            thread::sleep(Duration::from_millis(400));
            action(k, CloseWindow);
            thread::sleep(Duration::from_millis(200));
        }
        "kitty" => {
            send(k, "image");
            until(k, "image", |s| marked(active(s), "image") && active(s).images == 1);
            send(k, "delete");
            until(k, "image deleted", |s| marked(active(s), "deleted") && active(s).images == 0);
        }
        "sixel" => {
            send(k, "sixel");
            until(k, "sixel", |s| marked(active(s), "sixel") && active(s).images == 1);
            send(k, "reset");
            until(k, "reset", |s| marked(active(s), "reset") && active(s).images == 0);
        }
        "image-tab" => {
            create(k, NewTab);
            send(k, "image");
            wait(k, "image");
            send(k, "sixel");
            until(k, "images", |s| marked(active(s), "sixel") && active(s).images == 2);
            action(k, CloseTab);
            until(k, "tab closed", |s| s.tabs == 1);
        }
        _ => unreachable!(),
    }
}

fn leaks(k: &Keyboard) {
    measure::allow_focus_loss();
    let mut n = 0;
    settle(k, &mut n);
    let start = usage();
    let only = std::env::var("APPBENCH_LEAKS").ok();
    let graphs = std::env::var_os("APPBENCH_MEMGRAPH").map(PathBuf::from);
    let graph = |name: &str, stage: &str| {
        if let Some(dir) = &graphs {
            let out = dir.join(format!("{name}-{stage}.memgraph"));
            let status = Command::new("/usr/bin/leaks")
                .arg(std::process::id().to_string())
                .arg(format!("--outputGraph={}", out.display()))
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.code().is_some_and(|code| code <= 1), "leaks failed");
        }
    };
    let phases = [
        ("tabs", 3, 128),
        ("splits", 5, 64),
        ("settings", 5, 64),
        ("kitty", 8, 64),
        ("sixel", 8, 64),
        ("image-tab", 5, 64),
    ];
    let mut over = Vec::new();
    for (name, cycles, limit) in phases {
        if only.as_deref().is_some_and(|only| !only.split(',').any(|o| o == name)) {
            continue;
        }
        let before = usage();
        leak_cycle(k, name);
        settle(k, &mut n);
        let warm = usage();
        graph(name, "warm");
        for _ in 0..cycles {
            leak_cycle(k, name);
        }
        settle(k, &mut n);
        let after = usage();
        graph(name, "after");
        let kib = |a: i64, b: i64| (b - a) as f64 / 1024.0;
        let per = |a: i64, b: i64| kib(a, b) / f64::from(cycles);
        println!(
            "leaks.{name} first heap {:+.1} KiB malloc {:+.1} KiB footprint {:+.1} KiB; \
             per cycle heap {:+.1} KiB blocks {:+.1} malloc {:+.1} KiB footprint {:+.1} KiB",
            kib(before.heap, warm.heap),
            kib(before.malloc, warm.malloc),
            kib(before.footprint, warm.footprint),
            per(warm.heap, after.heap),
            (after.blocks - warm.blocks) as f64 / f64::from(cycles),
            per(warm.malloc, after.malloc),
            per(warm.footprint, after.footprint),
        );
        if per(warm.malloc, after.malloc) > f64::from(limit) {
            over.push(format!("{name} over {limit} KiB a cycle"));
        }
    }
    let end = usage();
    println!(
        "leaks.total heap {:+.1} KiB malloc {:+.1} KiB footprint {:+.1} KiB",
        (end.heap - start.heap) as f64 / 1024.0,
        (end.malloc - start.malloc) as f64 / 1024.0,
        (end.footprint - start.footprint) as f64 / 1024.0
    );
    assert!(over.is_empty(), "memory kept: {}", over.join(", "));
}

fn close(k: &Keyboard, initial: &State) {
    create(k, NewTab);
    action(k, CloseTab);
    until(k, "tab closed without asking", |s| s.tabs == 1 && s.confirming.is_none());
    create(k, SplitRight);
    action(k, ClosePane);
    until(k, "pane closed without asking", |s| {
        s.panes.iter().filter(|p| p.visible).count() == 1 && s.confirming.is_none()
    });
    action(k, ClosePane);
    let s = until(k, "window close confirmation", |s| s.confirming.as_deref() == Some("Window"));
    assert_eq!((s.tabs, s.active), (1, initial.active));
}

/// With `confirm_close`, a running pane or tab asks although undo is on, and
/// can still be reopened after it was confirmed.
fn close_confirm(k: &Keyboard) {
    let asking = |s: &State, what: &str| s.confirming.as_deref().is_some_and(|c| c.starts_with(what));
    create(k, NewTab);
    action(k, CloseTab);
    until(k, "tab close confirmation", |s| s.tabs == 2 && asking(s, "Tab"));
    assert!(k.answer(true));
    until(k, "tab closed", |s| s.tabs == 1 && s.confirming.is_none());
    action(k, ReopenClosed);
    until(k, "tab reopened", |s| s.tabs == 2);
    let panes = |s: &State| s.panes.iter().filter(|p| p.visible).count();
    create(k, SplitRight);
    action(k, ClosePane);
    until(k, "pane close confirmation", |s| asking(s, "Pane"));
    assert!(k.answer(false));
    until(k, "pane kept", |s| s.confirming.is_none() && panes(s) == 2);
    action(k, ClosePane);
    until(k, "second pane confirmation", |s| asking(s, "Pane"));
    assert!(k.answer(true));
    until(k, "pane closed", |s| s.confirming.is_none() && panes(s) == 1);
    println!("close-confirm.ok");
}

fn resize(k: &Keyboard) {
    send(k, "prompt");
    let mut s = wait(k, "prompt");
    let mut times = Vec::new();
    for i in (0..10).chain((0..10).rev().skip(1)) {
        let old = active(&s).grid;
        let at = now();
        assert!(k.resize(1200 - i * 50, 760 - i * 24));
        s = until(k, "reflow", |s| {
            let p = active(s);
            p.grid != old
                && p.grid == p.placement.grid
                && p.grid == p.drawn
                && p.frame.contains("$ pending")
                && p.frame.contains(&format!("{}END", "0123456789".repeat(11)))
        });
        times.push(ms(now() - at));
    }
    size(k, &s);
    measure::stats("resize.reflow", &times);
}

fn selection(k: &Keyboard) {
    send(k, "words");
    let s = wait(k, "words");
    let point = |x: f64| assert!(measure::point(k, &s, x, 0.5));
    let right = || assert!(k.right_button(true) && k.right_button(false));
    let check = |word: &str| {
        let state = k.inspect().unwrap();
        assert_eq!(active(&state).selected.as_deref().unwrap_or("").trim_end(), word);
    };
    point(5.5);
    let at = now();
    right();
    check("def");
    println!("selection.right_click {:.3} ms", ms(now() - at));
    right();
    action(k, PasteSelection);
    send(k, "");
    wait(k, "def");
    point(0.2);
    assert!(k.left_button(true));
    point(6.9);
    assert!(k.left_button(false));
    check("abc def");
    point(4.5);
    right();
    check("abc def");
    right();
    point(12.5);
    right();
    check("abc def");
    right();
    point(5.5);
    for _ in 0..2 {
        assert!(k.left_button(true) && k.left_button(false));
    }
    check("def");
}

fn interact(k: &Keyboard, name: &str) {
    let before = now();
    match name {
        "paste" => {
            assert!(k.paste("x".repeat(262144)));
            send(k, "");
            wait(k, "paste-262144");
        }
        "graphics" => {
            let mut times = Vec::new();
            for _ in 0..8 {
                let at = now();
                send(k, "image");
                until(k, "image", |s| marked(active(s), "image") && active(s).images == 1);
                times.push(ms(now() - at));
                send(k, "delete");
                until(k, "image deleted", |s| marked(active(s), "deleted") && active(s).images == 0);
            }
            measure::stats("graphics.decode_frame", &times);
        }
        "scroll" | "search" => {
            send(k, "history");
            wait(k, "history");
            if name == "scroll" {
                assert!(k.move_pointer(130., 90.));
                let at = now();
                for _ in 0..20 {
                    assert!(k.scroll(5.));
                }
                until(k, "history viewport", |s| active(s).scroll > 0 && !active(s).frame.contains("history-"));
                for _ in 0..20 {
                    assert!(k.scroll(-5.));
                }
                until(k, "bottom", |s| active(s).scroll == 0 && marked(active(s), "history"));
                println!("scroll.round_trip {:.3} ms", ms(now() - at));
            } else {
                send(k, "stream");
                until(k, "stream", |s| active(s).frame.contains("output 0000"));
                let at = now();
                action(k, Find);
                assert!(k.type_text("line 0025"));
                let s = until(k, "search result", |s| active(s).found && active(s).frame.contains("line 0025"));
                assert!(!active(&s).title.starts_with("finished-"));
                println!("search.match {:.3} ms", ms(now() - at));
                until(k, "stream completion", |s| active(s).title.starts_with("finished-") && active(s).found);
            }
        }
        _ => unreachable!(),
    }
    println!("{name}.total {:.3} ms", ms(now() - before));
}

fn child(args: &[&str]) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(args);
    cmd
}

fn visual(home: &Path) {
    for (name, steps) in [
        ("right", vec!["rpress", "rrelease", "selected:def"]),
        ("double", vec!["press", "release", "press", "release", "selected:def", "rpress", "rrelease"]),
    ] {
        let out = home.join(format!("{name}.png"));
        let status = child(&["snapshot", "Simple"])
            .arg(out)
            .args(["printf 'abc def'", "expect:abc def", "cell:5.5,0.5"])
            .args(steps)
            .env("APPBENCH_STATUS_BAR", "hidden")
            .status()
            .unwrap();
        assert!(status.success());
    }
    compare(&home.join("right.png"), &home.join("double.png"), Some(&home.join("diff.png")));
}

pub fn run(home: &Path, name: &str, args: &[&str]) {
    if name == "profiles" && args.is_empty() {
        for (profile, _) in Profile::builtins() {
            assert!(child(&["profiles", profile]).status().unwrap().success(), "{profile} failed");
        }
        return;
    }
    if name == "visual" {
        return visual(home);
    }
    let mut settings = settings();
    let mut session = None;
    let mut restore = None;
    let mut command = format!("exec {} pane {}", quote(&tool()), quote(home));
    let mut profile = "Simple";
    let mut count = 2;
    let mut panes = 2;
    match (name, args) {
        ("profiles", [p]) => {
            profile = p;
            measure::enable_metal();
        }
        ("loaded-latency", rest) if rest.len() <= 2 => {
            count = rest.first().map_or(40, |n| n.parse().unwrap());
            panes = rest.get(1).map_or(2, |n| n.parse().unwrap());
            assert!(count > 0 && matches!(panes, 2 | 4 | 8));
            measure::enable_metal();
        }
        ("multi-output", [n]) => {
            count = n.parse().unwrap();
            assert!(matches!(count, 2 | 4 | 8));
        }
        ("startup", []) => {
            command = "exec env PS1=ready-shell HISTFILE=/dev/null /bin/bash --noprofile --norc -i".into()
        }
        ("restore", []) => {
            let path = home.join("saved");
            assert!(child(&["restore", "save", path.to_str().unwrap()]).status().unwrap().success());
            session = Some(SessionStore::new(path));
        }
        ("restore", ["save", path]) => session = Some(SessionStore::new(*path)),
        ("lifecycle" | "leaks", []) => settings.tabs.undo_close_seconds = 1,
        ("close-confirm", []) => settings.tabs.confirm_close = true,
        ("hide-pointer", []) => settings.terminal.hide_pointer_while_typing = true,
        (_, []) => {}
        _ => panic!("invalid arguments for {name}"),
    }
    settings.terminal.command = Some(command);
    let saving = args.first() == Some(&"save");
    let at = now();
    if let Some(store) = &session {
        settings.tabs.restore_scrollback = true;
        if !saving {
            restore = Some(store.load().0.expect("saved session"));
        }
    }
    let dir = home.to_owned();
    let scenario = name.to_owned();
    let driver = move |k: Keyboard| {
        until(&k, "focused frame", |s| s.focused && measure::submitted() > 0);
        let name = scenario.as_str();
        if name == "startup" {
            until(&k, "shell prompt", |s| active(s).frame.contains("ready-shell"));
            println!("startup.shell_frame {:.3} ms", ms(now() - at));
            k.quit();
            return;
        }
        let initial = wait(&k, "ready");
        match name {
            "split" => split(&k, &initial),
            "tabs" => tabs(&k, &initial),
            "multi-output" | "background" => burst(&k, &dir, count, name == "background"),
            "lifecycle" => lifecycle(&k),
            "leaks" => leaks(&k),
            "close" => close(&k, &initial),
            "close-confirm" => close_confirm(&k),
            "resize" => resize(&k),
            "selection" => selection(&k),
            "zoom" => zoom(&k),
            "split-resize" => split_resize(&k),
            "loaded-latency" => loaded(&k, &dir, count, panes),
            "pointer" => pointer(&k),
            "ime" => ime(&k),
            "wheel" => wheel(&k),
            "paste-confirm" => paste_confirm(&k),
            "progress" => progress(&k),
            "deep-press" => deep_press(&k),
            "hide-pointer" => hide_pointer(&k),
            "restore" if saving => {
                route(&k, "savedLeft");
                create(&k, SplitRight);
                route(&k, "savedRight");
                create(&k, NewTab);
                route(&k, "savedTab");
            }
            "restore" => {
                assert_eq!(initial.tabs, 2);
                assert!(active(&initial).frame.contains("savedTab"));
                println!("restore.first_frame {:.3} ms", ms(now() - at));
                switch(&k, PreviousTab);
                let s = until(&k, "restored split", |s| {
                    ["savedLeft", "savedRight"]
                        .iter()
                        .all(|word| s.panes.iter().any(|p| p.visible && p.frame.contains(word) && marked(p, "ready")))
                });
                layout(&s, 2);
                println!("restore.all_panes {:.3} ms", ms(now() - at));
            }
            "profiles" => {
                send(&k, "stream");
                wait(&k, "finished");
                measure::display(measure::serial());
            }
            _ => interact(&k, name),
        }
        k.quit();
    };
    let frames = Rc::new(RefCell::new(Vec::new()));
    let recorded = frames.clone();
    let mut start = (0, 0);
    let frame = move |stage| match stage {
        FrameStage::Started => start = (cpu(), thread_cpu()),
        FrameStage::Submitted => {
            let used = (ms(cpu() - start.0), ms(thread_cpu() - start.1));
            recorded.borrow_mut().push((measure::serial(), used.0, used.1));
        }
        FrameStage::Focus(_) => unreachable!(),
    };
    let probe = Probe { driver: Box::new(driver), frame: Box::new(frame), snapshot: Box::new(|_| {}) };
    measure::run(Config {
        command: None,
        workdir: None,
        size: WINDOW,
        settings,
        profile: Profile::builtin(profile).expect("profile").clone(),
        store: None,
        problems: Vec::new(),
        session,
        restore,
        probe: Some(probe),
    });
    if name == "loaded-latency" {
        let frames = frames.take();
        for (phase, range) in PHASES.lock().unwrap().iter() {
            let cpu: Vec<f64> = frames.iter().filter(|(n, ..)| range.contains(n)).map(|&(.., c)| c).collect();
            measure::stats(&format!("loaded.{phase}.frame_main_cpu"), &cpu);
        }
    }
    if name == "profiles" {
        let frames = frames.take();
        let mut cpu = Vec::new();
        let mut gpu = Vec::new();
        for (n, c, _) in frames.into_iter().skip(3) {
            cpu.push(c);
            let g = measure::gpu(n);
            if g > 0. {
                gpu.push(g);
            }
        }
        measure::stats(&format!("{profile}.cpu"), &cpu);
        measure::stats(&format!("{profile}.gpu"), &gpu);
    }
}
