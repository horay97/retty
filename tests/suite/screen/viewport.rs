use retty_tests::term::T;

use crate::support::Suite;

fn lines(t: &mut T, count: usize) {
    for i in 0..count {
        t.feed(format!("\r\nL{i}"));
    }
}

/// The text of viewport row `y`.
fn shown(t: &T, y: usize) -> String {
    let row = t.term.viewport_row(y);
    let mut text = String::new();
    for cell in row.cells() {
        t.term.push_content(cell.content, &mut text);
    }
    text.trim_end().to_owned()
}

pub fn register(suite: &mut Suite) {
    suite.test("follows-the-screen", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        assert!(t.term.is_viewport_at_bottom());
        assert_eq!(t.term.viewport_top(), t.term.screen().top());
        assert_eq!(shown(&t, 2), "L4");
    });

    suite.test("stays-on-its-row-as-output-arrives", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.term.scroll_viewport(-2);
        assert_eq!(shown(&t, 0), "L0");
        lines(&mut t, 3);
        assert_eq!(shown(&t, 0), "L0");
        assert!(!t.term.is_viewport_at_bottom());
    });

    suite.test("scrolling-stops-at-both-ends", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.term.scroll_viewport(-100);
        assert_eq!(t.term.viewport_top(), 0);
        t.term.scroll_viewport(100);
        assert!(t.term.is_viewport_at_bottom());
        lines(&mut t, 1);
        assert!(t.term.is_viewport_at_bottom(), "scrolling past the end follows the screen again");
    });

    suite.test("trimmed-row-moves-to-oldest", || {
        let mut t = T::new(10, 3);
        t.set_history(4);
        lines(&mut t, 5);
        t.term.scroll_viewport(-3);
        lines(&mut t, 6);
        assert_eq!(t.term.viewport_top(), t.term.screen().grid.trimmed());
        assert!(!t.term.is_viewport_at_bottom());
    });

    suite.test("clearing-history-returns-to-bottom", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.term.scroll_viewport(-2);
        t.term.clear_history();
        lines(&mut t, 3);
        assert!(t.term.is_viewport_at_bottom());
    });

    suite.test("dropping-history-returns-to-bottom", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.term.scroll_viewport(-2);
        t.term.set_max_history(0);
        lines(&mut t, 3);
        assert!(t.term.is_viewport_at_bottom());
    });

    for (name, columns, expected) in [("narrower", 4, "defg"), ("wider", 20, "row2-abcdefghij")] {
        suite.test(format!("resize-keeps-top-cell/{name}"), move || {
            let mut t = T::new(10, 3);
            for i in 0..6 {
                t.feed(format!("\r\nrow{i}-abcdefghij"));
            }
            t.term.scroll_viewport(-4);
            assert_eq!(shown(&t, 0), "fghij");
            t.resize(columns, 3);
            assert_eq!(shown(&t, 0), expected, "the top row still holds the f");
        });
    }

    suite.test("resize-at-bottom-stays-at-bottom", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.resize(5, 3);
        assert!(t.term.is_viewport_at_bottom());
    });

    suite.test("each-screen-has-its-own", || {
        let mut t = T::new(10, 3);
        lines(&mut t, 5);
        t.term.scroll_viewport(-2);
        t.feed("\x1b[?1049h");
        assert!(t.term.is_viewport_at_bottom());
        t.term.scroll_viewport(-2);
        assert!(t.term.is_viewport_at_bottom(), "the alternate screen has no history");
        t.feed("\x1b[?1049l");
        assert_eq!(shown(&t, 0), "L0");
    });
}
