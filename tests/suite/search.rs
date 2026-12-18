use retty_terminal::{Query, SearchMode};
use retty_tests::term::T;

use crate::support::Suite;

pub fn register(suite: &mut Suite) {
    suite.area("search", |suite| {
        for (name, text, pattern, mode, total) in [
            ("literal", "cat dog cat", "cat", SearchMode::Exact, 2),
            ("case-sensitive", "Cat cat CAT", "cat", SearchMode::Exact, 1),
            ("case-insensitive", "Cat cat CAT", "cat", SearchMode::IgnoreCase, 3),
            ("regex", "cat cut cot", "c[au]t", SearchMode::Regex, 2),
            ("literal-regex-symbols", "a.b axb a.b", "a.b", SearchMode::Exact, 2),
            ("missing", "cat", "dog", SearchMode::Exact, 0),
            ("wide", "界A界", "界", SearchMode::Exact, 2),
            ("emoji", "🙂A🙂", "🙂", SearchMode::Exact, 2),
            ("combining", "e\u{301} ae\u{301}", "e\u{301}", SearchMode::Exact, 2),
            ("soft-wrap", "0123456789needle0123456789", "needle", SearchMode::Exact, 1),
            ("hard-newline", "nee\r\ndle", "needle", SearchMode::Exact, 0),
        ] {
            suite.test(format!("count/{name}"), move || {
                let mut t = T::new(12, 4);
                t.feed(text);
                assert_eq!(find(&t, pattern, mode).len(), total);
            });
        }
        for (name, text, pattern, start, end) in [
            ("wide", "a界b", "界", (1, 0), (2, 0)),
            ("after-wide", "a界b", "b", (3, 0), (3, 0)),
            ("emoji", "a🙂b", "🙂", (1, 0), (2, 0)),
            ("combining-mark", "ae\u{301}b", "\u{301}", (1, 0), (1, 0)),
            ("zwj-cluster", "a👩\u{200d}💻b", "👩\u{200d}💻", (1, 0), (2, 0)),
            ("soft-wrap", "0123456789needle", "needle", (10, 0), (3, 1)),
        ] {
            suite.test(format!("coordinates/{name}"), move || {
                let mut t = T::new(12, 6);
                t.feed("\x1b[?2027h");
                t.feed(text);
                assert_eq!(find(&t, pattern, SearchMode::Exact), [(start, end)]);
            });
        }
        suite.test("invalid regex", || assert!(Query::new("c[a", SearchMode::Regex).is_err()));
        suite.test("zero-length matches", zero_length);
        suite.test("after resize", after_resize);
        suite.test("history eviction", history_eviction);
        suite.test("after clearing history", after_clear_history);
        suite.test("current screen only", across_screens);
        suite.test("in slices", in_slices);
    });
}

type Found = ((usize, u64), (usize, u64));

/// Matches as (column, row) pairs, rows counted from the oldest kept row.
fn find(t: &T, pattern: &str, mode: SearchMode) -> Vec<Found> {
    let query = Query::new(pattern, mode).expect("valid pattern");
    let rows = t.term.search_rows();
    let (matches, next) = t.term.search(&query, rows.clone());
    assert_eq!(next, rows.end);
    matches
        .into_iter()
        .map(|m| ((m.start.column, m.start.row - rows.start), (m.end.column, m.end.row - rows.start)))
        .collect()
}

fn zero_length() {
    let mut t = T::new(12, 2);
    t.feed("ab");
    assert_eq!(
        find(&t, "x*", SearchMode::Regex),
        [((0, 0), (0, 0)), ((1, 0), (1, 0)), ((2, 0), (2, 0)), ((0, 1), (0, 1))]
    );
    assert_eq!(find(&t, "$", SearchMode::Regex), [((2, 0), (2, 0)), ((0, 1), (0, 1))]);
    t.feed("\x1b[2;1H0123456789ab");
    assert_eq!(find(&t, "$", SearchMode::Regex), [((2, 0), (2, 0)), ((11, 1), (11, 1))]);
}

fn after_resize() {
    for width in [5, 9, 20] {
        let mut t = T::new(12, 8);
        t.feed("0123456789needle\r\n");
        assert_eq!(find(&t, "needle", SearchMode::Exact).len(), 1);
        t.resize(width, 8);
        assert_eq!(
            find(&t, "needle", SearchMode::Exact),
            [((10 % width, (10 / width) as u64), (15 % width, (15 / width) as u64))],
            "width {width}"
        );
    }
}

fn history_eviction() {
    let mut t = T::new(12, 2);
    t.set_history(8);
    for i in 0..12 {
        if i > 0 {
            t.feed("\r\n");
        }
        t.feed(if i == 6 { "needle".to_owned() } else { i.to_string() });
    }
    let mut shifted = false;
    let mut evicted = false;
    for i in 12..32 {
        let first = t.row_text(0);
        let first: u64 = if first.trim() == "needle" { 6 } else { first.trim().parse().expect("a number") };
        let found = find(&t, "needle", SearchMode::Exact);
        if first > 6 {
            assert_eq!(found, []);
            evicted = true;
            break;
        }
        assert_eq!(found, [((0, 6 - first), (5, 6 - first))], "after {i}");
        shifted |= first > 0;
        t.feed(format!("\r\n{i}"));
    }
    assert!(shifted);
    assert!(evicted);
}

fn after_clear_history() {
    let mut t = T::new(12, 2);
    t.feed("needle\r\none\r\ntwo\r\nthree");
    assert_eq!(find(&t, "needle", SearchMode::Exact).len(), 1);
    t.feed("\x1b[3J");
    assert_eq!(find(&t, "needle", SearchMode::Exact), []);
}

fn across_screens() {
    let mut t = T::new(20, 6);
    t.feed("cat\r\ncat");
    assert_eq!(find(&t, "cat", SearchMode::Exact).len(), 2);
    t.feed("\x1b[?1049h\x1b[2;4Hcat");
    assert_eq!(find(&t, "cat", SearchMode::Exact), [((3, 1), (5, 1))]);
    t.feed("\x1b[?1049l");
    assert_eq!(find(&t, "cat", SearchMode::Exact), [((0, 0), (2, 0)), ((0, 1), (2, 1))]);
}

fn in_slices() {
    let mut t = T::new(4, 3);
    t.feed("needle needle\r\nxx\r\nneedle");
    let query = Query::new("needle", SearchMode::Exact).expect("valid pattern");
    let rows = t.term.search_rows();
    let (whole, _) = t.term.search(&query, rows.clone());
    let mut sliced = Vec::new();
    let mut row = rows.start;
    while row < rows.end {
        let (found, next) = t.term.search(&query, row..row + 1);
        assert!(next > row);
        sliced.extend(found);
        row = next;
    }
    assert_eq!(whole.len(), 3);
    assert_eq!(sliced, whole);
}
