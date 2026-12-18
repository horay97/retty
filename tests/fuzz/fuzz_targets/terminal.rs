#![no_main]

use libfuzzer_sys::fuzz_target;
use retty_tests::term::T;
use retty_tests::trace::{Event, Trace};

fn terminal(columns: usize, rows: usize) -> T {
    let mut t = T::new(columns, rows);
    t.set_history(50);
    t
}

fn check(t: &T) {
    let screen = t.term.screen();
    assert!(screen.cursor.x < t.columns() && screen.cursor.y < t.lines(), "cursor {:?}", t.cursor());
    let m = t.term.margins();
    assert!(m.top <= m.bottom && m.bottom < t.lines() && m.left <= m.right && m.right < t.columns(), "{m:?}");
    assert_eq!(screen.grid.screen_rows().len(), t.lines());
    assert!(screen.grid.screen_rows().all(|row| row.len() <= t.columns()));
    assert!(screen.grid.history() <= screen.grid.max_history());
}

/// Replies hold nothing but whole sequences, so no program data in them
/// reads as typed input.
fn replies(bytes: &[u8]) {
    let mut trace = Trace::default();
    trace.feed(bytes).feed(b"Z");
    let shown = String::from_utf8_lossy(bytes);
    let (last, sequences) = trace.events.split_last().unwrap();
    assert!(matches!(last, Event::Print(text) if text == "Z"), "replies {shown:?} end inside a sequence");
    for event in sequences {
        assert!(
            !matches!(event, Event::Print(_) | Event::Execute(_) | Event::Cancel),
            "{event:?} in replies {shown:?}"
        );
    }
}

fn compare(a: &mut T, b: &mut T) {
    let sent = a.term.take_replies();
    replies(&sent);
    assert_eq!(sent, b.term.take_replies());
    assert_eq!(a.term.take_events(), b.term.take_events());
    let (a, b) = (&a.term, &b.term);
    assert_eq!(a.is_alternate(), b.is_alternate());
    assert_eq!(a.modes(), b.modes());
    assert_eq!(a.margins(), b.margins());
    assert_eq!(a.cursor_style(), b.cursor_style());
    assert_eq!(a.mouse(), b.mouse());
    assert_eq!(a.title(), b.title());
    assert_eq!(a.colors(), b.colors());
    assert_eq!(a.snapshot(10_000), b.snapshot(10_000));
    for (left, right) in [(a.screen(), b.screen()), (a.primary(), b.primary())] {
        let (p, q) = (&left.cursor, &right.cursor);
        assert_eq!((p.x, p.y, p.pending_wrap, &p.pen), (q.x, q.y, q.pending_wrap, &q.pen));
        assert_eq!(left.grid.history(), right.grid.history());
        for i in 0..left.grid.total() {
            let (l, r) = (left.grid.line(i), right.grid.line(i));
            assert_eq!(l.flags, r.flags);
            assert_eq!(l.cells().len(), r.cells().len());
            for (x, y) in l.cells().iter().zip(r.cells()) {
                assert_eq!((x.fg, x.bg, x.flags, a.extra(x)), (y.fg, y.bg, y.flags, b.extra(y)));
                assert_eq!((x.content.as_char(), a.cluster(x.content)), (y.content.as_char(), b.cluster(y.content)));
            }
        }
        if !a.is_alternate() {
            break;
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let [first, second, bytes @ ..] = data else { return };
    if bytes.len() > 4096 {
        return;
    }
    let one = usize::from(*first) * bytes.len() / 255;
    let two = one + usize::from(*second) * (bytes.len() - one) / 255;

    let mut whole = terminal(20, 6);
    whole.feed(bytes);
    let mut split = terminal(20, 6);
    for part in [&bytes[..one], &bytes[one..two], &bytes[two..]] {
        split.feed(part);
    }
    check(&whole);
    check(&split);
    compare(&mut whole, &mut split);

    whole.resize(1 + usize::from(*first) % 40, 1 + usize::from(*second) % 12);
    check(&whole);
    split.resize(whole.columns(), whole.lines());
    whole.feed(bytes);
    check(&whole);
    for part in [&bytes[..one], &bytes[one..two], &bytes[two..]] {
        split.feed(part);
    }
    compare(&mut whole, &mut split);

    let saved = whole.term.snapshot(10_000);
    let mut restored = terminal(whole.columns(), whole.lines());
    restored.term.restore(&saved).expect("a snapshot restores");
    check(&restored);
    let once = restored.term.snapshot(10_000);
    let mut again = terminal(whole.columns(), whole.lines());
    again.term.restore(&once).expect("a snapshot restores");
    assert_eq!(once, again.term.snapshot(10_000));
    if !whole.term.is_alternate() {
        for t in [&mut whole, &mut split] {
            t.feed("\x18\x1b<\x1b[?47h");
        }
        compare(&mut whole, &mut split);
    }
});
