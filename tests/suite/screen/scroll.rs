use crate::fixtures::*;
use crate::support::Suite;
use retty_tests::term::{T, trim_lines};

pub fn register(suite: &mut Suite) {
    scrolling(suite);
    margins(suite);
    suite.test("set-top-and-bottom-margin-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(0, 0);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
    });
    suite.test("set-top-and-bottom-margin-top-only", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(2, 0);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\nDEF\nGHI"));
    });
    suite.test("set-top-and-bottom-margin-top-and-bottom", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(1, 2);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nGHI"));
    });
    suite.test("set-top-and-bottom-margin-bottom-past-the-screen", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(2, 99);
        let m = t.term.margins();
        assert_eq!((m.top, m.bottom), (1, 4));
        assert_eq!(t.cursor(), (0, 0));
    });
    suite.test("set-top-and-bottom-margin-top-equal-to-bottom", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(2, 2);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
    });
    suite.test("set-left-and-right-margin-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(0, 0);
        t.csi("X");
        assert_eq!(t.plain_string(), trim_lines(" BC\nDEF\nGHI"));
    });
    suite.test("set-left-and-right-margin-left-only", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 0);
        t.set_cursor_pos(1, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("A\nDBC\nGEF\n HI"));
    });
    suite.test("set-left-and-right-margin-left-and-right", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("  C\nABF\nDEI\nGH"));
    });
    suite.test("set-left-and-right-margin-left-equal-right", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 2);
        t.set_cursor_pos(1, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
    });
    suite.test("set-left-and-right-margin-mode-69-unset", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set(69, false);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
    });
    suite.test("scroll-up-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("S");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("DEF\nGHI"));
    });
    suite.test("scroll-up-moves-hyperlink", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC\n");
        t.start_hyperlink("http://example.com");
        t.print_string("DEF");
        t.end_hyperlink();
        t.print_string("\nGHI");
        t.set_cursor_pos(2, 2);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("DEF\nGHI"));
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "http://example.com");
            assert_eq!(t.link(x, 1), "");
        }
    });
    suite.test("scroll-up-clears-hyperlink", || {
        let mut t = T::new(5, 5);
        t.start_hyperlink("http://example.com");
        t.print_string("ABC");
        t.end_hyperlink();
        t.print_string("\nDEF\nGHI");
        t.set_cursor_pos(2, 2);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("DEF\nGHI"));
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("scroll-up-top-bottom-scroll-region", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(1, 1);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("ABC\nGHI"));
    });
    suite.test("scroll-up-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("S");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("AEF423\nDHI756\nG   89"));
    });
    suite.test("scroll-up-left-right-scroll-region-hyperlink", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC123\n");
        t.start_hyperlink("http://example.com");
        t.print_string("DEF456");
        t.end_hyperlink();
        t.print_string("\nGHI789");
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("AEF423\nDHI756\nG   89"));
        let url = "http://example.com";
        assert_eq!(t.link(0, 0), "");
        for x in 1..4 {
            assert_eq!(t.link(x, 0), url);
        }
        for x in 4..6 {
            assert_eq!(t.link(x, 0), "");
        }
        assert_eq!(t.link(0, 1), url);
        for x in 1..4 {
            assert_eq!(t.link(x, 1), "");
        }
        for x in 4..6 {
            assert_eq!(t.link(x, 1), url);
        }
    });
    suite.test("scroll-up-preserves-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(1, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 5);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 5);
        t.print(&['C' as u32]);
        t.csi("S");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("    B\n    C\n\nX"));
    });
    suite.test("scroll-up-full-top-bottom-region", || {
        let mut t = T::new(5, 5);
        t.print_string("top");
        t.set_cursor_pos(5, 1);
        t.print_string("ABCDE");
        t.set_top_and_bottom_margin(2, 5);
        t.csi("4S");
        assert_eq!(t.plain_string(), trim_lines("top"));
    });
    suite.test("scroll-up-full-top-bottomleft-right-scroll-region", || {
        let mut t = T::new(5, 5);
        t.print_string("top");
        t.set_cursor_pos(5, 1);
        t.print_string("ABCDE");
        t.set(69, true);
        t.set_top_and_bottom_margin(2, 5);
        t.set_left_and_right_margin(2, 4);
        t.csi("4S");
        assert_eq!(t.plain_string(), trim_lines("top\n\n\n\nA   E"));
    });
    suite.test("scroll-up-creates-scrollback-in-primary-screen", || {
        let mut t = T::new(5, 5);
        t.print_string("AAAAA\nBBBBB\nCCCCC\nDDDDD\nEEEEE");
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("BBBBB\nCCCCC\nDDDDD\nEEEEE"));
        assert_eq!(t.lines_string(0, 5), "AAAAA\nBBBBB\nCCCCC\nDDDDD\nEEEEE");
    });
    suite.test("scroll-up-with-max-scrollback-bytes-zero", || {
        let mut t = T::new(5, 5);
        t.set_history(0);
        t.print_string("AAAAA\nBBBBB\nCCCCC");
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("BBBBB\nCCCCC"));
        assert_eq!(t.screen_string(), "BBBBB\nCCCCC");
    });
    suite.test("scroll-up-with-max-scrollback-bytes-zero-and-top-margin", || {
        let mut t = T::new(5, 5);
        t.set_history(0);
        t.print_string("AAAAA\nBBBBB\nCCCCC\nDDDDD");
        t.set_top_and_bottom_margin(2, 5);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("AAAAA\nCCCCC\nDDDDD"));
    });
    suite.test("scroll-up-with-max-scrollback-bytes-zero-and-left-right-margin", || {
        let mut t = T::new(10, 5);
        t.set_history(0);
        t.print_string("AAAAABBBBB\nCCCCCDDDDD\nEEEEEFFFFF");
        t.set(69, true);
        t.set_left_and_right_margin(2, 6);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("ACCCCDBBBB\nCEEEEFDDDD\nE     FFFF"));
    });
    suite.test("scroll-down-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("T");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
    });
    suite.test("scroll-down-hyperlink-moves", || {
        let mut t = T::new(5, 5);
        t.start_hyperlink("http://example.com");
        t.print_string("ABC");
        t.end_hyperlink();
        t.print_string("\nDEF\nGHI");
        t.set_cursor_pos(2, 2);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nABC\nDEF\nGHI"));
        for x in 0..3 {
            assert_eq!(t.link(x, 1), "http://example.com");
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("scroll-down-outside-of-scroll-region", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(3, 4);
        t.set_cursor_pos(2, 2);
        t.csi("T");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\n\nGHI"));
    });
    suite.test("scroll-down-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("T");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("A   23\nDBC156\nGEF489\n HI7"));
    });
    suite.test("scroll-down-left-right-scroll-region-hyperlink", || {
        let mut t = T::new(10, 10);
        t.start_hyperlink("http://example.com");
        t.print_string("ABC123");
        t.end_hyperlink();
        t.print_string("\nDEF456\nGHI789");
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("A   23\nDBC156\nGEF489\n HI7"));
        let url = "http://example.com";
        assert_eq!(t.link(0, 0), url);
        for x in 1..4 {
            assert_eq!(t.link(x, 0), "");
        }
        for x in 4..6 {
            assert_eq!(t.link(x, 0), url);
        }
        assert_eq!(t.link(0, 1), "");
        for x in 1..4 {
            assert_eq!(t.link(x, 1), url);
        }
        for x in 4..6 {
            assert_eq!(t.link(x, 1), "");
        }
    });
    suite.test("scroll-down-outside-of-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(1, 1);
        t.csi("T");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert_eq!(t.plain_string(), trim_lines("A   23\nDBC156\nGEF489\n HI7"));
    });
    suite.test("scroll-down-preserves-pending-wrap", || {
        let mut t = T::new(5, 10);
        t.set_cursor_pos(1, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 5);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 5);
        t.print(&['C' as u32]);
        t.csi("T");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n    A\n    B\nX   C"));
    });
    suite.test("reverse-index", || {
        let mut t = T::new(2, 5);
        letters(&mut t, 3);
        t.feed("\x1bM");
        t.print(&['D' as u32]);
        t.feed("\r\n\r\n");
        assert_eq!(t.plain_string(), trim_lines("A\nBD\nC"));
    });
    suite.test("reverse-index-from-the-top", || {
        let mut t = T::new(2, 5);
        t.print_string("A\nB\n\n");
        t.set_cursor_pos(1, 1);
        t.feed("\x1bM");
        t.print(&['D' as u32]);
        t.feed("\r\n");
        t.set_cursor_pos(1, 1);
        t.feed("\x1bM");
        t.print(&['E' as u32]);
        t.feed("\r\n");
        assert_eq!(t.plain_string(), trim_lines("E\nD\nA\nB"));
    });
    suite.test("reverse-index-top-of-scrolling-region", || {
        let mut t = T::new(2, 10);
        t.set_cursor_pos(2, 1);
        t.print_string("A\nB\nC\nD\n");
        t.set_top_and_bottom_margin(2, 5);
        t.set_cursor_pos(2, 1);
        t.feed("\x1bM");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\nX\nA\nB\nC"));
    });
    suite.test("reverse-index-top-of-screen", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['C' as u32]);
        t.set_cursor_pos(1, 1);
        t.feed("\x1bM");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\nA\nB\nC"));
    });
    suite.test("reverse-index-not-top-of-screen", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['C' as u32]);
        t.set_cursor_pos(2, 1);
        t.feed("\x1bM");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\nB\nC"));
    });
    suite.test("reverse-index-top-bottom-margins", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['C' as u32]);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(2, 1);
        t.feed("\x1bM");
        assert_eq!(t.plain_string(), trim_lines("A\n\nB"));
    });
    suite.test("reverse-index-outside-top-bottom-margins", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.set_cursor_pos(2, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['C' as u32]);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(1, 1);
        t.feed("\x1bM");
        assert_eq!(t.plain_string(), trim_lines("A\nB\nC"));
    });
    suite.test("reverse-index-left-right-margins", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC");
        t.set_cursor_pos(2, 1);
        t.print_string("DEF");
        t.set_cursor_pos(3, 1);
        t.print_string("GHI");
        t.set(69, true);
        t.set_left_and_right_margin(2, 3);
        t.set_cursor_pos(1, 2);
        t.feed("\x1bM");
        assert_eq!(t.plain_string(), trim_lines("A\nDBC\nGEF\n HI"));
    });
    suite.test("reverse-index-outside-left-right-margins", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC");
        t.set_cursor_pos(2, 1);
        t.print_string("DEF");
        t.set_cursor_pos(3, 1);
        t.print_string("GHI");
        t.set(69, true);
        t.set_left_and_right_margin(2, 3);
        t.set_cursor_pos(1, 1);
        t.feed("\x1bM");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("index", || {
        let mut t = T::new(2, 5);
        t.feed("\x1bD");
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\nA"));
    });
    suite.test("index-from-the-bottom", || {
        let mut t = T::new(2, 5);
        t.set_cursor_pos(5, 1);
        t.print(&['A' as u32]);
        t.csi("1D");
        t.feed("\x1bD");
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\nA\nB"));
    });
    suite.test("index-scrolling-with-hyperlink", || {
        let mut t = T::new(2, 5);
        t.set_cursor_pos(5, 1);
        t.start_hyperlink("http://example.com");
        t.print(&['A' as u32]);
        t.end_hyperlink();
        t.csi("1D");
        t.feed("\x1bD");
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\nA\nB"));
        assert_eq!(t.link(0, 3), "http://example.com");
        assert_eq!(t.link(0, 4), "");
    });
    suite.test("index-outside-of-scrolling-region", || {
        let mut t = T::new(2, 5);
        assert_eq!(t.y(), 0);
        t.set_top_and_bottom_margin(2, 5);
        t.feed("\x1bD");
        assert_eq!(t.y(), 1);
    });
    suite.test("index-from-the-bottom-outside-of-scroll-region", || {
        let mut t = T::new(2, 5);
        t.set_top_and_bottom_margin(1, 2);
        t.set_cursor_pos(5, 1);
        t.print(&['A' as u32]);
        t.feed("\x1bD");
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\n\nAB"));
    });
    suite.test("index-no-scroll-region-top-of-screen", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A\n X"));
    });
    suite.test("index-bottom-of-primary-screen", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(5, 1);
        t.print(&['A' as u32]);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\n\nA\n X"));
    });
    suite.test("index-bottom-of-primary-screen-background-sgr", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(5, 1);
        t.print(&['A' as u32]);
        t.feed(RED_BG);
        t.feed("\x1bD");
        assert_eq!(t.plain_string(), trim_lines("\n\n\nA"));
        for x in 0..5 {
            assert!(t.red_background(x, 4));
        }
    });
    suite.test("index-inside-scroll-region", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.print(&['A' as u32]);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A\n X"));
    });
    suite.test("index-bottom-of-scroll-region-with-hyperlinks", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 2);
        t.print(&['A' as u32]);
        t.feed("\x1bD\r");
        t.start_hyperlink("http://example.com");
        t.print(&['B' as u32]);
        t.end_hyperlink();
        t.feed("\x1bD\r");
        t.print(&['C' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B\nC"));
        assert_eq!(t.link(0, 0), "http://example.com");
        assert_eq!(t.link(0, 1), "");
    });
    suite.test("index-bottom-of-scroll-region-clear-hyperlinks", || {
        let mut t = T::new(5, 5);
        t.set_history(0);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(2, 1);
        t.start_hyperlink("http://example.com");
        t.print(&['A' as u32]);
        t.end_hyperlink();
        t.feed("\x1bD\r");
        t.print(&['B' as u32]);
        t.feed("\x1bD\r");
        t.print(&['C' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\nB\nC"));
        for y in 1..3 {
            assert_eq!(t.link(0, y), "");
        }
    });
    suite.test("index-bottom-of-scroll-region-with-background-sgr", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(4, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.feed(RED_BG);
        t.feed("\x1bD");
        assert_eq!(t.plain_string(), trim_lines("\nA\n\nB"));
        for x in 0..5 {
            assert!(t.red_background(x, 2));
        }
    });
    suite.test("index-bottom-of-primary-screen-with-scroll-region", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.set_cursor_pos(5, 1);
        t.feed("\x1bD\x1bD\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\nA\n\nX"));
    });
    suite.test("index-outside-left-right-margin", || {
        let mut t = T::new(10, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.set(69, true);
        t.set_left_and_right_margin(4, 6);
        t.set_cursor_pos(3, 3);
        t.print(&['A' as u32]);
        t.set_cursor_pos(3, 1);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\n\nX A"));
    });
    suite.test("index-inside-left-right-margin", || {
        let mut t = T::new(10, 5);
        t.print_string("AAAAAA\nAAAAAA\nAAAAAA");
        t.set(69, true);
        t.set_top_and_bottom_margin(1, 3);
        t.set_left_and_right_margin(1, 3);
        t.set_cursor_pos(3, 1);
        t.feed("\x1bD");
        assert_eq!((t.x(), t.y()), (0, 2));
        assert_eq!(t.plain_string(), trim_lines("AAAAAA\nAAAAAA\n   AAA"));
    });
    suite.test("index-bottom-of-scroll-region-creates-scrollback", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.print_string("1\n2\n3");
        t.set_cursor_pos(4, 1);
        t.print(&['X' as u32]);
        t.set_cursor_pos(3, 1);
        t.feed("\x1bD");
        t.print(&['Y' as u32]);
        assert_eq!(t.plain_string(), trim_lines("2\n3\nY\nX"));
        assert_eq!(t.screen_string(), "1\n2\n3\nY\nX");
    });
    suite.test("index-bottom-of-scroll-region-no-scrollback", || {
        let mut t = T::new(5, 5);
        t.set_history(0);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(4, 1);
        t.print(&['B' as u32]);
        t.set_cursor_pos(3, 1);
        t.print(&['A' as u32]);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\nA\n X\nB"));
    });
    suite.test("index-bottom-of-scroll-region-blank-line-preserves-sgr", || {
        let mut t = T::new(5, 5);
        t.set_top_and_bottom_margin(1, 3);
        t.print_string("1\n2\n3");
        t.set_cursor_pos(4, 1);
        t.print(&['X' as u32]);
        t.set_cursor_pos(3, 1);
        t.feed(RED_BG);
        t.feed("\x1bD");
        assert_eq!(t.plain_string(), trim_lines("2\n3\n\nX"));
        assert_eq!(t.screen_string(), "1\n2\n3\n\nX");
        for x in 0..5 {
            assert!(t.red_background(x, 2));
        }
    });
    suite.test("index-bottom-of-scroll-region-with-top-margin-and-background-sgr", || {
        let mut t = T::new(5, 5);
        t.print_string("1\n2\n3\n4\n5");
        t.set_top_and_bottom_margin(2, 4);
        t.set_cursor_pos(4, 1);
        t.feed(RED_BG);
        t.feed("\x1bD");
        assert_eq!(t.plain_string(), trim_lines("1\n3\n4\n\n5"));
        assert_eq!(t.y(), 3);
        for x in 0..5 {
            assert!(t.red_background(x, 3));
        }
    });
    suite.test("index-bottom-of-alt-screen-full-region", || {
        let mut t = T::new(5, 3);
        t.set(1049, true);
        t.print_string("A\nB\nC");
        t.feed("\x1bD\r");
        t.print(&['D' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B\nC\nD"));
        assert_eq!(t.screen_string(), "B\nC\nD");
        t.set(1049, false);
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("index-bottom-of-alt-screen-top-region", || {
        let mut t = T::new(5, 5);
        t.set(1049, true);
        t.print_string("1\n2\n3\n4\n5");
        t.set_top_and_bottom_margin(1, 4);
        t.set_cursor_pos(4, 1);
        t.feed("\x1bD");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("2\n3\n4\nX\n5"));
        assert_eq!(t.screen_string(), "2\n3\n4\nX\n5");
    });
    suite.test("scroll-up-top-region-no-scrollback", || {
        let mut t = T::new(5, 5);
        t.set_history(0);
        t.print_string("A\nB\nC\nD\nE");
        t.set_top_and_bottom_margin(1, 3);
        t.csi("S");
        assert_eq!(t.plain_string(), trim_lines("B\nC\n\nD\nE"));
        assert_eq!(t.screen_string(), "B\nC\n\nD\nE");
    });
    suite.test("back-index-moves-cursor-left", || {
        let mut t = T::new(8, 3);
        t.set_cursor_pos(2, 5);
        t.feed("\x1b6");
        assert_eq!((t.x(), t.y()), (3, 1));
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 2);
        t.feed("\x1b6");
        assert_eq!(t.x(), 0);
        t.feed("\x1b6");
        assert_eq!(t.x(), 0);
    });
    suite.test("back-index-scrolls-at-left-margin", || {
        let mut t = T::new(8, 5);
        t.print_string(" abcde\n fghij\n klmno\n pqrst\n uvwxy");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_top_and_bottom_margin(2, 4);
        t.set_cursor_pos(3, 3);
        t.feed("\x1b6");
        assert_eq!((t.x(), t.y()), (2, 2));
        assert_eq!(t.plain_string(), trim_lines(" abcde\n f ghj\n k lmo\n p qrt\n uvwxy"));
    });
    suite.test("forward-index-moves-cursor-right", || {
        let mut t = T::new(8, 3);
        t.set_cursor_pos(2, 5);
        t.feed("\x1b9");
        assert_eq!((t.x(), t.y()), (5, 1));
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 7);
        t.feed("\x1b9");
        assert_eq!(t.x(), 7);
        t.feed("\x1b9");
        assert_eq!(t.x(), 7);
    });
    suite.test("forward-index-scrolls-at-right-margin", || {
        let mut t = T::new(8, 5);
        t.print_string(" abcde\n fghij\n klmno\n pqrst\n uvwxy");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_top_and_bottom_margin(2, 4);
        t.set_cursor_pos(3, 5);
        t.feed("\x1b9");
        assert_eq!((t.x(), t.y()), (4, 2));
        assert_eq!(t.plain_string(), trim_lines(" abcde\n fhi j\n kmn o\n prs t\n uvwxy"));
    });
    suite.test("forward-index-scrolls-whole-screen-at-right-edge", || {
        let mut t = T::new(4, 2);
        t.print_string("abcd");
        assert!(t.pending_wrap());
        t.feed("\x1b9");
        assert!(!t.pending_wrap());
        assert_eq!(t.x(), 3);
        assert_eq!(t.plain_string(), trim_lines("bcd"));
    });
    suite.test("scroll-region-linefeed-recycled-row-has-default-metadata", || {
        let mut t = T::new(5, 5);
        for _ in 0..12 {
            t.print(&['A' as u32]);
        }
        t.set_top_and_bottom_margin(2, 4);
        t.set_cursor_pos(4, 1);
        t.feed("\n");
        assert!(!t.wrapped(3));
    });
    suite.test("alt-screen-scroll-up-recycled-row-has-default-metadata", || {
        let mut t = T::new(5, 3);
        t.set(1049, true);
        for _ in 0..7 {
            t.print(&['A' as u32]);
        }
        t.csi("S");
        assert!(!t.wrapped(2));
    });
    suite.test("scrolling-regions", || {
        let mut t = T::new(80, 24);
        t.csi("5;20r");
        assert_eq!(t.query("\x1bP$qr\x1b\\"), "\x1bP1$r5;20r\x1b\\");
    });
    suite.test("scroll-huge-count", || {
        let mut s = K::new();
        s.feed("0\r\n1\r\n2\r\n3\r\n4\x1b[2147483647S");
        for row in 0..5 {
            s.expect_line(row, "");
        }
    });
    suite.test("margins", || {
        let mut s = K::sized(80, 24, 5);
        for deccolm in [false, true] {
            if deccolm {
                s.resize(132, 24);
            }
            s.set(3, deccolm);
            let region = s.lines() - 6;
            s.set_top_and_bottom_margin(3, region + 3);
            s.set(6, true);
            let columns = s.columns();
            for i in 0..26u8 {
                let upper = char::from(b'A' + i);
                let lower = upper.to_ascii_lowercase();
                match i % 4 {
                    0 => {
                        s.set_cursor_pos(region + 1, 1);
                        s.feed(upper.to_string());
                        s.set_cursor_pos(region + 1, columns);
                        s.feed(lower.to_string());
                        s.feed("\r\n");
                    }
                    1 => {
                        s.set_cursor_pos(region, columns);
                        s.feed(format!("{}{upper}", char::from(b'a' + i - 1)));
                        s.set_cursor_pos(region + 1, columns);
                        s.feed(format!("{upper}\x08{lower}"));
                        s.feed("\r\n");
                    }
                    2 => {
                        s.set_cursor_pos(region + 1, columns);
                        s.feed(format!("{upper}\x08\x08\t\t{lower}"));
                        s.set_cursor_pos(region + 1, 2);
                        s.feed(format!("\x08{upper}\r\n"));
                    }
                    _ => {
                        s.set_cursor_pos(region + 1, 1);
                        s.feed("\r\n");
                        s.set_cursor_pos(region, 1);
                        s.feed(upper.to_string());
                        s.set_cursor_pos(region, columns);
                        s.feed(lower.to_string());
                    }
                }
            }
            for line in 2..region + 2 {
                let c = char::from(b'I' + (line - 2) as u8);
                let lower = c.to_ascii_lowercase();
                let expected = if (c as u8 - b'A') % 4 == 1 {
                    format!("{c}{}{lower}{c}", " ".repeat(columns - 3))
                } else {
                    format!("{c}{}{lower}", " ".repeat(columns - 2))
                };
                assert_eq!(s.line_text(line), expected);
            }
            s.set(6, false);
        }

        let mut s = K::sized(10, 10, 5);
        s.set_top_and_bottom_margin(4, 6);
        s.set_cursor_pos(0, 0);
        assert_eq!(s.y(), 0);
        s.feed("\r\n");
        assert_eq!(s.y(), 1);
        s.cursor_to(0, 9);
        assert_eq!(s.y(), 9);
        s.feed("\x1bM");
        assert_eq!(s.y(), 8);
    });
    for (name, top, bottom, screen, history) in [
        ("bottom-margin", 0, 5, "4\n5\n6\n7\n\n", "3\n2\n1\n0"),
        ("top-margin", 2, 6, "0\n4\n5\n6\n7\n", ""),
        ("top-and-bottom-margin", 2, 5, "0\n5\n6\n7\n\n", ""),
    ] {
        suite.test(name, move || {
            let mut s = K::sized(80, 6, 4);
            s.set_top_and_bottom_margin(top, bottom);
            for i in 0..8 {
                s.feed(format!("{i}\n\r"));
            }
            let lines: Vec<String> = (0..s.lines()).map(|row| s.line_text(row)).collect();
            assert_eq!(lines.join("\n"), screen);
            let scrollback: Vec<String> = (0..s.history()).rev().map(|line| s.lines_string(line, 1)).collect();
            assert_eq!(scrollback.join("\n"), history);
        });
    }
}

fn scrolling(suite: &mut Suite) {
    type Case = (&'static str, &'static str, [&'static str; 4], &'static [&'static str]);
    let cases: [Case; 10] = [
        ("su", "\x1b[2;2H\x1b[S", ["DEF456", "GHI789", "", ""], &["ABC123"]),
        ("su-2", "\x1b[2;2H\x1b[2S", ["GHI789", "", "", ""], &["ABC123", "DEF456"]),
        ("su-overflow", "\x1b[1;1H\x1b[9S", ["", "", "", ""], &["ABC123", "DEF456", "GHI789", ""]),
        ("su-region", "\x1b[2;3r\x1b[1;1H\x1b[S", ["ABC123", "GHI789", "", ""], &[]),
        ("su-top-region", "\x1b[1;2r\x1b[S", ["DEF456", "", "GHI789", ""], &["ABC123"]),
        ("su-columns", "\x1b[?69h\x1b[2;4s\x1b[2;2H\x1b[S", ["AEF423", "DHI756", "G   89", ""], &[]),
        ("sd", "\x1b[2;2H\x1b[T", ["", "ABC123", "DEF456", "GHI789"], &[]),
        ("sd-overflow", "\x1b[1;1H\x1b[9T", ["", "", "", ""], &[]),
        ("sd-region", "\x1b[3;4r\x1b[2;2H\x1b[T", ["ABC123", "DEF456", "", "GHI789"], &[]),
        ("sd-columns", "\x1b[?69h\x1b[2;4s\x1b[2;2H\x1b[T", ["A   23", "DBC156", "GEF489", " HI7"], &[]),
    ];
    for (name, command, expected, history) in cases {
        suite.test(format!("scroll-up-down/{name}"), move || {
            let mut t = T::new(6, 4);
            t.feed(format!("ABC123\r\nDEF456\r\nGHI789{command}"));
            let (x, y) = t.cursor();
            let base = t.history();
            let actual_history: Vec<String> = (0..base).map(|i| t.row_text(i).trim_end().to_owned()).collect();
            let actual: Vec<String> = (0..4).map(|i| t.row_text(base + i).trim_end().to_owned()).collect();
            assert_eq!(actual, expected);
            assert_eq!(actual_history, history);
            t.feed("X");
            assert_eq!(t.cursor(), (x + 1, y));
        });
    }

    suite.test("scroll-up-alternate-screen-keeps-no-history", || {
        let mut t = T::new(5, 3);
        t.feed("main\x1b[?1049h\x1b[1;1Halt1\r\nalt2\x1b[S");
        assert_eq!(t.row_text(t.history()).trim(), "alt2");
        t.feed("\x1b[?1049l");
        assert_eq!(t.history(), 0);
        assert_eq!(t.row_text(0).trim(), "main");
    });
}

fn margins(suite: &mut Suite) {
    let cases = [
        ("insert-inside", "\x1b[4G\x1b[2@", "abc  defij"),
        ("delete-inside", "\x1b[4G\x1b[2P", "abcfgh  ij"),
        ("insert-left-outside", "\x1b[1G\x1b[2@", "abcdefghij"),
        ("delete-right-outside", "\x1b[10G\x1b[2P", "abcdefghij"),
        ("insert-clamped", "\x1b[4G\x1b[99@", "abc     ij"),
        ("delete-clamped", "\x1b[4G\x1b[99P", "abc     ij"),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("horizontal-margin-editing/{name}"), move || {
            let mut t = T::new(10, 4);
            t.feed(format!("abcdefghij\x1b[?69h\x1b[3;8s{command}"));
            assert_eq!(t.row_text(0), expected);
            assert_eq!(t.history(), 0);
        });
    }

    let setup = "ABCDEFGH\r\nabcdefgh\r\n01234567\r\nijklmnop\x1b[?69h\x1b[3;6s\x1b[2;3r";
    let cases: [(&str, &str, [&str; 4]); 10] = [
        ("column-editing/insert", "\x1b[2;4H\x1b[1'}", ["ABCDEFGH", "abc degh", "012 3467", "ijklmnop"]),
        ("column-editing/delete", "\x1b[2;4H\x1b[1'~", ["ABCDEFGH", "abcef gh", "01245 67", "ijklmnop"]),
        ("column-editing/insert-clamped", "\x1b[2;4H\x1b[99'}", ["ABCDEFGH", "abc   gh", "012   67", "ijklmnop"]),
        ("column-editing/delete-clamped", "\x1b[2;4H\x1b[99'~", ["ABCDEFGH", "abc   gh", "012   67", "ijklmnop"]),
        ("column-editing/outside-left", "\x1b[2;1H\x1b[1'}", ["ABCDEFGH", "abcdefgh", "01234567", "ijklmnop"]),
        ("column-editing/outside-bottom", "\x1b[4;4H\x1b[1'~", ["ABCDEFGH", "abcdefgh", "01234567", "ijklmnop"]),
        ("rectangular-scrolling/linefeed", "\x1b[3;4H\n", ["ABCDEFGH", "ab2345gh", "01    67", "ijklmnop"]),
        ("rectangular-scrolling/reverse-index", "\x1b[2;4H\x1bM", ["ABCDEFGH", "ab    gh", "01cdef67", "ijklmnop"]),
        ("rectangular-scrolling/delete-line", "\x1b[2;4H\x1b[M", ["ABCDEFGH", "ab2345gh", "01    67", "ijklmnop"]),
        ("rectangular-scrolling/insert-line", "\x1b[2;4H\x1b[L", ["ABCDEFGH", "ab    gh", "01cdef67", "ijklmnop"]),
    ];
    for (name, command, expected) in cases {
        suite.test(name, move || {
            let mut t = T::new(8, 4);
            t.feed(format!("{setup}{command}"));
            assert_eq!(rows(&t, 4), expected);
            assert_eq!(t.history(), 0);
        });
    }

    suite.test("origin-within-horizontal-margins", || {
        let mut t = T::new(10, 6);
        t.feed("\x1b[?69h\x1b[3;8s\x1b[2;5r\x1b[?6h\x1b[HX");
        assert_eq!(t.codepoint(2, 1), 'X' as u32);
        assert_eq!(t.query("\x1b[99;99H\x1b[6n"), "\x1b[4;6R");
        assert_eq!(t.cursor(), (7, 4));
        t.feed("\x1b[?6l\x1b[H");
        assert_eq!(t.cursor(), (0, 0));
    });

    for (name, sequence, reply) in [("cpr", "\x1b[6n", "\x1b[1;1R"), ("decxcpr", "\x1b[?6n", "\x1b[?1;1;1R")] {
        suite.test(format!("origin-report-above-margins/{name}"), move || {
            let mut t = T::new(10, 10);
            t.feed("\x1b[?6h\x1b[H\x1b7\x1b[?69h\x1b[4;8s\x1b[4;10r\x1b8");
            assert_eq!(t.cursor(), (0, 0));
            assert_eq!(t.query(sequence), reply);
        });
    }

    let cases = [
        ("origin-one-stop", "\x1b[?6h\x1b[1;10H\x1b[Z", 8, "\x1b[1;6R"),
        ("origin-past-left-margin", "\x1b[?6h\x1b[1;10H\x1b[2Z", 3, "\x1b[1;1R"),
        ("origin-at-left-margin", "\x1b[?6h\x1b[Z", 3, "\x1b[1;1R"),
        ("no-origin-past-left-margin", "\x1b[1;13H\x1b[2Z", 0, "\x1b[1;1R"),
    ];
    for (name, sequence, x, reply) in cases {
        suite.test(format!("backtab-within-horizontal-margins/{name}"), move || {
            let mut t = T::new(20, 6);
            assert_eq!(t.query(format!("\x1b[?69h\x1b[4;15s{sequence}\x1b[6n")), reply);
            assert_eq!(t.x(), x);
        });
    }
}
