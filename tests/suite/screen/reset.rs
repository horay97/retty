use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::Color;
use retty_tests::term::{T, trim_lines};

pub fn register(suite: &mut Suite) {
    suite.test("full-reset-with-a-non-empty-pen", || {
        let mut t = T::new(80, 80);
        t.csi("38;2;255;0;127m");
        t.csi("48;2;255;0;127m");
        t.feed("\x1bc");
        assert_eq!(t.at(t.x(), t.y()).bg, Color::Default);
        t.print(&['A' as u32]);
        assert_eq!((t.at(0, 0).fg, t.at(0, 0).bg), (Color::Default, Color::Default));
    });
    suite.test("full-reset-keeps-the-width-outside-132-column-mode", || {
        let mut t = T::new(20, 4);
        t.feed("\x1b[?40h\x1bc");
        assert_eq!(t.columns(), 20);
        t.feed("\x1b[?40h\x1b[?3h\x1bc");
        assert_eq!(t.columns(), 80);
    });
    suite.test("full-reset-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://example.com");
        t.feed("\x1bc");
        t.print(&['A' as u32]);
        assert_eq!(t.link(0, 0), "");
    });
    suite.test("full-reset-with-a-non-empty-saved-cursor", || {
        let mut t = T::new(80, 80);
        t.csi("38;2;255;0;127m");
        t.csi("48;2;255;0;127m");
        t.feed("\x1b7");
        t.feed("\x1bc");
        assert_eq!(t.at(t.x(), t.y()).bg, Color::Default);
        t.print(&['A' as u32]);
        assert_eq!(t.at(0, 0).fg, Color::Default);
    });
    suite.test("full-reset-origin-mode", || {
        let mut t = T::new(10, 10);
        t.set_cursor_pos(3, 5);
        t.set(6, true);
        t.feed("\x1bc");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert!(!t.mode(6));
    });
    suite.test("soft-reset-modes", || {
        let mut t = T::new(10, 10);
        t.set_ansi(4, true);
        t.set(6, true);
        t.set(7, false);
        t.set(45, true);
        t.set(25, false);
        t.set(1, true);
        t.set(66, true);
        t.set(2004, true);
        t.csi("!p");
        assert!(!t.ansi_mode(4));
        assert!(!t.mode(6));
        assert!(t.mode(7));
        assert!(!t.mode(45));
        assert!(t.mode(25));
        assert!(!t.mode(1));
        assert!(!t.mode(66));
        assert!(t.mode(2004));
    });
    suite.test("soft-reset-margins", || {
        let mut t = T::new(10, 10);
        t.set_top_and_bottom_margin(3, 4);
        t.set(69, true);
        t.set_left_and_right_margin(5, 6);
        t.csi("!p");
        assert!(!t.mode(69));
        t.set(6, true);
        t.set_cursor_pos(1, 1);
        assert_eq!((t.x(), t.y()), (0, 0));
        t.set_cursor_pos(99, 99);
        assert_eq!((t.x(), t.y()), (9, 9));
    });
    suite.test("soft-reset-keeps-the-cursor-and-screen", || {
        let mut t = T::new(10, 10);
        t.print_string("hello");
        t.set_cursor_pos(6, 5);
        t.csi("!p");
        assert_eq!((t.x(), t.y()), (4, 5));
        assert_eq!(t.plain_string(), trim_lines("hello"));
    });
    suite.test("soft-reset-saved-cursor", || {
        let mut t = T::new(10, 10);
        t.set_cursor_pos(6, 5);
        t.csi("1m");
        t.feed("\x1b7");
        t.csi("!p");
        t.feed("\x1b8");
        assert_eq!((t.x(), t.y()), (0, 0));
        t.print(&['A' as u32]);
        assert!(!t.bold(0, 0));
    });
    suite.test("soft-reset-pen-protection-and-charsets", || {
        let mut t = T::new(10, 10);
        t.csi("1m");
        t.csi("1\"q");
        t.feed("\x1b(0");
        t.csi("!p");
        assert!(!t.protected_pen());
        t.print(&['`' as u32]);
        assert_eq!(t.codepoint(0, 0), '`' as u32);
        assert!(!t.bold(0, 0));
    });
    suite.test("soft-reset-ends-iso-protection-for-erase", || {
        let mut t = T::new(10, 10);
        t.feed("\x1bV");
        t.print(&['A' as u32]);
        t.feed("\x1bW");
        t.csi("!p");
        t.csi("2J");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("soft-reset-palette", || {
        let mut t = T::new(10, 10);
        let one = t.query("\x1b]4;1;?\x1b\\");
        let other = t.query("\x1b]4;200;?\x1b\\");
        t.feed("\x1b]4;1;rgb:ff/00/00\x1b\\\x1b]4;200;rgb:ff/00/00\x1b\\");
        t.csi("!p");
        assert_eq!(t.query("\x1b]4;1;?\x1b\\"), one);
        assert_eq!(t.query("\x1b]4;200;?\x1b\\"), other);
    });
    suite.test("full-reset-clears-alt-screen-kitty-keyboard-state", || {
        let mut t = T::new(10, 10);
        t.set(1049, true);
        t.csi(">29u");
        t.set(1049, false);
        t.feed("\x1bc");
        t.set(1049, true);
        assert_eq!(t.query("\x1b[?u"), "\x1b[?0u");
    });
    suite.test("decstr-dispatch", || {
        for (body, resets) in [("!p", true), ("1!p", false), ("?!p", false), ("$p", false)] {
            let mut t = T::new(10, 3);
            t.set(6, true);
            t.csi(body);
            assert_ne!(t.mode(6), resets, "{body}");
        }
    });
    suite.test("full-reset", || {
        let mut t = T::new(80, 24);
        t.feed("Hello\x1b[10;20H\x1b[5;20r\x1b[?7l");
        t.feed("\x1bc");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert_eq!(t.query("\x1bP$qr\x1b\\"), "\x1bP1$r1;24r\x1b\\");
        assert!(t.mode(7));
    });
    suite.test("soft-reset", || {
        let mut s = K::new();
        s.feed("hello\x1b[!p");
        s.expect_line(0, "hello");

        let mut s = K::new();
        s.feed("hello");
        s.reset();
        s.expect_line(0, "");

        let mut s = K::new();
        s.feed("\x1b[1m\x1b[31m\x1b[!px");
        assert!(!s.bold(0, 0));
        assert_eq!(s.at(0, 0).fg, Color::Default);

        let mut s = K::new();
        s.set_cursor_pos(3, 4);
        s.expect_pos(3, 2);
        s.feed("\x1b[!p");
        s.expect_pos(3, 2);

        let mut s = K::new();
        s.feed("abcde");
        s.set_ansi(4, true);
        s.feed("\x1b[!p");
        s.cursor_to(0, 0);
        s.feed("X");
        s.expect_line(0, "Xbcde");

        let mut s = K::new();
        s.feed("\x1b[?1049h");
        assert!(s.mode(1049));
        s.feed("\x1b[!p");
        assert!(s.mode(1049));
        s.reset();
        assert!(!s.mode(1049));
    });
}
