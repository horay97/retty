#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_terminal::Point;
use retty_tests::term::T;

fuzz_target!(|data: &[u8]| {
    let [width, first, last, flags, bytes @ ..] = data else { return };
    let mut t = T::new(1 + usize::from(*width % 48), 6);
    t.feed("a界e\u{301}🙂 https://retty.test/a?q=1 ./src/a.rs:2:1  ");
    t.feed(&bytes[..bytes.len().min(2048)]);
    t.term.scroll_viewport(-i64::from(*flags % 16));
    let point = |n: u8| Point::new(t.term.viewport_top() + u64::from(n % 6), usize::from(n) % t.columns());
    let (a, b) = (point(*first), point(*last));
    for (start, end) in
        [t.term.word_range(a, b), t.term.link_range(a), t.term.trim_range(t.term.line_range(a)), t.term.output_range(a)]
            .into_iter()
            .flatten()
    {
        assert!(start <= end && t.term.search_rows().contains(&start.row) && t.term.search_rows().contains(&end.row));
        t.term.text(start, end);
    }
    t.term.start_selection(a, flags & 1 != 0);
    t.term.extend_selection(b, flags & 2 != 0);
    let selection = t.term.selection().unwrap();
    assert!(selection.contains(a) && selection.contains(b));
    for p in [a, b] {
        let (l, r) = selection.columns_in(p.row, t.columns()).unwrap();
        assert!((l..=r).contains(&p.column));
    }
    t.term.selected_text(false);
    t.resize(1 + usize::from(*flags % 48), 3);
    t.term.selected_text(true);
    t.term.clear_selection();
    assert!(t.term.selection().is_none());
});
