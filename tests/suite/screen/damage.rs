use retty_tests::term::T;

use crate::support::Suite;

pub fn register(suite: &mut Suite) {
    for (name, action, changed) in [
        ("nothing", "", &[][..]),
        ("cursor-move", "\x1b[5;5H", &[]),
        ("print", "\x1b[3;1Hx", &[2]),
        ("erase-line", "\x1b[4;1H\x1b[K", &[3]),
        ("double-width-line", "\x1b[2;1H\x1b#6", &[1]),
        ("erase-display", "\x1b[2J", &[0, 1, 2, 3, 4, 5, 6, 7]),
        ("scroll", "\x1b[8;1H\n", &[0, 1, 2, 3, 4, 5, 6, 7]),
        ("region-scroll", "\x1b[2;4r\x1b[4;1H\n", &[1, 2, 3]),
        ("insert-line", "\x1b[3;1H\x1b[L", &[2, 3, 4, 5, 6, 7]),
        ("alternate-screen", "\x1b[?1049h", &[0, 1, 2, 3, 4, 5, 6, 7]),
    ] {
        suite.test(format!("stamps/{name}"), move || {
            let mut t = T::new(10, 8);
            t.feed("a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh");
            assert_eq!(changed_rows(&mut t, |_| {}), [] as [usize; 0], "stamps move without a change");
            assert_eq!(changed_rows(&mut t, |t| t.feed(action)), changed);
        });
    }

    suite.test("stamps/resize", || {
        let mut t = T::new(10, 8);
        t.feed("a\r\nb");
        assert_eq!(changed_rows(&mut t, |t| t.resize(12, 8)), [0, 1, 2, 3, 4, 5, 6, 7]);
    });

    suite.test("stamps/unique-across-screens", || {
        let mut t = T::new(10, 2);
        let mut primary = Vec::new();
        t.term.stamp_rows(&mut primary);
        t.feed("\x1b[?1049h");
        let mut alternate = Vec::new();
        t.term.stamp_rows(&mut alternate);
        assert!(primary.iter().all(|stamp| !alternate.contains(stamp)));
    });
}

/// The screen rows whose stamp `action` changed.
fn changed_rows(t: &mut T, action: impl FnOnce(&mut T)) -> Vec<usize> {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    t.term.stamp_rows(&mut before);
    action(t);
    t.term.stamp_rows(&mut after);
    (0..after.len()).filter(|&y| before.get(y) != Some(&after[y])).collect()
}
