#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_input::{Behavior, Drag, Geometry, GestureSelection, Press, SelectionGesture};
use retty_terminal::Point;
use retty_tests::term::T;
use std::time::{Duration, Instant};

const BEHAVIORS: [Behavior; 4] = [Behavior::Cell, Behavior::Word, Behavior::Line, Behavior::Output];

fn check(t: &mut T, selection: Option<GestureSelection>) {
    let Some(s) = selection else { return };
    let rows = t.term.search_rows();
    for p in [s.start, s.end] {
        assert!(rows.contains(&p.row) && p.column < t.columns(), "{p:?} outside {rows:?}x{}", t.columns());
    }
    t.term.start_selection(s.start, s.rectangle);
    t.term.extend_selection(s.end, s.rectangle);
    t.term.selected_text(false);
}

fuzz_target!(|data: &[u8]| {
    let mut t = T::new(16, 5);
    t.set_history(20);
    t.feed(
        "a界 https://retty.test/x one\r\n\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07out put\r\n\x1b]133;D;0\x07",
    );
    let mut gesture = SelectionGesture::default();
    let start = Instant::now();
    let mut now = Duration::ZERO;
    let (cell_width, cell_height) = (8.0, 16.0);
    let mut rest = data;
    for _ in 0..96 {
        let [op, a, b, tail @ ..] = rest else { break };
        let (op, a, b) = (*op, *a, *b);
        rest = tail;
        let point = Point::new(t.term.viewport_top() + u64::from(b) % t.lines() as u64, usize::from(a) % t.columns());
        let x = point.column as f64 * cell_width + f64::from(op >> 5);
        let y = (point.row - t.term.viewport_top()) as f64 * cell_height + f64::from(b >> 5);
        match op % 11 {
            0 | 1 => {
                now += Duration::from_millis(u64::from(a) * 4);
                let press = Press {
                    time: (op & 16 == 0).then(|| start + now),
                    point,
                    x,
                    y,
                    max_distance: cell_width,
                    repeat_interval: Duration::from_millis(500),
                    behaviors: [0, 1, 2].map(|i| BEHAVIORS[usize::from(b >> (2 * i)) % 4]),
                };
                let selection = gesture.press(&t.term, &press);
                assert!((1..=3).contains(&gesture.click_count()));
                if gesture.behavior() == Behavior::Word
                    && let Some(s) = selection
                {
                    let (low, high) = if s.start <= s.end { (s.start, s.end) } else { (s.end, s.start) };
                    assert!(low <= point && point <= high, "{point:?} outside the word {s:?}");
                }
                check(&mut t, selection);
            }
            2..=4 => {
                let drag = Drag {
                    point,
                    x: if op & 8 == 0 { x } else { -x },
                    y: if op & 16 == 0 { y } else { -y },
                    rectangle: op & 32 != 0,
                    geometry: Geometry {
                        columns: if a & 1 == 0 { t.columns() as u32 } else { u32::from(a) % 4 },
                        cell_width: if a & 2 == 0 { cell_width as u32 } else { u32::from(b) % 3 },
                        padding_left: u32::from(a >> 4),
                        screen_height: t.lines() as u32 * cell_height as u32,
                    },
                };
                let selection = gesture.drag(&t.term, &drag);
                check(&mut t, selection);
            }
            5 => gesture.release(&t.term, (op & 16 == 0).then_some(point)),
            6 => {
                let selection = gesture.deep_press(&t.term);
                assert!(selection.is_none() || gesture.click_count() == 0);
                check(&mut t, selection);
            }
            7 => {
                gesture.autoscroll(&t.term);
            }
            8 => {
                let n = usize::from(a % 32).min(rest.len());
                t.feed(&rest[..n]);
                rest = &rest[n..];
            }
            9 => t.term.scroll_viewport(i64::from(a as i8 % 8)),
            _ => match a % 4 {
                0 => t.resize(1 + usize::from(b % 24), 1 + usize::from(b / 24 % 8)),
                1 => t.feed(if b & 1 == 0 { "\x1b[?1049h" } else { "\x1b[?1049l" }),
                2 => t.feed("\r\nmore lines\r\n\x1b]133;C\x07x\r\n\x1b]133;D;1\x07"),
                _ => gesture.reset(),
            },
        }
        assert!(gesture.click_count() <= 3);
    }
});
