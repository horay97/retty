use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Color, Flags, Modes, MouseTracking};
use retty_tests::term::{T, trim_lines};

pub fn register(suite: &mut Suite) {
    cursor(suite);
    saved_cursor(suite);
    counts(suite);
    suite.test("set-cursor-pos-saturates-overflowing-origin-offsets", || {
        let mut t = T::new(10, 10);
        t.set_top_and_bottom_margin(3, 8);
        t.set(69, true);
        t.set_left_and_right_margin(4, 9);
        t.set(6, true);
        t.set_cursor_pos(99999, 99999);
        assert_eq!((t.x(), t.y()), (8, 7));
    });
    suite.test("set-cursor-row-and-set-cursor-col-in-origin-mode", || {
        let mut t = T::new(10, 10);
        t.set_top_and_bottom_margin(3, 8);
        t.set(69, true);
        t.set_left_and_right_margin(4, 9);
        t.set(6, true);
        t.set_cursor_pos(2, 2);
        t.csi("1G");
        assert_eq!((t.x(), t.y()), (3, 3));
        t.csi("1d");
        assert_eq!((t.x(), t.y()), (3, 2));
    });
    suite.test("cursor-row-relative-and-cursor-col-relative-in-origin-mode", || {
        let mut t = T::new(10, 10);
        t.set_top_and_bottom_margin(3, 8);
        t.set(69, true);
        t.set_left_and_right_margin(4, 9);
        t.set(6, true);
        t.set_cursor_pos(2, 2);
        t.csi("2a");
        assert_eq!((t.x(), t.y()), (6, 3));
        t.csi("2e");
        assert_eq!((t.x(), t.y()), (6, 5));
        t.csi("100a");
        t.csi("100e");
        assert_eq!((t.x(), t.y()), (8, 7));
    });
    suite.test("cursor-row-relative-and-cursor-col-relative-stop-at-screen-edge", || {
        let mut t = T::new(10, 10);
        t.set_cursor_pos(3, 4);
        t.csi("2a");
        t.csi("1e");
        assert_eq!((t.x(), t.y()), (5, 3));
        t.csi("99999a");
        t.csi("99999e");
        assert_eq!((t.x(), t.y()), (9, 9));
    });
    suite.test("linefeed-and-carriage-return", || {
        let mut t = T::new(80, 80);
        t.print_string("hello");
        t.feed("\r\n");
        t.print_string("world");
        assert_eq!((t.x(), t.y()), (5, 1));
        assert_eq!(t.plain_string(), trim_lines("hello\nworld"));
    });
    suite.test("linefeed-unsets-pending-wrap", || {
        let mut t = T::new(5, 80);
        t.print_string("hello");
        assert!(t.pending_wrap());
        t.feed("\n");
        assert!(!t.pending_wrap());
    });
    suite.test("linefeed-mode-automatic-carriage-return", || {
        let mut t = T::new(10, 10);
        t.set_ansi(20, true);
        t.print_string("123456");
        t.feed("\n");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("123456\nX"));
    });
    suite.test("carriage-return-unsets-pending-wrap", || {
        let mut t = T::new(5, 80);
        t.print_string("hello");
        assert!(t.pending_wrap());
        t.feed("\r");
        assert!(!t.pending_wrap());
    });
    suite.test("carriage-return-origin-mode-moves-to-left-margin", || {
        let mut t = T::new(5, 80);
        t.set(6, true);
        t.feed("\x1b7");
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.feed("\x1b8\r");
        assert_eq!(t.x(), 2);
    });
    suite.test("carriage-return-left-of-left-margin-moves-to-zero", || {
        let mut t = T::new(5, 80);
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.set_cursor_pos(1, 2);
        t.feed("\r");
        assert_eq!(t.x(), 0);
    });
    suite.test("carriage-return-right-of-left-margin-moves-to-left-margin", || {
        let mut t = T::new(5, 80);
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.set_cursor_pos(1, 4);
        t.feed("\r");
        assert_eq!(t.x(), 2);
    });
    suite.test("horizontal-tabs", || {
        let mut t = T::new(20, 5);
        t.print(&['1' as u32]);
        t.feed("\t");
        assert_eq!(t.x(), 8);
        t.feed("\t");
        assert_eq!(t.x(), 16);
        t.feed("\t");
        assert_eq!(t.x(), 19);
        t.feed("\t");
        assert_eq!(t.x(), 19);
    });
    suite.test("horizontal-tabs-starting-on-tabstop", || {
        let mut t = T::new(20, 5);
        t.set_cursor_pos(t.y(), 9);
        t.print(&['X' as u32]);
        t.set_cursor_pos(t.y(), 9);
        t.feed("\t");
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("        X       A"));
    });
    suite.test("horizontal-tabs-with-right-margin", || {
        let mut t = T::new(20, 5);
        t.set(69, true);
        t.set_left_and_right_margin(3, 6);
        t.set_cursor_pos(1, 1);
        t.print(&['X' as u32]);
        t.feed("\t");
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X    A"));
    });
    suite.test("horizontal-tabs-back", || {
        let mut t = T::new(20, 5);
        t.set_cursor_pos(1, 20);
        t.csi("Z");
        assert_eq!(t.x(), 16);
        t.csi("Z");
        assert_eq!(t.x(), 8);
        t.csi("Z");
        assert_eq!(t.x(), 0);
        t.csi("Z");
        assert_eq!(t.x(), 0);
    });
    suite.test("horizontal-tabs-back-starting-on-tabstop", || {
        let mut t = T::new(20, 5);
        t.set_cursor_pos(1, 9);
        t.print(&['X' as u32]);
        t.set_cursor_pos(1, 9);
        t.csi("Z");
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A       X"));
    });
    suite.test("horizontal-tabs-with-left-margin-in-origin-mode", || {
        let mut t = T::new(20, 5);
        t.set(69, true);
        t.set_left_and_right_margin(3, 6);
        t.set(6, true);
        t.set_cursor_pos(1, 2);
        t.print(&['X' as u32]);
        t.csi("Z");
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  AX"));
    });
    suite.test("horizontal-tab-back-with-cursor-before-left-margin", || {
        let mut t = T::new(20, 5);
        t.set(6, true);
        t.feed("\x1b7");
        t.set(69, true);
        t.set_left_and_right_margin(5, 0);
        t.feed("\x1b8");
        t.csi("Z");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X"));
    });
    suite.test("cursor-pos-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.set_cursor_pos(1, 1);
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("XBCDE"));
    });
    suite.test("cursor-pos-off-the-screen", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(500, 500);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\n\n    X"));
    });
    suite.test("cursor-pos-relative-to-origin", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(3, 4);
        t.set(6, true);
        t.set_cursor_pos(1, 1);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\nX"));
    });
    suite.test("cursor-pos-relative-to-origin-with-left-right", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(3, 4);
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set(6, true);
        t.set_cursor_pos(1, 1);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n  X"));
    });
    suite.test("cursor-pos-limits-with-full-scroll-region", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(3, 4);
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set(6, true);
        t.set_cursor_pos(500, 500);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\n    X"));
    });
    suite.test("set-cursor-pos-original-test", || {
        let mut t = T::new(80, 80);
        assert_eq!((t.x(), t.y()), (0, 0));
        t.set_cursor_pos(0, 0);
        assert_eq!((t.x(), t.y()), (0, 0));
        t.set_cursor_pos(81, 81);
        assert_eq!((t.x(), t.y()), (79, 79));
        t.set_cursor_pos(0, 80);
        t.print(&['c' as u32]);
        assert!(t.pending_wrap());
        t.set_cursor_pos(0, 80);
        assert!(!t.pending_wrap());
        t.set(6, true);
        t.set_cursor_pos(81, 81);
        assert_eq!((t.x(), t.y()), (79, 79));
        t.set_top_and_bottom_margin(10, 80);
        t.set_cursor_pos(0, 0);
        assert_eq!((t.x(), t.y()), (0, 9));
        t.set_cursor_pos(1, 1);
        assert_eq!((t.x(), t.y()), (0, 9));
        t.set_cursor_pos(100, 0);
        assert_eq!((t.x(), t.y()), (0, 79));
        t.set_top_and_bottom_margin(10, 11);
        t.set_cursor_pos(2, 0);
        assert_eq!((t.x(), t.y()), (0, 10));
    });
    suite.test("cursor-up-basic", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.csi("10A");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines(" X\n\nA"));
    });
    suite.test("cursor-up-below-top-scroll-margin", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(2, 4);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.csi("5A");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n X\nA"));
    });
    suite.test("cursor-up-above-top-scroll-margin", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(3, 5);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 1);
        t.csi("10A");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\n\nA"));
    });
    suite.test("cursor-up-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1A");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("cursor-left-no-wrap", || {
        let mut t = T::new(10, 5);
        t.print_string("A\nB");
        t.csi("10D");
        assert_eq!(t.plain_string(), trim_lines("A\nB"));
    });
    suite.test("cursor-left-stops-at-left-margin", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.set_cursor_pos(1, 4);
        t.csi("100D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X"));
    });
    suite.test("cursor-left-left-of-left-margin", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_left_and_right_margin(4, 0);
        t.set_cursor_pos(1, 3);
        t.csi("100D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X"));
    });
    suite.test("backspace-at-left-margin", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.set_cursor_pos(1, 3);
        t.feed("\x08");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X"));
    });
    suite.test("cursor-left-unsets-pending-wrap-state", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1D");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCXE"));
    });
    suite.test("cursor-left-unsets-pending-wrap-state-with-longer-jump", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("3D");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("AXCDE"));
    });
    suite.test("cursor-left-reverse-wrap-with-pending-wrap-state", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1D");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("cursor-left-reverse-wrap-with-pending-wrap-above-top-margin", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.print_string("AB");
        t.feed("\x1b7");
        t.set_left_and_right_margin(2, 5);
        t.set_top_and_bottom_margin(3, 5);
        t.feed("\x1b8");
        assert!(t.pending_wrap());
        t.csi("1D");
        assert!(!t.pending_wrap());
        assert_eq!((t.x(), t.y()), (1, 0));
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("AX"));
    });
    suite.test("cursor-left-reverse-wrap-extended-with-pending-wrap-state", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(1045, true);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1D");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("cursor-left-reverse-wrap", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.print_string("ABCDE1");
        t.csi("2D");
        t.print(&['X' as u32]);
        assert!(t.pending_wrap());
        assert_eq!(t.plain_string(), trim_lines("ABCDX\n1"));
    });
    suite.test("cursor-left-reverse-wrap-with-no-soft-wrap", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.print_string("ABCDE\n1");
        t.csi("2D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDE\nX"));
    });
    suite.test("cursor-left-reverse-wrap-before-left-margin", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.set_top_and_bottom_margin(3, 0);
        t.csi("1D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\nX"));
    });
    suite.test("cursor-left-extended-reverse-wrap", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(1045, true);
        t.print_string("ABCDE\n1");
        t.csi("2D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX\n1"));
    });
    suite.test("cursor-left-extended-reverse-wrap-bottom-wraparound", || {
        let mut t = T::new(5, 3);
        t.set(7, true);
        t.set(1045, true);
        t.print_string("ABCDE\n1");
        t.csi("7D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n1\n    X"));
    });
    suite.test("cursor-left-extended-reverse-wrap-is-priority-if-both-set", || {
        let mut t = T::new(5, 3);
        t.set(7, true);
        t.set(45, true);
        t.set(1045, true);
        t.print_string("ABCDE\n1");
        t.csi("7D");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n1\n    X"));
    });
    suite.test("cursor-left-extended-reverse-wrap-above-top-scroll-region", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(1045, true);
        t.set_top_and_bottom_margin(3, 0);
        t.set_cursor_pos(2, 1);
        t.csi("1000D");
        assert_eq!((t.x(), t.y()), (0, 0));
    });
    suite.test("cursor-left-reverse-wrap-on-first-row", || {
        let mut t = T::new(5, 5);
        t.set(7, true);
        t.set(45, true);
        t.set_top_and_bottom_margin(3, 0);
        t.set_cursor_pos(1, 2);
        t.csi("1000D");
        assert_eq!((t.x(), t.y()), (0, 0));
    });
    suite.test("cursor-down-basic", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.csi("10B");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A\n\n\n\n X"));
    });
    suite.test("cursor-down-above-bottom-scroll-margin", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.print(&['A' as u32]);
        t.csi("10B");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A\n\n X"));
    });
    suite.test("cursor-down-below-bottom-scroll-margin", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.print(&['A' as u32]);
        t.set_cursor_pos(4, 1);
        t.csi("10B");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A\n\n\n\nX"));
    });
    suite.test("cursor-down-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1B");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n    X"));
    });
    suite.test("cursor-right-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1C");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("cursor-right-to-the-edge-of-screen", || {
        let mut t = T::new(5, 5);
        t.csi("100C");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("    X"));
    });
    suite.test("cursor-right-left-of-right-margin", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_left_and_right_margin(1, 3);
        t.csi("100C");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X"));
    });
    suite.test("cursor-right-right-of-right-margin", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_left_and_right_margin(1, 3);
        t.set_cursor_pos(1, 4);
        t.csi("100C");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("    X"));
    });
    suite.test("save-cursor", || {
        let mut t = T::new(3, 3);
        t.csi("1m");
        t.set(6, true);
        t.feed("\x1b7");
        t.csi("0m");
        t.set(6, false);
        t.feed("\x1b8");
        assert!(t.mode(6));
        t.print(&['A' as u32]);
        assert!(t.bold(0, 0));
    });
    suite.test("save-cursor-position", || {
        let mut t = T::new(10, 5);
        t.set_cursor_pos(1, 5);
        t.print(&['A' as u32]);
        t.feed("\x1b7");
        t.set_cursor_pos(1, 1);
        t.print(&['B' as u32]);
        t.feed("\x1b8");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B   AX"));
    });
    suite.test("save-cursor-pending-wrap-state", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(1, 5);
        t.print(&['A' as u32]);
        t.feed("\x1b7");
        t.set_cursor_pos(1, 1);
        t.print(&['B' as u32]);
        t.feed("\x1b8");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B   A\nX"));
    });
    suite.test("save-cursor-origin-mode", || {
        let mut t = T::new(10, 5);
        t.set(6, true);
        t.feed("\x1b7");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_top_and_bottom_margin(2, 4);
        t.feed("\x1b8");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X"));
    });
    suite.test("save-cursor-protected-pen", || {
        let mut t = T::new(10, 5);
        t.feed("\x1bV");
        assert!(t.protected_pen());
        t.set_cursor_pos(1, 10);
        t.feed("\x1b7");
        t.feed("\x1bW");
        assert!(!t.protected_pen());
        t.feed("\x1b8");
        assert!(t.protected_pen());
    });
    suite.test("save-cursor-doesnt-modify-hyperlink-state", || {
        let mut t = T::new(3, 3);
        t.start_hyperlink("http://example.com");
        t.feed("\x1b7");
        t.print(&['A' as u32]);
        assert_eq!(t.link(0, 0), "http://example.com");
        t.feed("\x1b8");
        t.print(&['B' as u32]);
        assert_eq!(t.link(0, 0), "http://example.com");
    });
    suite.test("tab-clear-single", || {
        let mut t = T::new(30, 5);
        t.feed("\t");
        t.csi("g");
        t.set_cursor_pos(1, 1);
        t.feed("\t");
        assert_eq!(t.x(), 16);
    });
    suite.test("tab-clear-all", || {
        let mut t = T::new(30, 5);
        t.csi("3g");
        t.set_cursor_pos(1, 1);
        t.feed("\t");
        assert_eq!(t.x(), 29);
    });
    suite.test("saved-cursor-survives-repeated-widening", || {
        let mut t = T::new(4, 5);
        t.print_string("abc\nAAA|");
        t.feed("\x1b7");
        t.resize(5, 5);
        t.resize(6, 5);
        t.feed("\x1b8");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("abc\nAAA|X"));
    });
    suite.test("save-cursor-resize", || {
        let mut t = T::new(10, 5);
        t.set_cursor_pos(1, 10);
        t.feed("\x1b7");
        t.resize(5, 5);
        t.feed("\x1b8");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("    X"));
    });
    suite.test("cursor-right-cuf", || {
        let mut t = T::new(20, 2);
        t.csi("C");
        assert_eq!(t.x(), 1);
        t.csi("5C");
        assert_eq!(t.x(), 6);
        t.csi("5;4C");
        assert_eq!(t.x(), 6);
        t.csi("?3C");
        assert_eq!(t.x(), 6);
    });
    suite.test("scosc", || {
        let mut t = T::new(10, 5);
        t.set_cursor_pos(3, 4);
        t.csi("s");
        t.set_cursor_pos(1, 1);
        t.csi("u");
        assert_eq!((t.x(), t.y()), (3, 2));
    });
    suite.test("scorc", || {
        let mut t = T::new(10, 5);
        t.set_cursor_pos(2, 6);
        t.csi("s");
        t.set_cursor_pos(5, 1);
        t.csi("u");
        assert_eq!((t.x(), t.y()), (5, 1));
    });
    suite.test("csi-w-clear-tab-stops", || {
        assert_eq!(tab_stops_after("\x1b[9G\x1b[2W"), [16, 19, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[5W"), [19, 19, 19, 19]);
    });
    suite.test("cursor-movement-with-two-parameters-is-ignored", || {
        for sequence in
            ["2;3A", "2;3B", "2;3C", "2;3D", "2;3E", "2;3F", "2;3G", "2;3I", "2;3Z", "2;3`", "2;3a", "2;3d", "2;3e"]
        {
            let mut t = T::new(10, 10);
            t.set_cursor_pos(5, 5);
            t.csi(sequence);
            assert_eq!((t.x(), t.y()), (4, 4), "{sequence}");
        }
    });
    suite.test("csi-w-tab-set", || {
        assert_eq!(tab_stops_after("\x1b[4G\x1b[W"), [3, 8, 16, 19]);
        assert_eq!(tab_stops_after("\x1b[4G\x1b[0W"), [3, 8, 16, 19]);
        assert_eq!(tab_stops_after("\x1b[4G\x1b[>W"), [8, 16, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[4G\x1b[99W"), [8, 16, 19, 19]);
    });
    suite.test("csi-w-reset-tab-stops", || {
        assert_eq!(tab_stops_after("\x1b[3g\x1b[?2W"), [19, 19, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[3g\x1b[?5W"), [8, 16, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[3g\x1b[?1;2;3W"), [19, 19, 19, 19]);
    });
    suite.test("tab-clear-with-no-param-clears-the-current-stop", || {
        assert_eq!(tab_stops_after("\x1b[9G\x1b[g"), [16, 19, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[9G\x1b[0g"), [16, 19, 19, 19]);
        assert_eq!(tab_stops_after("\x1b[3g"), [19, 19, 19, 19]);
    });
    suite.test("tab-clear-with-overflowing-param", || {
        let mut t = T::new(20, 2);
        t.feed("\x1b[388888888888888888888888888888888888g\x1b[0m");
    });
    suite.test("tabs", || {
        let mut t = T::new(80, 10);
        t.feed("A\tB");
        assert_eq!(t.x(), 9);
        assert_eq!(t.plain_string(), trim_lines("A       B"));
    });
    suite.test("cursor-save-and-restore", || {
        let mut t = T::new(80, 24);
        t.set_cursor_pos(10, 15);
        assert_eq!((t.x(), t.y()), (14, 9));
        t.feed("\x1b7");
        t.set_cursor_pos(1, 1);
        assert_eq!((t.x(), t.y()), (0, 0));
        t.feed("\x1b8");
        assert_eq!((t.x(), t.y()), (14, 9));
    });
    suite.test("relative-moves-and-index", || {
        let mut s = K::new();
        s.feed("12345".repeat(5));
        s.csi("2A");
        s.expect_pos(4, 2);
        s.csi("F");
        s.expect_pos(0, 1);
        s.csi("3C");
        s.expect_pos(3, 1);
        s.cursor_back(1);
        s.expect_pos(2, 1);
        s.csi("1B");
        s.expect_pos(2, 2);
        s.csi("5E");
        s.expect_pos(0, 4);

        let mut s = K::new();
        s.feed("12345".repeat(5));
        s.feed("\x1bD");
        s.expect_line(4, "");
        for row in 0..4 {
            s.expect_line(row, "12345");
        }
        s.feed("\r");
        s.feed("12345".repeat(5));
        s.csi("5A");
        s.feed("\x1bM");
        s.expect_line(0, "");
        for row in 1..5 {
            s.expect_line(row, "12345");
        }
    });
    suite.test("backspace-wide-characters", || {
        let mut s = K::new();
        s.feed("⛅");
        assert_eq!(s.x(), 2);
        s.feed("\x08 \x08");
        assert_eq!(s.x(), 1);
    });
    suite.test("tab-stops-set-clear-and-resize", || {
        let mut s = K::sized(80, 2, 5);
        s.set_cursor_pos(1, 1);
        s.csi("3g");
        for _ in (1..79).step_by(3) {
            s.csi("3C");
            s.feed("\x1bH");
        }
        s.set_cursor_pos(1, 4);
        for _ in (4..79).step_by(6) {
            s.csi("0g");
            s.csi("6C");
        }
        s.set_cursor_pos(1, 7);
        s.csi("2g");
        s.set_cursor_pos(1, 1);
        for _ in (1..79).step_by(6) {
            s.feed("\t*");
        }
        s.set_cursor_pos(2, 2);
        let expected: String = (0..13).map(|i| format!("{}*", " ".repeat(if i == 0 { 6 } else { 5 }))).collect();
        assert_eq!(s.line_text(0), expected);

        let mut s = K::sized(4, 2, 5);
        s.feed("aaaX\tbbbb");
        assert_eq!(s.line_text(0) + &s.line_text(1), "aaaXbbbb");

        let mut s = K::sized(20, 2, 5);
        s.csi("3g");
        s.csi("?5W");
        s.set_cursor_pos(1, 1);
        s.feed("\t");
        assert_eq!(s.x(), 8);
        s.feed("\t");
        assert_eq!(s.x(), 16);

        let mut s = K::sized(20, 2, 5);
        s.csi("3g");
        s.set_cursor_pos(1, 5);
        s.feed("\x1bH");
        s.set_cursor_pos(1, 13);
        s.feed("\x1bH");
        s.resize(30, 2);
        s.set_cursor_pos(1, 1);
        for x in [4, 12, 24] {
            s.feed("\t");
            assert_eq!(s.x(), x);
        }
        s.resize(15, 2);
        s.set_cursor_pos(1, 1);
        for x in [4, 12] {
            s.feed("\t");
            assert_eq!(s.x(), x);
        }

        let mut s = K::sized(20, 2, 5);
        s.feed("\x1b[?1049h");
        s.csi("3g");
        s.set_cursor_pos(1, 5);
        s.feed("\x1bH");
        s.resize(30, 2);
        s.set_cursor_pos(1, 1);
        s.feed("\t");
        assert_eq!(s.x(), 4);
    });
    suite.test("backspace-stops-at-wrapped-row-start", || {
        let mut s = K::new();
        let q = "aaaaa";
        for bs in [true, false] {
            let backspace = |s: &mut K| {
                if bs {
                    s.feed("\x08 \x08");
                } else {
                    s.cursor_back(1);
                    s.feed(" ");
                    s.cursor_back(1);
                }
            };
            s.reset();
            s.feed(q);
            s.feed("b");
            backspace(&mut s);
            assert_eq!(s.line_text(0), q);
            s.expect_line(1, " ");
            assert_eq!(s.x(), 0);
            backspace(&mut s);
            assert_eq!(s.line_text(0), q);
            s.expect_pos(0, 1);
        }
        s.reset();
        s.feed("aaaaab");
        s.expect_pos(1, 1);
        s.feed("\x1b[100D");
        s.expect_pos(0, 1);
    });
}

fn cursor(suite: &mut Suite) {
    for rows in [1, 2, 5, 24] {
        for columns in [1, 2, 8, 80] {
            for y in [0usize, 1, 2, 5, 24, 25, 999] {
                for x in [0usize, 1, 2, 8, 80, 81, 999] {
                    suite.test(format!("cursor-position/{rows}x{columns}-{y},{x}"), move || {
                        let mut t = T::new(columns, rows);
                        t.feed(format!("\x1b[{y};{x}H"));
                        assert_eq!(
                            t.cursor(),
                            (x.saturating_sub(1).min(columns - 1), y.saturating_sub(1).min(rows - 1))
                        );
                        assert_eq!(t.history(), 0);
                    });
                }
            }
        }
    }

    for n in [0usize, 1, 2, 3, 5, 20, 999] {
        let distance = n.max(1);
        let cases = [
            ("up", 'A', (4, 2usize.saturating_sub(distance))),
            ("down", 'B', (4, (2 + distance).min(5))),
            ("right", 'C', ((4 + distance).min(19), 2)),
            ("left", 'D', (4usize.saturating_sub(distance), 2)),
            ("next-line", 'E', (0, (2 + distance).min(5))),
            ("previous-line", 'F', (0, 2usize.saturating_sub(distance))),
        ];
        for (name, command, expected) in cases {
            suite.test(format!("cursor-movement/{name}-{n}"), move || {
                let mut t = fixture();
                t.feed(format!("\x1b[3;5H\x1b[{n}{command}"));
                assert_eq!(t.cursor(), expected);
            });
        }
    }

    for (name, erase) in [("el1", "\x1b[1K"), ("ed1", "\x1b[1J")] {
        suite.test(format!("erase-left-keeps-soft-wrap/{name}"), move || {
            let mut t = T::new(5, 5);
            t.feed(format!("{}\x1b[2;3H{erase}", &"12345".repeat(5)[..24]));
            assert!(t.wrapped_line(1));
            assert_eq!(t.row_text(1), "   45");
            assert!(t.wrapped_line(2));
            assert_eq!(t.wrapped_line(0), name != "ed1");
        });
    }

    suite.test("pending-wrap", || {
        let mut t = T::new(5, 3);
        t.feed("hello");
        assert_eq!(t.row_text(0), "hello");
        assert_eq!(t.y(), 0);
        t.feed("X");
        assert_eq!(t.row_text(1), "X    ");
        assert_eq!(t.x(), 1);
        assert!(t.wrapped_line(0));
    });

    let vertical = [
        ("lf", "12345\nX", ["12345", "    X", "     "], (4, 1)),
        ("vt", "12345\x0bX", ["12345", "    X", "     "], (4, 1)),
        ("ff", "12345\x0cX", ["12345", "    X", "     "], (4, 1)),
        ("ind", "12345\x1bDX", ["12345", "    X", "     "], (4, 1)),
        ("lf-scrolls", "\x1b[3;1H12345\nX", ["     ", "12345", "    X"], (4, 2)),
        ("ri", "\x1b[2;1H12345\x1bMX", ["    X", "12345", "     "], (4, 0)),
        ("ri-scrolls", "12345\x1bMX", ["    X", "12345", "     "], (4, 0)),
        ("lf-in-margins", "\x1b[?69h\x1b[2;4s\x1b[1;2Habc\nX", [" abc ", "   X ", "     "], (3, 1)),
        ("vpa", "12345\x1b[2dX", ["12345", "    X", "     "], (4, 1)),
        ("cud-in-margins", "\x1b[?69h\x1b[2;4s\x1b[1;2Habc\x1b[BX", [" abc ", "   X ", "     "], (3, 1)),
        ("cuu-in-margins", "\x1b[?69h\x1b[2;4s\x1b[2;2Habc\x1b[AX", ["   X ", " abc ", "     "], (3, 0)),
        ("nel", "12345\x1bEX", ["12345", "X    ", "     "], (1, 1)),
        ("cr-lf", "12345\r\nX", ["12345", "X    ", "     "], (1, 1)),
    ];
    for (name, bytes, expected, cursor) in vertical {
        suite.test(format!("vertical-moves-cancel-pending-wrap/{name}"), move || {
            let mut t = T::new(5, 3);
            t.set_history(0);
            t.feed(bytes);
            assert_eq!(rows(&t, 3), expected);
            assert_eq!(t.cursor(), cursor);
            for row in 0..3 {
                assert!(!t.wrapped_line(row));
            }
        });
    }

    for (name, movement) in [("vpa", "\x1b[2d"), ("cud", "\x1b[B"), ("vpr", "\x1b[e")] {
        suite.test(format!("double-width-vertical-moves-cancel-pending-wrap/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("\x1b#6ABCD{movement}X"));
            assert_eq!(t.row_text(0).trim(), "ABCD");
            assert_eq!(t.row_text(1), "   X    ");
            assert_eq!(t.row_text(2).trim(), "");
        });
    }

    for reflow in [true, false] {
        suite.test(format!("narrowing-keeps-cursor-inside-double-width-row/reflow-{reflow}"), move || {
            let mut t = T::new(40, 8);
            t.feed("\x1b[1;15H\x1b#3");
            if reflow {
                t.resize(23, 5);
            } else {
                t.resize_without_reflow(23, 5);
            }
            assert_eq!(t.cursor(), (10, 0));
            t.feed("x");
            assert_eq!(t.text(t.at(10, 0)), "x");
        });
    }

    suite.test("forward-index-stops-at-double-width-row-end", || {
        let mut t = T::new(40, 8);
        t.feed("\x1b#6\x1b[1;20H\x1b9");
        assert_eq!(t.cursor(), (19, 0));
        t.feed("x");
        assert_eq!(t.text(t.at(19, 0)), "x");
    });

    for (wrap, cursor, q) in [(true, (1, 2), (0, 2)), (false, (19, 1), (19, 1))] {
        suite.test(format!("printing-past-scrolled-in-double-width-row/wrap-{wrap}"), move || {
            let mut t = T::new(40, 8);
            if !wrap {
                t.feed("\x1b[?7l");
            }
            t.feed("\x1b#3\n\x1b[21Ga\x1b[Tq");
            assert_eq!(t.cursor(), cursor);
            assert_eq!(t.text(t.at(q.0, q.1)), "q");
            assert_eq!(t.text(t.at(20, 2)), "a");
        });
    }

    suite.test("wrap-disabled", || {
        let mut t = T::new(5, 3);
        t.feed("\x1b[?7labcdefgh");
        assert_eq!(t.row_text(0), "abcdh");
        assert_eq!(t.y(), 0);
    });

    suite.test("carriage-return-cancels-wrap", || {
        let mut t = T::new(5, 3);
        t.feed("hello\rX");
        assert_eq!(t.row_text(0), "Xello");
        assert_eq!(t.y(), 0);
    });

    suite.test("backspace", || {
        let mut t = fixture();
        t.feed("\x08abc\x08X");
        assert_eq!(t.row_text(0).trim(), "abX");
    });

    suite.test("tab-stops", || {
        let mut t = fixture();
        t.feed("a\tb\tc");
        assert_eq!(t.codepoint(0, 0), 'a' as u32);
        assert_eq!(t.codepoint(8, 0), 'b' as u32);
        assert_eq!(t.codepoint(16, 0), 'c' as u32);
        t.feed("\x1b[Z");
        assert_eq!(t.x(), 16);
        t.feed("\x1b[Z");
        assert_eq!(t.x(), 8);
    });

    suite.test("custom-tab-stops", || {
        let mut t = fixture();
        t.feed("\x1b[3g\x1b[4G\x1bH\r\t");
        assert_eq!(t.x(), 3);
        t.feed("\x1b[g\r\t");
        assert_eq!(t.x(), 19);
    });

    suite.test("tab-stops-after-resize", || {
        let mut t = fixture();
        t.feed("\x1b[3g\x1b[4G\x1bH");
        t.resize(20, 10);
        t.feed("\r\t");
        assert_eq!(t.x(), 3);
        t.resize(40, 10);
        t.feed("\r\t");
        assert_eq!(t.x(), 3);
        t.feed("\t");
        assert_eq!(t.x(), 24);
    });

    suite.test("save-restore-cursor", || {
        let mut t = fixture();
        t.feed("\x1b[3;4H\x1b[31m\x1b7\x1b[1;1H\x1b[32m\x1b8X");
        assert_eq!(t.codepoint(3, 2), 'X' as u32);
        assert_eq!(t.at(3, 2).fg, Color::Named(1));
        assert_eq!(t.y(), 2);
    });

    suite.test("origin-margins", || {
        let mut t = fixture();
        t.feed("\x1b[2;5r\x1b[?6h\x1b[1;1HX");
        assert_eq!(t.codepoint(0, 1), 'X' as u32);
        t.feed("\x1b[999;999H");
        assert_eq!(t.y(), 4);
        t.feed("\x1b[?6l\x1b[H");
        assert_eq!(t.y(), 0);
    });

    suite.test("invalid-margins", || {
        let mut t = fixture();
        t.feed("\x1b[2;5r\x1b[5;2r");
        assert_eq!((t.term.margins().top, t.term.margins().bottom), (1, 4));
        t.feed("\x1b[r");
        assert_eq!((t.term.margins().top, t.term.margins().bottom), (0, 5));
    });

    suite.test("scroll-region", || {
        let mut t = T::new(5, 5);
        t.feed("1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r\x1b[4;1H\n");
        assert_eq!(t.row_text(0).trim(), "1");
        assert_eq!(t.row_text(1).trim(), "3");
        assert_eq!(t.row_text(2).trim(), "4");
        assert!(t.row_text(3).trim().is_empty());
        assert_eq!(t.row_text(4).trim(), "5");
        assert_eq!(t.history(), 0);
    });
}

fn saved_cursor(suite: &mut Suite) {
    for pending_wrap in [false, true] {
        let name = if pending_wrap { "pending-wrap" } else { "position" };
        suite.test(format!("saved-cursor-reflow/{name}"), move || {
            let mut t = T::new(2, 5);
            t.feed("1A2B");
            if !pending_wrap {
                t.feed("\x1b[2;2H");
            }
            t.feed("\x1b7");
            for width in [5, 6] {
                t.resize(width, 5);
            }
            t.feed("\x1b8X");
            assert_eq!(t.contents(), if pending_wrap { "1A2BX" } else { "1A2X" });
            assert_eq!(t.cursor(), (if pending_wrap { 5 } else { 4 }, 0));
        });
    }

    let text = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabc";
    for width in [8, 15, 20] {
        let mut cases = vec![("middle", "\x1b[3A", 35)];
        if width > 8 {
            cases.push(("start", "\x1b[5A\x1b[2G", 11));
        }
        cases.push(("end", "\x1b[D", 64));
        for (name, movement, index) in cases {
            suite.test(format!("saved-cursor-history-reflow/{name}-{width}"), move || {
                let mut t = T::new(10, 6);
                t.feed(format!("{text}{movement}\x1b7\x1b[6;1H"));
                t.resize(width, 6);
                t.feed("\x1b8Z");
                assert_eq!(t.contents(), format!("{}Z{}", &text[..index], &text[index + 1..]));
            });
        }
    }

    suite.test("saved-cursor-origin-and-charset", || {
        let mut t = T::new(10, 6);
        t.feed("\x1b[2;5r\x1b[?6h\x1b[2;3H\x1b(0\x1b7");
        t.feed("\x1b(B\x1b[?6l\x1b[H\x1b8q");
        assert!(t.term.modes().contains(Modes::ORIGIN));
        assert_eq!(t.text(t.at(2, 2)), "─");
        assert_eq!(t.query("\x1b[6n"), "\x1b[2;4R");
    });

    suite.test("saved-cursor-protected-pen", || {
        let mut t = fixture();
        t.feed("\x1b[1\"q\x1b7\x1b[0\"q\x1b8P\x1b[0\"qU\x1b[?2K");
        assert_eq!(t.row_text(0).trim(), "P");
        assert!(t.at(0, 0).flags.contains(Flags::PROTECTED));
        t.feed("\x1b[2K");
        assert!(t.row_text(0).trim().is_empty());
    });

    let cases = [
        ("insert", "\x1b[@", "AB CD     "),
        ("insert-clamped", "\x1b[99@", "AB        "),
        ("delete", "\x1b[P", "ABD       "),
        ("delete-clamped", "\x1b[99P", "AB        "),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("wide-horizontal-margin-editing/{name}"), move || {
            let mut t = T::new(10, 3);
            t.feed(format!("ABCD界\x1b[?69h\x1b[1;5s\x1b[3G{command}"));
            assert_eq!(t.row_text(0), expected);
            assert_eq!(wide_cell_error(&t), None);
            assert!((0..10).all(|x| !t.at(x, 0).is_spacer()));
        });
    }

    for (name, command, expected) in [
        ("up", "\x1b[1;3H\x1b[M", ["A  de  Z", "a      z", "12345678"]),
        ("down", "\x1b[1;3H\x1b[L", ["A      Z", "a  BC  z", "12345678"]),
    ] {
        suite.test(format!("wide-rectangular-scroll/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("A界BC界Z\r\na界de界z\r\n12345678\x1b[?69h\x1b[3;6s\x1b[1;2r{command}"));
            assert_eq!(rows(&t, 3), expected);
            assert_eq!(wide_cell_error(&t), None);
            assert_eq!(t.history(), 0);
        });
    }
}

fn counts(suite: &mut Suite) {
    suite.test("reset-modes", || {
        let mut t = fixture();
        t.feed("\x1b[?2004h\x1b[?1000h\x1b[?6h\x1b[31m\x1bc");
        assert!(!t.term.modes().contains(Modes::BRACKETED_PASTE));
        assert_eq!(t.term.mouse().tracking, MouseTracking::Off);
        assert!(!t.term.modes().contains(Modes::ORIGIN));
        assert_eq!(t.cursor(), (0, 0));
    });

    type Case = (&'static str, usize, &'static str, &'static [&'static str], (usize, usize));
    let cases: [Case; 10] = [
        ("pending", 5, "\x1b[?45hABCDE\x1b[DX", &["ABCDX", "", "", "", ""], (4, 0)),
        ("extended-pending", 5, "\x1b[?1045hABCDE\x1b[DX", &["ABCDX", "", "", "", ""], (4, 0)),
        ("soft-wrap", 5, "\x1b[?45hABCDE1\x1b[2DX", &["ABCDX", "1", "", "", ""], (4, 0)),
        ("hard-newline", 5, "\x1b[?45hABCDE\r\n1\x1b[2DX", &["ABCDE", "X", "", "", ""], (1, 1)),
        ("extended-hard-newline", 5, "\x1b[?1045hABCDE\r\n1\x1b[2DX", &["ABCDX", "1", "", "", ""], (4, 0)),
        ("extended-bottom", 3, "\x1b[?1045hABCDE\r\n1\x1b[7DX", &["ABCDE", "1", "    X"], (4, 2)),
        ("both-extended-wins", 3, "\x1b[?45h\x1b[?1045hABCDE\r\n1\x1b[7DX", &["ABCDE", "1", "    X"], (4, 2)),
        ("first-row", 5, "\x1b[?45h\x1b[3r\x1b[1;2H\x1b[1000D", &["", "", "", "", ""], (0, 0)),
        ("extended-above-region", 5, "\x1b[?1045h\x1b[3r\x1b[2;1H\x1b[1000D", &["", "", "", "", ""], (0, 0)),
        ("off", 5, "ABCDE1\x1b[2DX", &["ABCDE", "X", "", "", ""], (1, 1)),
    ];
    for (name, lines, input, expected, cursor) in cases {
        suite.test(format!("reverse-wrap/{name}"), move || {
            let mut t = T::new(5, lines);
            t.feed(input);
            let actual: Vec<String> = (0..lines).map(|y| t.row_text(t.line(y)).trim_end().to_owned()).collect();
            assert_eq!(actual, expected);
            assert_eq!(t.cursor(), cursor);
        });
    }

    suite.test("column-mode", || {
        let mut t = T::new(5, 5);
        t.feed("ABCDE\x1b[?3h");
        assert_eq!(t.columns(), 5);
        assert_eq!(t.query("\x1b[?3$p"), "\x1b[?3;2$y");
        t.feed("\x1b[?3l\x1b[?40h\x1b[?69h\x1b[2;3r\x1b[3;5s\x1b[48;5;100m\x1b[?3h");
        assert_eq!((t.columns(), t.lines()), (132, 5));
        assert_eq!(t.contents(), "");
        assert_eq!(t.cursor(), (0, 0));
        let margins = t.term.margins();
        assert_eq!((margins.top, margins.bottom, margins.left, margins.right), (0, 4, 0, 131));
        assert!(t.term.modes().contains(Modes::LEFT_RIGHT_MARGINS));
        assert_eq!(t.at(0, 0).bg, Color::Indexed(100));
        assert_eq!(t.query("\x1b[?3$p"), "\x1b[?3;1$y");
        t.feed("\x1b[0mX\x1b[?3l");
        assert_eq!(t.columns(), 80);
        assert_eq!(t.contents(), "");
    });

    suite.test("column-mode-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.feed("\x1b[?40hABCDE\x1b[?3hX");
        assert_eq!(&t.row_text(0)[..2], "X ");
        assert_eq!(t.cursor(), (1, 0));
    });

    suite.test("full-reset-state", || {
        let mut t = T::new(20, 6);
        t.feed("\x1b[1;38;5;9;48;5;10m\x1b7\x1b]8;;https://x.example\x1b\\\x1b(0\x1b[3g\x1b[2;4r\x1b[?6h\x1b[?7l\x1b[4h\x1b[?25l\x1b[?1049h\x1b[?1045h\x1bc");
        assert!(!t.term.is_alternate());
        assert_eq!(t.cursor(), (0, 0));
        assert_eq!((t.term.margins().top, t.term.margins().bottom), (0, 5));
        t.feed("\x1b8q\tB");
        assert_eq!(t.x(), 9);
        let q = t.at(0, 0);
        assert_eq!(t.text(q), "q");
        assert_eq!((q.fg, q.bg), (Color::Default, Color::Default));
        assert!(!q.flags.contains(Flags::BOLD));
        assert!(link_uri(&t, 0, 0).is_empty());
        assert_eq!(t.text(t.at(8, 0)), "B");
        t.feed(format!("\x1b[1;1H\x1b[1D\x1b[4;1HXYZ\x1b[1;1HW{}", "w".repeat(25)));
        assert_eq!(&t.row_text(3)[..3], "XYZ");
        assert_eq!(t.y(), 1);
        assert_eq!(t.query("\x1b[?6$p\x1b[?7$p\x1b[4$p\x1b[?25$p\x1b[?1045$p"), "\x1b[?6;2$y\x1b[?7;1$y\x1b[4;2$y\x1b[?25;1$y\x1b[?1045;2$y");
    });

    let blank = "        ";
    let full = ["abcdefgh", "ijklmnop", "qrstuvwx", "yz012345"];
    let cut = ["abcdefgh", "ijk     ", "qrstuvwx", "yz012345"];
    let columns = ["abc     ", "ijk     ", "qrs     ", "yz0     "];
    let lines = ["abcdefgh", blank, blank, blank];
    let cases = [
        ("SU", "S", [blank; 4], (3, 1), 4),
        ("SD", "T", [blank; 4], (3, 1), 0),
        ("IL", "L", lines, (0, 1), 0),
        ("DL", "M", lines, (0, 1), 0),
        ("ICH", "@", cut, (3, 1), 0),
        ("DCH", "P", cut, (3, 1), 0),
        ("ECH", "X", cut, (3, 1), 0),
        ("DECIC", "'}", columns, (3, 1), 0),
        ("DECDC", "'~", columns, (3, 1), 0),
        ("CHT", "I", full, (7, 1), 0),
        ("CBT", "Z", full, (0, 1), 0),
        ("CUU", "A", full, (3, 0), 0),
        ("CUD", "B", full, (3, 3), 0),
        ("CUF", "C", full, (7, 1), 0),
        ("CUB", "D", full, (0, 1), 0),
        ("CNL", "E", full, (0, 3), 0),
        ("CPL", "F", full, (0, 0), 0),
        ("CHA", "G", full, (7, 1), 0),
        ("VPA", "d", full, (3, 3), 0),
        ("HPR", "a", full, (7, 1), 0),
        ("VPR", "e", full, (3, 3), 0),
        ("SU-margins", "r-SU", ["abcdefgh", blank, blank, "yz012345"], (0, 0), 0),
    ];
    for (name, sequence, expected, cursor, history) in cases {
        suite.test(format!("huge-counts/{name}"), move || {
            let mut t = T::new(8, 4);
            t.feed("abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345\x1b[2;4H");
            if sequence == "r-SU" {
                t.feed("\x1b[2;3r\x1b[2147483647S");
            } else {
                t.feed(format!("\x1b[2147483647{sequence}"));
            }
            let top = t.history();
            assert_eq!(rows_from(&t, top, 4), expected);
            assert_eq!(t.cursor(), cursor);
            assert_eq!(t.history(), history);
            t.feed("\x1b[r\x1b[1;1H*");
            assert_eq!(&t.row_text(top)[..1], "*");
        });
    }

    suite.test("huge-repeat-count", || {
        let mut t = T::new(8, 4);
        t.set_history(16);
        t.feed("abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345\x1b[2;4H\x1b[2147483647b");
        let top = t.history();
        for row in 0..3 {
            assert_eq!(t.row_text(top + row), "55555555");
        }
        assert_eq!(t.row_text(top + 3), "555     ");
        assert_eq!(t.cursor(), (3, 3));
        assert_eq!(t.history(), 16);
    });

    for (name, prefix) in
        [("legacy", ""), ("grapheme-mode", "\x1b[?2027h"), ("grapheme-mode-after-reset", "X\x1bc\x1b[?2027h")]
    {
        suite.test(format!("repeat-without-previous-character/{name}"), move || {
            let mut t = T::new(8, 4);
            t.feed(format!("{prefix}\x1b[3b"));
            assert_eq!(t.row_text(0), "        ");
            assert_eq!(t.x(), 0);
        });
    }

    for (name, reset, expected) in [("full-reset", "\x1bc", "        "), ("soft-reset", "\x1b[!p", "XXX     ")] {
        suite.test(format!("repeat-after-reset/{name}"), move || {
            let mut t = T::new(8, 4);
            t.feed(format!("X{reset}\x1b[1;1H\x1b[3b"));
            assert_eq!(t.row_text(0), expected);
        });
    }

    suite.test("zero-size-resize-ignored", || {
        let mut t = T::new(8, 4);
        t.term.set_cell_pixels(8, 16);
        t.feed("abc\r\ndef");
        t.term.take_events();
        for (columns, lines) in [(8, 0), (0, 4), (0, 0)] {
            t.resize(columns, lines);
            assert_eq!((t.columns(), t.lines()), (8, 4));
        }
        assert!(t.term.take_events().is_empty());
        assert_eq!(rows(&t, 2), ["abc     ", "def     "]);
        assert_eq!(t.cursor(), (3, 1));
        assert_eq!(t.query("\x1b[14t\x1b[18t"), "\x1b[4;64;64t\x1b[8;4;8t");
        t.feed("\x1b[?1049h");
        assert_eq!((t.columns(), t.lines()), (8, 4));
        t.feed("\x1b[?1049lg");
        assert_eq!(t.row_text(1), "defg    ");
        t.resize(10, 5);
        assert_eq!((t.columns(), t.lines()), (10, 5));
    });
}
