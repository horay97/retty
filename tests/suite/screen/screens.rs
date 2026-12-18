use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Color, Event, Flags, Point};
use retty_tests::term::T;

pub fn register(suite: &mut Suite) {
    screens(suite);
    alternate(suite);
    suite.test("insert-and-origin-modes-survive-a-screen-switch", || {
        let mut t = T::new(10, 5);
        t.feed("\x1b[4h\x1b[?6h\x1b[?1049h");
        assert_eq!(t.query("\x1b[4$p\x1b[?6$p"), "\x1b[4;1$y\x1b[?6;1$y");
        t.feed("\x1b[?1049l");
        assert_eq!(t.query("\x1b[4$p\x1b[?6$p"), "\x1b[4;1$y\x1b[?6;1$y");
    });
    suite.test("alt-screen", || {
        let mut t = T::new(10, 5);
        t.feed("Primary");
        assert!(!t.term.is_alternate());
        t.set(1049, true);
        assert!(t.term.is_alternate());
        t.feed("Alt");
        t.set(1049, false);
        assert!(!t.term.is_alternate());
        assert_eq!(t.plain_string(), "Primary");
    });
}

fn screens(suite: &mut Suite) {
    suite.test("full-reset-leaves-132-columns", || {
        let mut t = T::new(80, 25);
        t.feed("\x1b[?40h\x1b[?3h");
        assert_eq!(t.columns(), 132);
        t.feed("\x1bc");
        assert_eq!(t.columns(), 80);
        t.feed("\x1b[?3h");
        assert_eq!(t.columns(), 80);
    });
    suite.test("full-reset-clears-history", || {
        let mut t = T::new(10, 3);
        for i in 0..8 {
            t.feed(format!("{i}\r\n"));
        }
        assert!(t.history() > 0);
        t.feed("\x1b[!p");
        assert!(t.history() > 0);
        t.feed("\x1b[?1049h\x1bc");
        assert!(!t.term.is_alternate());
        assert_eq!(t.history(), 0);
        assert_eq!(t.contents(), "");
        for i in 0..8 {
            t.feed(format!("{i}\r\n"));
        }
        assert_eq!(t.row_text(t.history()).trim(), "6");
        assert_eq!(t.row_text(0).trim(), "0");
    });

    let command = "\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07one\r\ntwo\r\n\x1b]133;D;0\x07";
    let prompt = format!("{command}\x1b]133;A\x07$ \x1b]133;B\x07");
    let running = &command[..command.find("\x1b]133;D").unwrap()];
    let ctrl_l = "\x1b[H\x1b[2J";
    let kept = "$ ls\none\ntwo\n$";
    let cases: [(&str, String, String, usize, String); 10] = [
        ("prompt", prompt.clone(), ctrl_l.into(), 4, kept.into()),
        ("typed-input", format!("{prompt}echo"), ctrl_l.into(), 4, format!("{kept} echo")),
        (
            "input-only",
            "one\r\ntwo\r\n\x1b]133;B\x07echo\r\nmore".into(),
            ctrl_l.into(),
            4,
            "one\ntwo\necho\nmore".into(),
        ),
        ("cursor-left-below", prompt.clone(), "\x1b[5;1H\x1b[2J".into(), 4, kept.into()),
        ("twice", prompt.clone(), ctrl_l.repeat(2), 4, kept.into()),
        ("no-marks", "$ ls\r\none\r\ntwo\r\n$ ".into(), ctrl_l.into(), 0, String::new()),
        ("running", format!("{running}three"), ctrl_l.into(), 0, String::new()),
        ("output-after-prompt", format!("{prompt}\r\n\x1b]133;C\x07out"), ctrl_l.into(), 0, String::new()),
        ("erase-below", prompt.clone(), "\x1b[H\x1b[J".into(), 0, String::new()),
        ("alternate-screen", format!("\x1b[?1049h{prompt}"), format!("{ctrl_l}\x1b[?1049l"), 0, String::new()),
    ];
    for (name, setup, clear, history, contents) in cases {
        suite.test(format!("erase-display-at-prompt/{name}"), move || {
            let mut t = T::new(20, 6);
            t.feed(format!("{setup}{clear}"));
            assert_eq!(t.term.primary().grid.history(), history);
            assert_eq!(t.contents(), contents);
            for row in 0..t.lines() {
                assert_eq!(t.row_text(t.line(row)).trim(), "");
            }
        });
    }

    let history = "old\r\n".repeat(8);
    let cases: [(&str, String, bool, [&str; 4], usize); 7] = [
        ("prompt", format!("{history}\x1b]133;A\x07$ \x1b]133;B\x07echo"), true, ["", "", "", ""], 6),
        ("input-only", format!("{history}\x1b]133;B\x07echo"), true, ["", "", "", ""], 4),
        ("output-on-prompt-row", format!("{history}\x1b]133;A\x07$ \x1b]133;C\x07out"), true, ["", "", "", ""], 5),
        ("running", format!("{history}\x1b]133;C\x07one\r\ntwo\r\nthr"), false, ["thr", "", "", ""], 3),
        ("no-marks", format!("{history}one\r\ntwo\r\n$ "), false, ["$", "", "", ""], 2),
        ("cursor-at-top", "one\r\ntwo\x1b[H".into(), false, ["one", "two", "", ""], 0),
        ("margins", format!("{history}one\r\ntwo\x1b[?69h\x1b[2;3r\x1b[2;4s\x1b[4;1H"), false, ["two", "", "", ""], 0),
    ];
    for (name, setup, prompt, rows, cursor_x) in cases {
        suite.test(format!("clear-buffer/{name}"), move || {
            let mut t = T::new(20, 4);
            t.feed(&setup);
            assert!(t.history() > 0 || name == "cursor-at-top");
            t.term.start_selection(Point::new(0, 0), false);
            t.term.extend_selection(Point::new(0, 2), false);
            let cursor_y = t.y();
            assert_eq!(t.term.clear_buffer(), prompt);
            assert_eq!(t.history(), 0);
            assert!(t.term.selection().is_none());
            let actual: Vec<String> = (0..4).map(|row| t.row_text(row).trim().to_owned()).collect();
            assert_eq!(actual, rows);
            let y = if prompt { cursor_y } else { 0 };
            assert_eq!(t.cursor(), (cursor_x, y));
            t.feed("X");
            assert_eq!(&t.row_text(y)[cursor_x..=cursor_x], "X");
        });
    }

    suite.test("clear-buffer/alternate-screen", || {
        let mut t = T::new(20, 4);
        t.feed("old\r\n".repeat(8));
        t.feed("\x1b[?1049hone");
        assert!(!t.term.clear_buffer());
        assert!(t.term.primary().grid.history() > 0);
        assert_eq!(t.row_text(t.line(t.y())).trim(), "one");
    });
}

fn alternate(suite: &mut Suite) {
    suite.test("alternate-screen", || {
        let mut t = fixture();
        t.feed("primary\x1b[3;4H\x1b[?1049h");
        assert!(t.term.is_alternate());
        assert!(t.contents().is_empty());
        t.feed("alternate\x1b[?1049l");
        assert!(!t.term.is_alternate());
        assert_eq!(t.contents(), "primary");
        assert_eq!(t.cursor(), (3, 2));
        t.feed("\x1b[?1049h");
        assert!(t.contents().is_empty());
    });

    suite.test("alternate-clear-ignores-previous-app-background", || {
        let mut t = T::new(5, 3);
        t.feed("\x1b[?1049h\x1b[48;2;1;2;3mx\x1b[?1049l\x1b[?1049h");
        for y in 0..3 {
            for x in 0..5 {
                assert_eq!(t.at(x, y).bg, Color::Default);
            }
        }
    });

    for (mode, restores_primary_pen) in [(47, false), (1047, false), (1049, true)] {
        suite.test(format!("alternate-screen-keeps-pen/{mode}"), move || {
            let mut reference = T::new(5, 3);
            reference.feed("\x1b[31;1mA\x1b[0;32mB");
            let mut t = T::new(5, 3);
            t.feed(format!("\x1b[31;1m\x1b[?{mode}hA"));
            let (a, expected_a) = (t.at(0, 0), reference.at(0, 0));
            assert_eq!(t.codepoint(0, 0), 'A' as u32);
            assert_eq!((a.fg, a.flags), (expected_a.fg, expected_a.flags));
            t.feed(format!("\x1b[0;32m\x1b[?{mode}l\x1b[2;1HB"));
            let expected = reference.at(if restores_primary_pen { 0 } else { 1 }, 0);
            let b = t.at(0, 1);
            assert_eq!(t.codepoint(0, 1), 'B' as u32);
            assert_eq!((b.fg, b.flags - Flags::WRITTEN), (expected.fg, expected.flags - Flags::WRITTEN));
        });
    }

    suite.test("alternate-no-history", || {
        let mut t = T::new(5, 3);
        t.feed(format!("primary\x1b[?1049h{}", "x\r\n".repeat(100)));
        assert_eq!(t.history(), 0);
        t.feed("\x1b[?1049l");
        assert_eq!(t.contents(), "primary");
    });

    suite.test("history-limit", || {
        let mut t = T::new(10, 3);
        t.set_history(8);
        for i in 0..20 {
            t.feed(format!("{i}\r\n"));
        }
        assert_eq!(t.history(), 8);
        assert_eq!(t.row_text(0).trim(), "10");
        t.term.clear_history();
        assert_eq!(t.history(), 0);
        assert_eq!(t.row_text(0).trim(), "18");
    });

    let cases = [
        ("status", "\x1b[5n", "\x1b[0n"),
        ("cursor", "\x1b[3;4H\x1b[6n", "\x1b[3;4R"),
        ("size", "\x1b[18t", "\x1b[8;6;20t"),
    ];
    for (name, query, reply) in cases {
        suite.test(format!("reports/{name}"), move || {
            let mut t = fixture();
            assert_eq!(t.query(query), reply);
        });
    }

    for (name, ending) in [("BEL", "\x07"), ("ST", "\x1b\\")] {
        suite.test(format!("osc-title/{name}"), move || {
            let mut t = fixture();
            for byte in format!("\x1b]2;title 界{ending}").bytes() {
                t.feed([byte]);
            }
            let titles: Vec<String> = t
                .term
                .take_events()
                .into_iter()
                .filter_map(|event| match event {
                    Event::TitleChanged(title) => Some(title),
                    _ => None,
                })
                .collect();
            assert_eq!(titles, ["title 界"]);
            assert!(t.contents().is_empty());
        });
    }

    suite.test("hyperlinks", || {
        let mut t = fixture();
        t.feed("\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ plain");
        assert_eq!(link_uri(&t, 1, 0), "https://example.com");
        assert!(link_uri(&t, 6, 0).is_empty());
    });

    for mode in [47, 1047, 1049] {
        suite.test(format!("alternate-mode-retention/mode-{mode}"), move || {
            let mut t = T::new(10, 4);
            t.feed(format!("primary\x1b[?{mode}h\x1b[Halternate\x1b[?{mode}l"));
            assert_eq!(t.contents(), "primary");
            t.feed(format!("\x1b[?{mode}h"));
            assert_eq!(t.contents(), if mode == 47 { "alternate" } else { "" });
            t.feed(format!("\x1b[?{mode}l"));
            assert_eq!(t.contents(), "primary");
        });
    }
}
