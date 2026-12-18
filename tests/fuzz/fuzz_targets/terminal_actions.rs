#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_terminal::{Point, Query, SearchMode};
use retty_tests::term::T;

fuzz_target!(|data: &[u8]| {
    let mut t = T::new(16, 5);
    t.set_history(32);
    t.feed("a界🙂 b\r\none two\r\n");
    let mut saved = t.term.snapshot(32);
    let mut rest = data;
    for _ in 0..128 {
        let [op, x, y, tail @ ..] = rest else { break };
        rest = tail;
        let (op, x, y) = (op % 19, usize::from(*x), usize::from(*y));
        let mut take = |n: usize| {
            let (bytes, tail) = rest.split_at(n.min(rest.len()));
            rest = tail;
            bytes
        };
        let point = Point::new(t.term.viewport_top() + (y % t.lines()) as u64, x % t.columns());
        match op {
            0..=2 => t.feed(take(x % 64)),
            3 => t.feed(["\r\n", "a界é🙂", "\x1b[2J", "\x1b[3J", "\x1bM", "\x1b[2K"][x % 6]),
            4 => t.resize(1 + x % 48, 1 + y % 14),
            5 => t.term.scroll_viewport(i64::from(x as i8)),
            6 => t.set_history(x % 64),
            7 => t.term.start_selection(point, x & 1 == 0),
            8 => t.term.extend_selection(point, y & 1 == 0),
            9 => t.term.clear_selection(),
            10 => t.feed(if x & 1 == 0 { "\x1b[?1049h" } else { "\x1b[?1049l" }),
            11 => saved = t.term.snapshot(x % 64),
            12 => t.term.restore(&saved).unwrap(),
            13 => t.feed("\x1b]133;A\x07$ \x1b]133;B\x07echo foo\r\n\x1b]133;C\x07foo\r\n\x1b]133;D;0\x07"),
            14 => {
                t.term.prompt_click_input(point);
                t.term.previous_prompt(point.row);
                t.term.next_prompt(point.row);
                t.term.output_range(point);
            }
            15 => {
                let pattern = String::from_utf8_lossy(take(y / 3 % 16));
                let mode = [SearchMode::Exact, SearchMode::IgnoreCase, SearchMode::Regex][y % 3];
                if let Ok(q) = Query::new(&pattern, mode) {
                    let rows = t.term.search_rows();
                    let (matches, end) = t.term.search(&q, rows.clone());
                    let (mut paged, next) =
                        t.term.search(&q, rows.start..rows.start + x as u64 % (rows.end - rows.start));
                    let (rest, stop) = t.term.search(&q, next..rows.end);
                    paged.extend(rest);
                    assert_eq!(stop, end);
                    assert_eq!(paged, matches);
                    for m in matches {
                        assert!(m.start <= m.end && rows.contains(&m.start.row) && rows.contains(&m.end.row));
                        assert!(m.end.column < t.columns());
                    }
                }
            }
            16 => {
                if let Some((a, b)) = t.term.word_range(point, point) {
                    t.term.select(a, b, false);
                }
            }
            17 => t.term.select_all(),
            _ => t.feed("\r\n0123456789\r\nrepeat\r\n"),
        }
        let s = t.term.screen();
        assert!(s.cursor.x < t.columns() && s.cursor.y < t.lines());
        assert!((s.grid.trimmed()..=s.top()).contains(&t.term.viewport_top()));
        assert!(s.grid.history() <= s.grid.max_history());
        t.term.viewport_row(t.lines() - 1);
        t.term.selected_text(true);
    }
});
