use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Color, Flags};
use retty_tests::term::{T, Wide, trim_lines};

pub fn register(suite: &mut Suite) {
    editing(suite);
    edits(suite);
    wide_edits(suite);
    suite.test("scroll-clear-across-pages-keeps-cursor-hyperlink-refs-page-local", || {
        let mut t = T::new(200, 50);
        t.feed(b"A\x1b[48111b\x1b]8;;\x93\x1b[11A\x1b[22JB\x1b]8;;\x1b");
    });
    suite.test("delete-column-with-a-pending-wrap-acts-on-the-last-column", || {
        let mut t = T::new(4, 2);
        t.feed("abcd");
        assert!(t.pending_wrap());
        t.csi("'~");
        assert_eq!(t.row_text(0).trim(), "abc");
        assert!(!t.pending_wrap());
    });
    suite.test("edits-with-two-parameters-are-ignored", || {
        for sequence in ["2;2@", "2;2P", "2;2X", "2;2L", "2;2M", "2;2S", "2;2T", "2;2b"] {
            let mut t = T::new(10, 4);
            t.feed("abcdefghij\r\nabcdefghij\r\nabcdefghij\x1b[2;3H");
            let before = t.plain_string();
            t.csi(sequence);
            assert_eq!(t.plain_string(), before, "{sequence}");
        }
    });
    suite.test("insert-lines-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\nDEF\nGHI"));
    });
    suite.test("insert-lines-colors-with-bg-color", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.feed(RED_BG);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\nDEF\nGHI"));
        for x in 0..5 {
            assert!(t.red_background(x, 1));
        }
    });
    suite.test("insert-lines-handles-style-refs", || {
        let mut t = T::new(5, 3);
        t.print_string("ABC\nDEF\n");
        t.csi("1m");
        t.print_string("GHI");
        t.csi("0m");
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\nDEF"));
    });
    suite.test("insert-lines-outside-of-scroll-region", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_top_and_bottom_margin(3, 4);
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("insert-lines-top-bottom-scroll-region", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC\nDEF\nGHI\n123");
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\nDEF\n123"));
    });
    suite.test("insert-lines-across-page-boundary-marks-all-shifted-rows-dirty", || {
        let mut t = T::new(10, 5);
        for _ in 0..300 {
            t.feed("\n");
        }
        t.print_string("1AAAA\n2BBBB\n3CCCC\n4DDDD\n5EEEE");
        t.set_cursor_pos(1, 1);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("\n1AAAA\n2BBBB\n3CCCC\n4DDDD"));
    });
    suite.test("insert-lines-hyperlink-dense-row-crosses-page-boundary", || {
        let mut t = T::new(10, 5);
        t.feed("\n".repeat(300));
        for (row, text) in [(1, "0"), (2, "1"), (4, "3"), (5, "4")] {
            t.set_cursor_pos(row, 1);
            t.print_string(text);
        }
        t.set_cursor_pos(3, 1);
        linked_letters(&mut t);
        t.set_cursor_pos(1, 1);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("\n0\n1\nABCDEFGHIJ\n3"));
        for x in 0..10 {
            assert_eq!(t.link(x, 3), format!("http://example.com/{x}"));
        }
    });
    suite.test("insert-lines-legacy-test", || {
        let mut t = T::new(2, 5);
        letters(&mut t, 5);
        t.set_cursor_pos(2, 1);
        t.csi("2L");
        assert_eq!(t.plain_string(), trim_lines("A\n\n\nB\nC"));
    });
    suite.test("insert-lines-zero", || {
        let mut t = T::new(2, 5);
        t.set_cursor_pos(1, 1);
        t.csi("0L");
    });
    suite.test("insert-lines-with-scroll-region", || {
        let mut t = T::new(2, 6);
        letters(&mut t, 5);
        t.set_top_and_bottom_margin(1, 2);
        t.set_cursor_pos(1, 1);
        t.csi("L");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\nA\nC\nD\nE"));
    });
    suite.test("insert-lines-more-than-remaining", || {
        let mut t = T::new(2, 5);
        letters(&mut t, 5);
        t.set_cursor_pos(2, 1);
        t.csi("20L");
        assert_eq!(t.plain_string(), trim_lines("A"));
    });
    suite.test("insert-lines-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("L");
        assert!(!t.pending_wrap());
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B\nABCDE"));
    });
    suite.test("insert-lines-resets-wrap", || {
        let mut t = T::new(3, 3);
        t.print(&['1' as u32]);
        t.feed("\r\n");
        t.print_string("ABCDEF");
        t.set_cursor_pos(1, 1);
        t.csi("L");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\n1\nABC"));
        assert!(!t.wrapped(2));
    });
    suite.test("insert-lines-multi-codepoint-graphemes", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print_string("ABC\n");
        print_family(&mut t);
        t.print_string("\nGHI");
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC\n\n\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\nGHI"));
    });
    suite.test("insert-lines-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("L");
        assert_eq!(t.plain_string(), trim_lines("ABC123\nD   56\nGEF489\n HI7"));
    });
    suite.test("erase-chars-simple-operation", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2X");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X C"));
    });
    suite.test("erase-chars-minimum-one", || {
        let mut t = T::new(5, 5);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("0X");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("XBC"));
    });
    suite.test("erase-chars-beyond-screen-edge", || {
        let mut t = T::new(5, 5);
        t.print_string("  ABC");
        t.set_cursor_pos(1, 4);
        t.csi("10X");
        assert_eq!(t.plain_string(), trim_lines("  A"));
    });
    suite.test("erase-chars-wide-character", || {
        let mut t = T::new(5, 5);
        t.print(&[27211]);
        t.print_string("BC");
        t.set_cursor_pos(1, 1);
        t.csi("1X");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X BC"));
    });
    suite.test("erase-chars-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1X");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("erase-chars-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE123");
        assert!(t.wrapped(0));
        t.set_cursor_pos(1, 1);
        t.csi("1X");
        assert!(!t.wrapped(0));
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("XBCDE\n123"));
    });
    suite.test("erase-chars-preserves-background-sgr", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.feed(RED_BG);
        t.csi("2X");
        assert_eq!(t.plain_string(), trim_lines("  C"));
        assert!(t.red_background(0, 0));
        assert!(t.red_background(1, 0));
    });
    suite.test("erase-chars-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        t.feed("\x1bV");
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2X");
        assert_eq!(t.plain_string(), trim_lines("ABC"));
    });
    suite.test("erase-chars-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        t.feed("\x1bV");
        t.print_string("ABC");
        t.csi("1\"q");
        t.csi("0\"q");
        t.set_cursor_pos(1, 1);
        t.csi("2X");
        assert_eq!(t.plain_string(), trim_lines("  C"));
    });
    suite.test("erase-chars-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        t.csi("1\"q");
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2X");
        assert_eq!(t.plain_string(), trim_lines("  C"));
    });
    suite.test("erase-chars-wide-char-boundary-conditions", || {
        let mut t = T::new(8, 1);
        t.print_string("\u{1f600}a\u{1f600}b\u{1f600}");
        assert_eq!(t.plain_string(), trim_lines("\u{1f600}a\u{1f600}b\u{1f600}"));
        t.set_cursor_pos(1, 2);
        t.csi("3X");
        assert_eq!(t.plain_string(), trim_lines("     b\u{1f600}"));
    });
    suite.test("erase-chars-wide-char-splits-proper-cell-boundaries", || {
        let mut t = T::new(30, 1);
        t.print_string("x\u{98df}\u{3079}\u{3066}\u{4e0b}\u{3055}\u{3044}");
        assert_eq!(t.plain_string(), trim_lines("x\u{98df}\u{3079}\u{3066}\u{4e0b}\u{3055}\u{3044}"));
        t.set_cursor_pos(1, 6);
        t.csi("4X");
        assert_eq!(t.plain_string(), trim_lines("x\u{98df}\u{3079}    \u{3055}\u{3044}"));
    });
    suite.test("erase-chars-wide-char-wrap-boundary-conditions", || {
        let mut t = T::new(8, 3);
        t.print_string(".......\u{1f600}abcde\u{1f600}......");
        assert_eq!(t.plain_string(), trim_lines(".......\n\u{1f600}abcde\n\u{1f600}......"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines(".......\u{1f600}abcde\u{1f600}......"));
        t.set_cursor_pos(2, 2);
        t.csi("3X");
        assert_eq!(t.plain_string(), trim_lines(".......\n    cde\n\u{1f600}......"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines(".......     cde\n\u{1f600}......"));
    });
    suite.test("erase-chars-clearing-wrapped-wide-char-marks-spacer-head-row-dirty", || {
        let mut t = T::new(5, 3);
        t.print_string("ABCD\u{5b57}");
        assert!(t.blank(4, 0));
        assert!(t.wrapped(0));
        t.set_cursor_pos(2, 1);
        t.csi("1X");
        assert_eq!(t.wide(4, 0), Wide::Narrow);
    });
    suite.test("delete-lines-simple", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("ABC\nGHI"));
    });
    suite.test("delete-lines-colors-with-bg-color", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.feed(RED_BG);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("ABC\nGHI"));
        for x in 0..5 {
            assert!(t.red_background(x, 4));
        }
    });
    suite.test("delete-lines-across-page-boundary-marks-all-shifted-rows-dirty", || {
        let mut t = T::new(10, 5);
        for _ in 0..300 {
            t.feed("\n");
        }
        t.print_string("1AAAA\n2BBBB\n3CCCC\n4DDDD\n5EEEE");
        t.set_cursor_pos(1, 1);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("2BBBB\n3CCCC\n4DDDD\n5EEEE"));
    });
    suite.test("delete-lines-hyperlink-dense-row-crosses-page-boundary", || {
        let mut t = T::new(10, 5);
        t.feed("\n".repeat(300));
        for (row, text) in [(1, "0"), (2, "1"), (3, "2"), (5, "4")] {
            t.set_cursor_pos(row, 1);
            t.print_string(text);
        }
        t.set_cursor_pos(4, 1);
        linked_letters(&mut t);
        t.set_cursor_pos(1, 1);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("1\n2\nABCDEFGHIJ\n4"));
        for x in 0..10 {
            assert_eq!(t.link(x, 2), format!("http://example.com/{x}"));
        }
    });
    suite.test("delete-lines-legacy", || {
        let mut t = T::new(80, 80);
        letters(&mut t, 4);
        t.csi("2A");
        t.csi("M");
        t.print(&['E' as u32]);
        t.feed("\r\n");
        assert_eq!((t.x(), t.y()), (0, 2));
        assert_eq!(t.plain_string(), trim_lines("A\nE\nD"));
    });
    suite.test("delete-lines-with-scroll-region", || {
        let mut t = T::new(80, 80);
        letters(&mut t, 4);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(1, 1);
        t.csi("M");
        t.print(&['E' as u32]);
        t.feed("\r\n");
        assert_eq!(t.plain_string(), trim_lines("E\nC\n\nD"));
    });
    suite.test("delete-lines-with-scroll-region-large-count", || {
        let mut t = T::new(80, 80);
        letters(&mut t, 4);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(1, 1);
        t.csi("5M");
        t.print(&['E' as u32]);
        t.feed("\r\n");
        assert_eq!(t.plain_string(), trim_lines("E\n\n\nD"));
    });
    suite.test("delete-lines-with-scroll-region-cursor-outside-of-region", || {
        let mut t = T::new(80, 80);
        letters(&mut t, 4);
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(4, 1);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("A\nB\nC\nD"));
    });
    suite.test("delete-lines-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("M");
        assert!(!t.pending_wrap());
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("B"));
    });
    suite.test("delete-lines-resets-wrap", || {
        let mut t = T::new(3, 3);
        t.print(&['1' as u32]);
        t.feed("\r\n");
        t.print_string("ABCDEF");
        t.set_top_and_bottom_margin(1, 2);
        t.set_cursor_pos(1, 1);
        t.csi("M");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("XBC\n\nDEF"));
        for y in 0..3 {
            assert!(!t.wrapped(y));
        }
    });
    suite.test("delete-lines-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("ABC123\nDHI756\nG   89"));
    });
    suite.test("delete-lines-left-right-scroll-region-from-top", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(1, 2);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("AEF423\nDHI756\nG   89"));
    });
    suite.test("delete-lines-left-right-scroll-region-high-count", || {
        let mut t = T::new(10, 10);
        abc123(&mut t);
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(2, 2);
        t.csi("100M");
        assert_eq!(t.plain_string(), trim_lines("ABC123\nD   56\nG   89"));
    });
    suite.test("delete-lines-wide-character-spacer-head", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAABBBB\u{1f600}CCC");
        t.set_cursor_pos(1, 1);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("BBBB\n\u{1f600}CCC"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines("BBBB\u{1f600}CCC"));
    });
    suite.test("delete-lines-wide-character-spacer-head-left-scroll-margin", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAABBBB\u{1f600}CCC");
        t.set(69, true);
        t.set_left_and_right_margin(3, 0);
        t.set_cursor_pos(1, 3);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("AABB\nBBCCC\n\u{1f600}"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines("AABBBBCCC\u{1f600}"));
    });
    suite.test("delete-lines-wide-character-spacer-head-right-scroll-margin", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAABBBB\u{1f600}CCC");
        t.set(69, true);
        t.set_left_and_right_margin(1, 4);
        t.set_cursor_pos(1, 1);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("BBBBA\n\u{1f600}CC\n    C"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines("BBBBA\u{1f600}CC    C"));
    });
    suite.test("delete-lines-wide-character-spacer-head-left-and-right-scroll-margin", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAABBBB\u{1f600}CCC");
        t.set(69, true);
        t.set_left_and_right_margin(3, 4);
        t.set_cursor_pos(1, 3);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("AABBA\nBBCC\n\u{1f600}  C"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines("AABBABBCC\u{1f600}  C"));
    });
    suite.test("delete-lines-wide-character-spacer-head-left-2-and-right-scroll-margin", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAABBBB\u{1f600}CCC");
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(1, 2);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("ABBBA\nB CC\n    C"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines("ABBBAB CC    C"));
    });
    suite.test("delete-lines-wide-characters-split-by-left-right-scroll-region-boundaries", || {
        let mut t = T::new(5, 2);
        t.print_string("AAAAA\n\u{1f600}B\u{1f600}");
        t.set(69, true);
        t.set_left_and_right_margin(2, 4);
        t.set_cursor_pos(1, 2);
        t.csi("M");
        assert_eq!(t.plain_string(), trim_lines("A B A"));
    });
    suite.test("delete-lines-zero", || {
        let mut t = T::new(2, 5);
        t.set_cursor_pos(1, 1);
        t.csi("0M");
    });
    suite.test("decaln", || {
        let mut t = T::new(2, 2);
        t.print_string("A\nB");
        t.feed("\x1b#8");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert_eq!(t.plain_string(), trim_lines("EE\nEE"));
    });
    suite.test("decaln-reset-margins", || {
        let mut t = T::new(3, 3);
        t.set(6, true);
        t.set_top_and_bottom_margin(2, 3);
        t.feed("\x1b#8");
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nEEE\nEEE"));
    });
    suite.test("decaln-preserves-color", || {
        let mut t = T::new(3, 3);
        t.feed(RED_BG);
        t.set(6, true);
        t.set_top_and_bottom_margin(2, 3);
        t.feed("\x1b#8");
        t.csi("T");
        assert_eq!(t.plain_string(), trim_lines("\nEEE\nEEE"));
        assert!(t.red_background(0, 0));
    });
    suite.test("decaln-resets-graphemes-with-protected-mode", || {
        let mut t = T::new(3, 3);
        t.feed("\x1bV");
        t.set(2027, true);
        print_family(&mut t);
        t.feed("\x1b#8");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert!(t.protected_pen());
        assert_eq!(t.plain_string(), trim_lines("EEE\nEEE\nEEE"));
    });
    suite.test("insert-blanks", || {
        let mut t = T::new(5, 2);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2@");
        assert_eq!(t.plain_string(), trim_lines("  ABC"));
    });
    suite.test("insert-blanks-pushes-off-end", || {
        let mut t = T::new(3, 2);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2@");
        assert_eq!(t.plain_string(), trim_lines("  A"));
    });
    suite.test("insert-blanks-more-than-size", || {
        let mut t = T::new(3, 2);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("5@");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("insert-blanks-no-scroll-region-fits", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2@");
        assert_eq!(t.plain_string(), trim_lines("  ABC"));
    });
    suite.test("insert-blanks-preserves-background-sgr", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.feed(RED_BG);
        t.csi("2@");
        assert_eq!(t.plain_string(), trim_lines("  ABC"));
        assert!(t.red_background(0, 0));
    });
    suite.test("insert-blanks-shift-off-screen", || {
        let mut t = T::new(5, 10);
        t.print_string("  ABC");
        t.set_cursor_pos(1, 3);
        t.csi("2@");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X A"));
    });
    suite.test("insert-blanks-split-multi-cell-character", || {
        let mut t = T::new(5, 10);
        t.print_string("123");
        t.print(&[27211]);
        t.set_cursor_pos(1, 1);
        t.csi("1@");
        assert_eq!(t.plain_string(), trim_lines(" 123"));
    });
    suite.test("insert-blanks-inside-left-right-scroll-region", || {
        let mut t = T::new(10, 10);
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 3);
        t.print_string("ABC");
        t.set_cursor_pos(1, 3);
        t.csi("2@");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X A"));
    });
    suite.test("insert-blanks-outside-left-right-scroll-region", || {
        let mut t = T::new(6, 10);
        t.set_cursor_pos(1, 4);
        t.print_string("ABC");
        margins_keeping_cursor(&mut t, 3, 5);
        assert!(t.pending_wrap());
        t.csi("2@");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("   ABX"));
    });
    suite.test("insert-blanks-left-right-scroll-region-large-count", || {
        let mut t = T::new(10, 10);
        t.set(6, true);
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 1);
        t.csi("140@");
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("  X"));
    });
    suite.test("insert-blanks-deleting-graphemes", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print_string("ABC");
        print_family(&mut t);
        t.set_cursor_pos(1, 1);
        t.csi("4@");
        assert_eq!(t.plain_string(), trim_lines("    A"));
    });
    suite.test("insert-blanks-shift-graphemes", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print_string("A");
        print_family(&mut t);
        t.set_cursor_pos(1, 1);
        t.csi("1@");
        assert_eq!(t.plain_string(), trim_lines(" A\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"));
    });
    suite.test("insert-blanks-split-multi-cell-character-from-tail", || {
        let mut t = T::new(5, 10);
        t.print_string("\u{6a4b}123");
        t.set_cursor_pos(1, 2);
        t.csi("1@");
        assert_eq!(t.plain_string(), trim_lines("   12"));
    });
    suite.test("insert-blanks-shifts-hyperlinks", || {
        let mut t = T::new(10, 2);
        t.start_hyperlink("http://example.com");
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("2@");
        assert_eq!(t.plain_string(), trim_lines("  ABC"));
        for x in 2..5 {
            assert_eq!(t.link(x, 0), "http://example.com");
        }
        for x in 0..2 {
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("insert-blanks-pushes-hyperlink-off-end-completely", || {
        let mut t = T::new(3, 2);
        t.start_hyperlink("http://example.com");
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("3@");
        assert_eq!(t.plain_string(), trim_lines(""));
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("insert-blanks-wide-char-straddling-right-margin", || {
        let mut t = T::new(10, 5);
        t.set_cursor_pos(1, 1);
        t.print_string("ABCD");
        t.print(&[27211]);
        t.set(69, true);
        t.set_left_and_right_margin(1, 5);
        t.set_cursor_pos(1, 3);
        t.csi("1@");
        assert_eq!(t.plain_string(), trim_lines("AB CD"));
    });
    suite.test("insert-blanks-wide-char-spacer-tail-orphaned-beyond-right-margin", || {
        let mut t = T::new(10, 5);
        for _ in 0..5 {
            t.print(&[0x4E2D]);
        }
        t.set(69, true);
        t.set_left_and_right_margin(1, 9);
        t.print(&['a' as u32]);
        t.csi("8@");
        assert_eq!(t.plain_string(), trim_lines("a"));
    });
    suite.test("delete-chars", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.csi("2P");
        assert_eq!(t.plain_string(), trim_lines("ADE"));
    });
    suite.test("delete-chars-more-than-half", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.csi("3P");
        assert_eq!(t.plain_string(), trim_lines("AE"));
    });
    suite.test("delete-chars-more-than-line-width", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.csi("10P");
        assert_eq!(t.plain_string(), trim_lines("A"));
    });
    suite.test("delete-chars-should-shift-left", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.csi("1P");
        assert_eq!(t.plain_string(), trim_lines("ACDE"));
    });
    suite.test("delete-chars-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1P");
        assert!(!t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDX"));
    });
    suite.test("delete-chars-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE123");
        assert!(t.wrapped(0));
        t.set_cursor_pos(1, 1);
        t.csi("1P");
        assert!(!t.wrapped(0));
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("XCDE\n123"));
    });
    suite.test("delete-chars-simple-operation", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC123");
        t.set_cursor_pos(1, 3);
        t.csi("2P");
        assert_eq!(t.plain_string(), trim_lines("AB23"));
    });
    suite.test("delete-chars-preserves-background-sgr", || {
        let mut t = T::new(10, 10);
        t.print_string("ABC123");
        t.set_cursor_pos(1, 3);
        t.feed(RED_BG);
        t.csi("2P");
        assert_eq!(t.plain_string(), trim_lines("AB23"));
        for x in 8..10 {
            assert!(t.red_background(x, 0));
        }
    });
    suite.test("delete-chars-outside-scroll-region", || {
        let mut t = T::new(6, 10);
        t.print_string("ABC123");
        margins_keeping_cursor(&mut t, 3, 5);
        assert!(t.pending_wrap());
        t.csi("2P");
        assert!(t.pending_wrap());
        assert_eq!(t.plain_string(), trim_lines("ABC123"));
    });
    suite.test("delete-chars-inside-scroll-region", || {
        let mut t = T::new(6, 10);
        t.print_string("ABC123");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 4);
        t.csi("1P");
        assert_eq!(t.plain_string(), trim_lines("ABC2 3"));
    });
    suite.test("delete-chars-split-wide-character-from-spacer-tail", || {
        let mut t = T::new(6, 10);
        t.print_string("A\u{6a4b}123");
        t.set_cursor_pos(1, 3);
        t.csi("1P");
        assert_eq!(t.plain_string(), trim_lines("A 123"));
    });
    suite.test("delete-chars-split-wide-character-from-wide", || {
        let mut t = T::new(6, 10);
        t.print_string("\u{6a4b}123");
        t.set_cursor_pos(1, 1);
        t.csi("1P");
        assert!(t.blank(0, 0));
        assert_eq!(t.codepoint(1, 0), '1' as u32);
        assert_eq!(t.wide(1, 0), Wide::Narrow);
    });
    suite.test("delete-chars-split-wide-character-from-end", || {
        let mut t = T::new(6, 10);
        t.print_string("A\u{6a4b}123");
        t.set_cursor_pos(1, 1);
        t.csi("1P");
        assert_eq!(t.codepoint(0, 0), 0x6A4B);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("delete-chars-with-a-spacer-head-at-the-end", || {
        let mut t = T::new(5, 10);
        t.print_string("0123\u{6a4b}123");
        assert!(t.blank(4, 0));
        assert!(t.wrapped(0));
        t.set_cursor_pos(1, 1);
        t.csi("1P");
        assert!(t.blank(3, 0));
    });
    suite.test("delete-chars-split-wide-character-tail", || {
        let mut t = T::new(5, 5);
        t.set_cursor_pos(1, 4);
        t.print(&[0x6A4B]);
        t.feed("\r");
        t.csi("4P");
        t.print(&['0' as u32]);
        assert_eq!(t.plain_string(), trim_lines("0"));
    });
    suite.test("delete-chars-wide-char-boundary-conditions", || {
        let mut t = T::new(8, 1);
        t.print_string("\u{1f600}a\u{1f600}b\u{1f600}");
        assert_eq!(t.plain_string(), trim_lines("\u{1f600}a\u{1f600}b\u{1f600}"));
        t.set_cursor_pos(1, 2);
        t.csi("3P");
        assert_eq!(t.plain_string(), trim_lines("  b\u{1f600}"));
    });
    suite.test("delete-chars-wide-char-wrap-boundary-conditions", || {
        let mut t = T::new(8, 3);
        t.print_string(".......\u{1f600}abcde\u{1f600}......");
        assert_eq!(t.plain_string(), trim_lines(".......\n\u{1f600}abcde\n\u{1f600}......"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines(".......\u{1f600}abcde\u{1f600}......"));
        t.set_cursor_pos(2, 2);
        t.csi("3P");
        assert_eq!(t.plain_string(), trim_lines(".......\n cde\n\u{1f600}......"));
        assert_eq!(t.plain_string_unwrapped(), trim_lines(".......  cde\n\u{1f600}......"));
    });
    suite.test("delete-chars-wide-char-across-right-margin", || {
        let mut t = T::new(8, 3);
        t.print_string("123456\u{6a4b}");
        t.set(69, true);
        t.set_left_and_right_margin(2, 7);
        assert_eq!(t.plain_string(), trim_lines("123456\u{6a4b}"));
        t.set_cursor_pos(1, 2);
        t.csi("1P");
        assert_eq!(t.plain_string(), trim_lines("13456"));
    });
    suite.test("insert-columns", || {
        let mut t = T::new(8, 3);
        t.print_string("abcdefg\nABCDEFG\nzyxwvut");
        t.set_cursor_pos(2, 2);
        t.csi("2'}");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("a  bcdef\nA  BCDEF\nz  yxwvu"));
    });
    suite.test("insert-columns-with-margins", || {
        let mut t = T::new(8, 4);
        t.print_string("abcdefg\nABCDEFG\nzyxwvut\nZYXWVUT");
        t.set(69, true);
        t.set_left_and_right_margin(2, 5);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(2, 3);
        t.csi("1'}");
        assert_eq!(t.plain_string(), trim_lines("abcdefg\nAB CDFG\nzy xwut\nZYXWVUT"));
    });
    suite.test("insert-columns-outside-scrolling-region", || {
        let mut t = T::new(8, 4);
        t.print_string("abcdefg\nABCDEFG");
        t.set(69, true);
        t.set_left_and_right_margin(2, 5);
        t.set_cursor_pos(1, 1);
        t.csi("10'}");
        t.set_top_and_bottom_margin(3, 4);
        t.set_cursor_pos(1, 3);
        t.csi("10'}");
        assert_eq!(t.plain_string(), trim_lines("abcdefg\nABCDEFG"));
    });
    suite.test("delete-columns", || {
        let mut t = T::new(8, 3);
        t.print_string("abcdefg\nABCDEFG\nzyxwvut");
        t.set_cursor_pos(2, 2);
        t.csi("2'~");
        assert_eq!((t.x(), t.y()), (1, 1));
        assert_eq!(t.plain_string(), trim_lines("adefg\nADEFG\nzwvut"));
    });
    suite.test("delete-columns-with-margins", || {
        let mut t = T::new(8, 4);
        t.print_string("abcdefg\nABCDEFG\nzyxwvut\nZYXWVUT");
        t.set(69, true);
        t.set_left_and_right_margin(2, 5);
        t.set_top_and_bottom_margin(2, 3);
        t.set_cursor_pos(2, 3);
        t.csi("99'~");
        assert_eq!(t.plain_string(), trim_lines("abcdefg\nAB   FG\nzy   ut\nZYXWVUT"));
    });
    suite.test("set-protected-mode", || {
        let mut t = T::new(3, 3);
        assert!(!t.protected_pen());
        t.feed("\x1bW");
        assert!(!t.protected_pen());
        t.feed("\x1bV");
        assert!(t.protected_pen());
        t.csi("1\"q");
        assert!(t.protected_pen());
        t.csi("0\"q");
        assert!(!t.protected_pen());
    });
    suite.test("erase-line-simple-erase-right", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 3);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("AB"));
    });
    suite.test("erase-line-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("K");
        assert!(!t.pending_wrap());
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("ABCDB"));
    });
    suite.test("erase-line-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE123");
        assert!(t.wrapped(0));
        t.set_cursor_pos(1, 1);
        t.csi("K");
        assert!(!t.wrapped(0));
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X\n123"));
    });
    suite.test("erase-line-right-preserves-background-sgr", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.feed(RED_BG);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("A"));
        for x in 1..5 {
            assert!(t.red_background(x, 0));
        }
    });
    suite.test("erase-line-right-wide-character", || {
        let mut t = T::new(10, 5);
        t.print_string("AB");
        t.print(&[27211]);
        t.print_string("DE");
        t.set_cursor_pos(1, 4);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("AB"));
    });
    suite.test("erase-line-right-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        t.feed("\x1bV");
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("ABC"));
    });
    suite.test("erase-line-right-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        t.feed("\x1bV");
        t.print_string("ABC");
        t.csi("1\"q");
        t.csi("0\"q");
        t.set_cursor_pos(1, 2);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("A"));
    });
    suite.test("erase-line-right-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        t.csi("1\"q");
        t.print_string("ABC");
        t.set_cursor_pos(1, 2);
        t.csi("K");
        assert_eq!(t.plain_string(), trim_lines("A"));
    });
    suite.test("erase-line-right-protected-requested", || {
        let mut t = T::new(10, 5);
        t.print_string("12345678");
        t.set_cursor_pos(t.y() + 1, 6);
        t.csi("1\"q");
        t.print(&['X' as u32]);
        t.set_cursor_pos(t.y() + 1, 4);
        t.csi("?0K");
        assert_eq!(t.plain_string(), trim_lines("123  X"));
    });
    suite.test("erase-line-simple-erase-left", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 3);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("   DE"));
    });
    suite.test("erase-line-left-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.csi("1K");
        assert!(!t.pending_wrap());
        t.print(&['B' as u32]);
        assert_eq!(t.plain_string(), trim_lines("    B"));
    });
    suite.test("erase-line-left-preserves-background-sgr", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.feed(RED_BG);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("  CDE"));
        for x in 0..2 {
            assert!(t.red_background(x, 0));
        }
    });
    suite.test("erase-line-left-wide-character", || {
        let mut t = T::new(10, 5);
        t.print_string("AB");
        t.print(&[27211]);
        t.print_string("DE");
        t.set_cursor_pos(1, 3);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("    DE"));
    });
    suite.test("erase-line-left-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1bV", "");
        t.set_cursor_pos(1, 1);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("ABC"));
    });
    suite.test("erase-line-left-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1bV", "\x1b[1\"q\x1b[0\"q");
        t.set_cursor_pos(1, 2);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("  C"));
    });
    suite.test("erase-line-left-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(1, 2);
        t.csi("1K");
        assert_eq!(t.plain_string(), trim_lines("  C"));
    });
    suite.test("erase-line-left-protected-requested", || {
        let mut t = T::new(10, 5);
        protected_x(&mut t, "123456789", false);
        t.set_cursor_pos(t.y() + 1, 8);
        t.csi("?1K");
        assert_eq!(t.plain_string(), trim_lines("     X  9"));
    });
    suite.test("erase-line-complete-preserves-background-sgr", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        t.set_cursor_pos(1, 2);
        t.feed(RED_BG);
        t.csi("2K");
        assert_eq!(t.plain_string(), trim_lines(""));
        for x in 0..5 {
            assert!(t.red_background(x, 0));
        }
    });
    suite.test("erase-line-complete-resets-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE123");
        assert!(t.wrapped(0));
        t.set_cursor_pos(1, 1);
        t.csi("2K");
        assert!(!t.wrapped(0));
        t.print(&['X' as u32]);
        t.resize(10, 5);
        assert_eq!(t.plain_string(), trim_lines("X\n123"));
    });
    suite.test("erase-line-complete-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1bV", "");
        t.set_cursor_pos(1, 1);
        t.csi("2K");
        assert_eq!(t.plain_string(), trim_lines("ABC"));
    });
    suite.test("erase-line-complete-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1bV", "\x1b[1\"q\x1b[0\"q");
        t.set_cursor_pos(1, 2);
        t.csi("2K");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("erase-line-complete-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        protected_abc(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(1, 2);
        t.csi("2K");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("erase-line-complete-protected-requested", || {
        let mut t = T::new(10, 5);
        protected_x(&mut t, "123456789", false);
        t.set_cursor_pos(t.y() + 1, 8);
        t.csi("?2K");
        assert_eq!(t.plain_string(), trim_lines("     X"));
    });
    suite.test("erase-display-complete-then-wide-char-at-right-edge", || {
        let mut t = T::new(5, 5);
        t.csi("2J");
        t.set_cursor_pos(1, 5);
        t.print(&[0x6F22]);
        t.csi("2J");
        assert_eq!(t.wide(4, 0), Wide::Narrow);
        t.set_cursor_pos(1, 5);
        t.print(&[0x263A, 0xFE0F]);
        t.csi("2J");
    });
    suite.test("erase-display-simple-erase-below", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nD"));
    });
    suite.test("erase-display-erase-below-preserves-sgr-bg", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.feed(RED_BG);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nD"));
        for x in 1..5 {
            assert!(t.red_background(x, 1));
        }
    });
    suite.test("erase-display-below-split-multi-cell", || {
        let mut t = T::new(5, 5);
        t.print_string("AB\u{6a4b}C\nDE\u{6a4b}F\nGH\u{6a4b}I");
        t.set_cursor_pos(2, 4);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("AB\u{6a4b}C\nDE"));
    });
    suite.test("erase-display-below-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1bV", "");
        t.set_cursor_pos(2, 2);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("erase-display-below-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1bV", "\x1b[1\"q\x1b[0\"q");
        t.set_cursor_pos(2, 2);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nD"));
    });
    suite.test("erase-display-below-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(2, 2);
        t.csi("J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nD"));
    });
    suite.test("erase-display-below-protected-attributes-respected-with-force", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(2, 2);
        t.csi("?J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("erase-display-simple-erase-above", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("\n  F\nGHI"));
    });
    suite.test("erase-display-erase-above-preserves-sgr-bg", || {
        let mut t = T::new(5, 5);
        three_rows(&mut t);
        t.set_cursor_pos(2, 2);
        t.feed(RED_BG);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("\n  F\nGHI"));
        for x in 0..2 {
            assert!(t.red_background(x, 1));
        }
    });
    suite.test("erase-display-above-split-multi-cell", || {
        let mut t = T::new(5, 5);
        t.print_string("AB\u{6a4b}C\nDE\u{6a4b}F\nGH\u{6a4b}I");
        t.set_cursor_pos(2, 3);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("\n    F\nGH\u{6a4b}I"));
    });
    suite.test("erase-display-above-protected-attributes-respected-with-iso", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1bV", "");
        t.set_cursor_pos(2, 2);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("erase-display-above-protected-attributes-ignored-with-dec-most-recent", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1bV", "\x1b[1\"q\x1b[0\"q");
        t.set_cursor_pos(2, 2);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("\n  F\nGHI"));
    });
    suite.test("erase-display-above-protected-attributes-ignored-with-dec-set", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(2, 2);
        t.csi("1J");
        assert_eq!(t.plain_string(), trim_lines("\n  F\nGHI"));
    });
    suite.test("erase-display-above-protected-attributes-respected-with-force", || {
        let mut t = T::new(5, 5);
        protected_rows(&mut t, "\x1b[1\"q", "");
        t.set_cursor_pos(2, 2);
        t.csi("?1J");
        assert_eq!(t.plain_string(), trim_lines("ABC\nDEF\nGHI"));
    });
    suite.test("erase-display-protected-complete", || {
        let mut t = T::new(10, 5);
        protected_x(&mut t, "123456789", true);
        t.set_cursor_pos(t.y() + 1, 4);
        t.csi("?2J");
        assert_eq!(t.plain_string(), trim_lines("\n     X"));
    });
    suite.test("erase-display-protected-below", || {
        let mut t = T::new(10, 5);
        protected_x(&mut t, "123456789", true);
        t.set_cursor_pos(t.y() + 1, 4);
        t.csi("?J");
        assert_eq!(t.plain_string(), trim_lines("A\n123  X"));
    });
    suite.test("erase-display-scroll-complete", || {
        let mut t = T::new(10, 5);
        t.print_string("A\n");
        t.csi("22J");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("erase-display-protected-above", || {
        let mut t = T::new(10, 3);
        protected_x(&mut t, "123456789", true);
        t.set_cursor_pos(t.y() + 1, 8);
        t.csi("?1J");
        assert_eq!(t.plain_string(), trim_lines("\n     X  9"));
    });
    suite.test("erase-display-complete-preserves-cursor", || {
        let mut t = T::new(5, 5);
        t.csi("1m");
        t.print_string("AAAA");
        t.csi("2J");
        t.print(&['B' as u32]);
        assert!(t.bold(4, 0));
    });
    suite.test("erase-display-complete-at-prompt-not-on-last-row-scrolls", || {
        let mut t = T::new(10, 15);
        ten_output_rows(&mut t);
        t.feed("\x1b]133;A\x07");
        t.print_string("$ ");
        t.feed("\x1b]133;B\x07");
        t.set_cursor_pos(1, 1);
        t.csi("2J");
        assert!(t.history() > 0);
    });
    suite.test("erase-display-complete-at-input-only-prompt-scrolls", || {
        let mut t = T::new(10, 15);
        ten_output_rows(&mut t);
        t.feed("\x1b]133;B\x07");
        t.print_string("echo hi\nmore");
        t.set_cursor_pos(1, 1);
        t.csi("2J");
        assert!(t.history() > 0);
    });
    suite.test("erase-display-complete-at-input-prompt-copied-from-alt-screen-scrolls", || {
        let mut t = T::new(10, 15);
        ten_output_rows(&mut t);
        t.set(1047, true);
        t.feed("\x1b]133;B\x07");
        t.set(1047, false);
        t.print_string("echo hi\nmore");
        t.set_cursor_pos(1, 1);
        t.csi("2J");
        assert!(t.history() > 0);
    });
    suite.test("delete-lines-wide-char-at-right-margin-with-full-clear", || {
        let mut t = T::new(80, 24);
        t.set_cursor_pos(10, 39);
        t.print(&[0x4E2D]);
        t.set(69, true);
        t.set_left_and_right_margin(5, 39);
        t.csi("24S");
    });
    suite.test("insert-lines-count-over-region-blanks-row-metadata", || {
        let mut t = T::new(5, 5);
        for _ in 0..12 {
            t.print(&['A' as u32]);
        }
        t.set_cursor_pos(2, 1);
        t.csi("10L");
        for y in 1..5 {
            assert!(!t.wrapped(y));
        }
    });
    suite.test("delete-lines-count-over-region-blanks-row-metadata", || {
        let mut t = T::new(5, 5);
        for _ in 0..12 {
            t.print(&['A' as u32]);
        }
        t.set_cursor_pos(2, 1);
        t.csi("10M");
        for y in 1..5 {
            assert!(!t.wrapped(y));
        }
    });
    suite.test("insert-lines-and-delete-lines-in-margins-keep-semantic-prompt", || {
        for (sequence, margins, prompt_y, check_y) in [
            ("\x1b[L", "\x1b[3;10s", 3, 3),
            ("\x1b[L", "\x1b[1;8s", 2, 3),
            ("\x1b[M", "\x1b[3;10s", 2, 2),
            ("\x1b[M", "\x1b[1;8s", 3, 2),
        ] {
            let mut t = T::new(10, 5);
            t.feed(format!("\x1b[{};1H\x1b]133;A\x07$ \x1b]133;C\x07", prompt_y + 1));
            t.feed(format!("\x1b[?69h{margins}\x1b[3;3H{sequence}"));
            let rows: String = (0..5).map(|y| if prompt_row(&t, y) { 'P' } else { '.' }).collect();
            assert!(prompt_row(&t, check_y), "{sequence:?} {margins:?} prompt rows {rows}");
        }
    });
    suite.test("insert-lines-preserves-wrap-of-rows-shifted-together", || {
        let mut t = T::new(3, 4);
        t.print_string("ABCDE");
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(1, 1);
        t.csi("L");
        assert_eq!(t.plain_string_unwrapped(), trim_lines("\nABCDE"));
    });
    suite.test("delete-lines-preserves-wrap-of-rows-shifted-together", || {
        let mut t = T::new(3, 4);
        t.print_string("1\nABCDE");
        t.set_top_and_bottom_margin(1, 3);
        t.set_cursor_pos(1, 1);
        t.csi("M");
        assert_eq!(t.plain_string_unwrapped(), trim_lines("ABCDE"));
    });
    suite.test("insert-lines-and-delete-lines-soft-wrap-state", || {
        let fill = "\x1b[HaaaaaaaaaaAAA\r\nbbbbbbbbbbBBB\r\nccccccccccCCC\r\nddddddddddDDD";
        for (ops, rows) in [
            ("", "wcwcwcwc"),
            ("\x1b[3;1H\x1b[L", "wc.wcwc."),
            ("\x1b[3;1H\x1b[3L", "wc...wc."),
            ("\x1b[3;1H\x1b[99L", "wc......"),
            ("\x1b[3;1H\x1b[2M", "wcwcwc.."),
            ("\x1b[3;1H\x1b[99M", "wc......"),
            ("\x1b[2;1H\x1b[L", "...wcwc."),
            ("\x1b[3;6r\x1b[4;1H\x1b[L", "wc....wc"),
            ("\x1b[3;1H\x1b[M", "wc.wcwc."),
            ("\x1b[2;1H\x1b[M", ".wcwcwc."),
            ("\x1b[4;1H\x1b[2M", "wc..wc.."),
            ("\x1b[3;6r\x1b[4;1H\x1b[M", "wc.wc.wc"),
            ("\x1b[3;6r\x1b[3;1H\x1b[L", "wc.wc.wc"),
            ("\x1b[3;6r\x1b[3;1H\x1b[M", "wc.wc.wc"),
            ("\x1b[2;5r\x1b[2;1H\x1b[L", "...wc.wc"),
            ("\x1b[2;5r\x1b[2;1H\x1b[M", ".wc...wc"),
            ("\x1b[2;5r\x1b[S", ".wc...wc"),
            ("\x1b[2;5r\x1b[T", "...wc.wc"),
            ("\x1b[2;5r\x1b[2;1H\x1bM", "...wc.wc"),
            ("\x1b[?69h\x1b[3;8s\x1b[3;3H\x1b[L", "wcwcwcwc"),
            ("\x1b[?69h\x1b[3;8s\x1b[3;3H\x1b[M", "wcwcwcwc"),
        ] {
            let mut t = T::new(10, 8);
            t.feed(fill);
            t.feed(ops);
            assert_eq!(wrap_states(&t, 8), rows, "{ops:?}");
        }
    });
    suite.test("insert-lines-and-delete-lines-clear-a-spacer-head-with-its-wrap", || {
        for op in ["L", "M"] {
            let mut t = T::new(5, 4);
            t.print_string("AAAA😀B");
            assert!(t.wrapped(0));
            assert!(t.blank(4, 0));
            t.set_cursor_pos(2, 1);
            t.csi(op);
            assert!(!t.wrapped(0), "{op}");
            assert!(t.blank(4, 0), "{op}");
        }
    });
    suite.test("insert-lines-and-delete-lines-keep-soft-wraps-across-a-page-boundary", || {
        let mut t = T::new(5, 7);
        t.set_cursor_pos(7, 1);
        t.print_string("aaaaaAA\nbbbbbBB\ncccccCC");
        t.set_cursor_pos(2, 1);
        t.csi("L");
        assert_eq!(t.plain_string_unwrapped(), trim_lines("\n\naaaaaAA\nbbbbbBB\nccccc"));
        assert_eq!(wrap_states(&t, 7), "..wcwc.");
        t.csi("M");
        assert_eq!(t.plain_string_unwrapped(), trim_lines("\naaaaaAA\nbbbbbBB\nccccc"));
        assert_eq!(wrap_states(&t, 7), ".wcwc..");
    });
    suite.test("erase-chars-handles-refcounted-styles", || {
        let mut t = T::new(10, 10);
        t.csi("1m");
        t.print_string("AB");
        t.csi("0m");
        t.print(&['C' as u32]);
        t.set_cursor_pos(1, 1);
        t.csi("2X");
        assert_eq!(t.plain_string(), trim_lines("  C"));
        assert!(!t.bold(0, 0));
        assert!(!t.bold(1, 0));
        assert!(!t.bold(2, 0));
    });
    suite.test("decsca", || {
        for off in ["", "0", "2"] {
            let mut t = T::new(5, 3);
            t.csi("1\"q");
            t.csi(format!("{off}\"q"));
            assert!(!t.protected_pen(), "{off}");
        }
        let mut t = T::new(5, 3);
        t.csi("1\"q");
        assert!(t.protected_pen());
    });
    suite.test("deced-decsed", || {
        for (body, expected) in [
            ("?J", "ABC\nDE"),
            ("?0J", "ABC\nDE"),
            ("?1J", "\n EF\nGHI"),
            ("?2J", "\n E"),
            ("?3J", "ABC\nDEF\nGHI"),
            ("J", "ABC\nD"),
            ("0J", "ABC\nD"),
            ("1J", "\n  F\nGHI"),
            ("2J", ""),
            ("3J", "ABC\nDEF\nGHI"),
            (">0J", "ABC\nDEF\nGHI"),
        ] {
            let mut t = T::new(3, 3);
            protected_grid(&mut t);
            t.csi(body);
            assert_eq!(t.plain_string(), trim_lines(expected), "{body}");
        }
    });
    suite.test("decel-decsel", || {
        for (body, expected) in [
            ("?K", "ABC"),
            ("?0K", "ABC"),
            ("?1K", "  CDE"),
            ("?2K", "  C"),
            ("K", "AB"),
            ("0K", "AB"),
            ("1K", "   DE"),
            ("2K", ""),
            ("<1K", "ABCDE"),
        ] {
            let mut t = T::new(10, 2);
            t.print_string("AB");
            t.csi("1\"q");
            t.print(&['C' as u32]);
            t.csi("0\"q");
            t.print_string("DE");
            t.set_cursor_pos(1, 3);
            t.csi(body);
            assert_eq!(t.plain_string(), trim_lines(expected), "{body}");
        }
    });
    suite.test("insert-characters-explicit-zero-clamps-to-1", || {
        let mut t = T::new(10, 2);
        t.print_string("ABC");
        t.set_cursor_pos(1, 1);
        t.csi("0@");
        assert_eq!(t.plain_string(), trim_lines(" ABC"));
    });
    suite.test("erase-operations", || {
        let mut t = T::new(20, 10);
        t.feed("Hello World");
        assert_eq!((t.x(), t.y()), (11, 0));
        t.feed("\x1b[1;6H\x1b[K");
        assert_eq!(t.plain_string(), trim_lines("Hello"));
    });
    suite.test("decaln-screen-alignment", || {
        let mut t = T::new(10, 3);
        t.feed("\x1b#8");
        assert_eq!(t.plain_string(), trim_lines("EEEEEEEEEE\nEEEEEEEEEE\nEEEEEEEEEE"));
        assert_eq!((t.x(), t.y()), (0, 0));
    });
    suite.test("char-manipulation", || {
        let mut s = K::new();
        char_init(&mut s);
        s.csi("2@");
        s.expect_line(0, "a  bc");
        assert!(!s.bold(1, 0));
        s.cursor_back(1);
        s.csi("20@");
        s.expect_line(0, "");
        s.feed("xココ");
        s.cursor_back(5);
        s.csi("1@");
        s.expect_line(0, " xコ");
        char_init(&mut s);
        s.csi("2P");
        s.expect_line(0, "ade");
        assert!(!s.bold(4, 0));
        assert!(!s.bold(2, 0));

        let mut m = K::new();
        m.set_top_and_bottom_margin(1, 2);
        m.cursor_to(0, 3);
        m.feed("abcde");
        let y = m.y();
        m.cursor_to(0, y);
        m.csi("2P");
        m.expect_line(m.y(), "cde");

        char_init(&mut s);
        s.csi("2X");
        s.expect_line(0, "a  de");
        assert!(!s.bold(1, 0));
        assert!(!s.bold(4, 0));
        s.csi("20X");
        s.expect_line(0, "a");
        char_init(&mut s);
        s.csi("0K");
        s.expect_line(0, "a");
        assert!(!s.bold(1, 0));
        assert!(!s.bold(0, 0));
        char_init(&mut s);
        s.csi("1K");
        s.expect_line(0, "  cde");
        char_init(&mut s);
        s.csi("2K");
        s.expect_line(0, "");
        char_init(&mut s);
        s.csi("?2K");
        assert!((0..5).all(|x| !s.bold(x, 0)));
    });
    suite.test("erase-in-screen", || {
        let mut s = K::new();
        erase_init(&mut s);
        s.csi("0J");
        expect_rows(&s, ["12345", "12", "", "", ""], [true, false, false, false, false]);
        erase_init(&mut s);
        s.csi("1J");
        expect_rows(&s, ["", "   45", "12345", "12345", "12345"], [false, true, true, true, false]);
        erase_init(&mut s);
        s.csi("2J");
        expect_rows(&s, ["", "", "", "", ""], [false; 5]);
        assert!(!s.bold(1, 0));
        erase_init(&mut s);
        s.csi("?2J");
        expect_rows(&s, ["", "", "", "", ""], [false; 5]);
        assert!(!s.bold(1, 0));
    });
}

fn editing(suite: &mut Suite) {
    suite.test("reverse-index", || {
        let mut t = T::new(5, 4);
        t.feed("1\r\n2\r\n3\r\n4\x1b[H\x1bM");
        assert!(t.row_text(0).trim().is_empty());
        assert_eq!(t.row_text(1).trim(), "1");
        assert_eq!(t.row_text(3).trim(), "3");
        assert_eq!(t.history(), 0);
    });

    let characters = [
        ("erase", "\x1b[2X", "ab  efghij"),
        ("delete", "\x1b[2P", "abefghij  "),
        ("insert", "\x1b[2@", "ab  cdefgh"),
        ("erase-end", "\x1b[K", "ab        "),
        ("erase-start", "\x1b[1K", "   defghij"),
        ("erase-line", "\x1b[2K", "          "),
        ("erase-clamp", "\x1b[999X", "ab        "),
        ("delete-clamp", "\x1b[999P", "ab        "),
        ("insert-mode", "\x1b[4hXY", "abXYcdefgh"),
        ("replace-mode", "\x1b[4lXY", "abXYefghij"),
    ];
    for (name, command, expected) in characters {
        suite.test(format!("edit-characters/{name}"), move || {
            let mut t = T::new(10, 4);
            t.feed(format!("abcdefghij\x1b[3G{command}"));
            assert_eq!(t.row_text(0), expected);
        });
    }

    let lines: [(&str, &str, [&str; 4]); 5] = [
        ("insert", "\x1b[L", ["1", "", "2", "3"]),
        ("delete", "\x1b[M", ["1", "3", "4", ""]),
        ("erase-end", "\x1b[J", ["1", "", "", ""]),
        ("erase-start", "\x1b[1J", ["", "", "3", "4"]),
        ("erase-all", "\x1b[2J", ["", "", "", ""]),
    ];
    for (name, command, expected) in lines {
        suite.test(format!("edit-lines/{name}"), move || {
            let mut t = T::new(5, 4);
            t.feed(format!("1\r\n2\r\n3\r\n4\x1b[2;1H{command}"));
            let actual: Vec<String> = (0..4).map(|row| t.row_text(row).trim().to_owned()).collect();
            assert_eq!(actual, expected);
            assert_eq!(t.y(), 1);
        });
    }

    for (name, command, mask) in BACKGROUNDS {
        suite.test(format!("edit-background-erase/{name}"), move || {
            let mut t = T::new(10, 4);
            t.feed(format!("{}\x1b[2;3H\x1b[48;5;100m{command}", ["abcdefghij"; 4].join("\r\n")));
            let actual: Vec<String> = (0..4).map(|y| background_mask(&t, t.line(y), 10)).collect();
            assert_eq!(actual, mask);
        });
    }

    let partial = [
        ("dch", "\x1b[1G\x1b[P", "bc", "...........B"),
        ("dch-2", "\x1b[2G\x1b[2P", "a", "..........BB"),
        ("dch-past-text", "\x1b[6G\x1b[P", "abc", "...........B"),
        ("dch-last-column", "\x1b[12G\x1b[P", "abc", "...........B"),
        ("ich-control", "\x1b[1G\x1b[2@", "  abc", "BB.........."),
        ("dch-margins", "\x1b[?69h\x1b[1G\x1b[P", "bc", "...........B"),
        ("dch-inner-margins", "\x1b[?69h\x1b[1;8s\x1b[1;1H\x1b[P", "bc", ".......B...."),
        ("ich-margins", "\x1b[?69h\x1b[1G\x1b[2@", "  abc", "BB.........."),
        ("dch-double-width", "\x1b#6\x1b[1G\x1b[P", "bc", ".....B......"),
        ("dch-double-width-2", "\x1b#6\x1b[2G\x1b[2P", "a", "....BB......"),
    ];
    for (name, command, text, mask) in partial {
        suite.test(format!("partial-line-edit-background/{name}"), move || {
            let mut t = T::new(12, 3);
            t.feed(format!("abc\x1b[48;5;100m{command}"));
            assert_eq!(t.row_text(0), format!("{text:<12}"));
            assert_eq!(background_mask(&t, 0, 12), mask);
        });
    }
}

fn edits(suite: &mut Suite) {
    for (name, command, mask) in BACKGROUNDS {
        suite.test(format!("edit-fill-ignores-rendition/{name}"), move || {
            for margins in [true, false] {
                let mut t = T::new(10, 4);
                t.feed(["abcdefghij"; 4].join("\r\n"));
                if margins {
                    t.feed("\x1b[?69h\x1b[1;9s");
                }
                t.feed(format!("\x1b[2;3H\x1b[1;3;4;7;9;38;5;9;48;5;100m{command}"));
                for (y, row) in mask.iter().enumerate() {
                    for (x, filled) in row.chars().enumerate() {
                        if filled != 'B' || (margins && x == 9) {
                            continue;
                        }
                        let cell = t.at(x, y);
                        let place = format!("margins={margins} row {y} column {x}");
                        assert_eq!(t.text(cell), " ", "{place}");
                        assert!(!cell.flags.intersects(Flags::STYLE), "{place}");
                        assert_eq!(cell.bg, Color::Indexed(100), "{place}");
                    }
                }
            }
        });
    }

    let cases = [
        ("none", "", "", "abcdef", "1 2 3 4 5 6"),
        ("dch", "\x1b[2P", "", "adef  ", "1 4 5 6 - -"),
        ("ich", "\x1b[2@", "", "a  bcd", "1 - - 2 3 4"),
        ("dch-margins", "\x1b[2P", "\x1b[?69h\x1b[1;5s", "ade  f", "1 4 5 - - 6"),
        ("ich-margins", "\x1b[2@", "\x1b[?69h\x1b[1;5s", "a  bcf", "1 - - 2 3 6"),
    ];
    for (name, command, margins, text, styles) in cases {
        suite.test(format!("edit-keeps-shifted-attributes/{name}"), move || {
            let mut t = T::new(6, 2);
            t.feed(format!(
                "\x1b[38;5;1;1ma\x1b[38;5;2;4mb\x1b[38;5;3;3mc\x1b[38;5;4;5md\x1b[38;5;5;9me\x1b[38;5;6;53mf\x1b[0m{margins}\x1b[1;2H{command}"
            ));
            assert_eq!(t.row_text(0), text);
            let attributes = [Flags::BOLD, Flags::UNDERLINE, Flags::ITALIC, Flags::BLINK, Flags::STRIKE, Flags::OVERLINE];
            let actual: Vec<String> = (0..6)
                .map(|x| {
                    let cell = t.at(x, 0);
                    if cell.fg == Color::Default {
                        return "-".to_owned();
                    }
                    (1..=6u8)
                        .find(|&color| cell.fg == Color::Indexed(color) && cell.flags.intersects(attributes[usize::from(color) - 1]))
                        .map_or("?".to_owned(), |color| color.to_string())
                })
                .collect();
            assert_eq!(actual.join(" "), styles);
        });
    }

    let cases: [(&str, &str, [&str; 3]); 13] = [
        ("ech", "\x1b[X", ["", "abcdX", ""]),
        ("el-right", "\x1b[K", ["", "abcdX", ""]),
        ("el-left", "\x1b[1K", ["", "    X", ""]),
        ("el-all", "\x1b[2K", ["", "    X", ""]),
        ("ed-below", "\x1b[J", ["", "abcdX", ""]),
        ("ed-above", "\x1b[1J", ["", "    X", ""]),
        ("ed-all", "\x1b[2J", ["", "    X", ""]),
        ("ich", "\x1b[@", ["", "abcdX", ""]),
        ("dch", "\x1b[P", ["", "abcdX", ""]),
        ("il", "\x1b[L", ["", "X", "abcde"]),
        ("dl", "\x1b[M", ["", "X", ""]),
        ("su", "\x1b[S", ["abcde", "", "X"]),
        ("sd", "\x1b[T", ["", "", "Xbcde"]),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("edit-resets-pending-wrap/{name}"), move || {
            let mut t = T::new(5, 3);
            t.feed(format!("\x1b[2;1Habcde{command}X"));
            let actual: Vec<String> = (0..3).map(|y| t.row_text(t.line(y)).trim_end().to_owned()).collect();
            assert_eq!(actual, expected);
        });
    }

    let cases = [
        ("ech", "\x1b[X", "ABCX"),
        ("el-right", "\x1b[K", "ABCX"),
        ("el-left", "\x1b[1K", "   X"),
        ("el-all", "\x1b[2K", "   X"),
        ("ed-below", "\x1b[J", "ABCX"),
        ("ich", "\x1b[@", "ABCX"),
        ("dch", "\x1b[P", "ABCX"),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("double-width-edit-resets-pending-wrap/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("\x1b[2;1H\x1b#6ABCD{command}X"));
            assert_eq!(t.row_text(1).trim_end(), expected);
            assert_eq!(t.row_text(2).trim_end(), "");
            assert_eq!(t.y(), 1);
        });
    }

    suite.test("erase-scrollback", || {
        let mut t = T::new(5, 3);
        t.feed("1\r\n2\r\n3\r\n4\r\n5\x1b[2;2H");
        assert_eq!(t.history(), 2);
        t.feed("\x1b[3J");
        assert_eq!(t.history(), 0);
        assert_eq!(t.contents(), "3\n4\n5");
        assert_eq!(t.cursor(), (1, 1));
        t.feed("X");
        assert_eq!(t.row_text(1).trim(), "4X");
    });

    let cases: [(&str, &str, [&str; 5], usize); 8] = [
        ("il-left-margin", "\x1b[2;4H\x1b[L", ["A", "", "B", "C", "D"], 0),
        ("dl-left-margin", "\x1b[2;4H\x1b[M", ["A", "C", "D", "E", ""], 0),
        ("il-outside-region", "\x1b[2;4r\x1b[5;3H\x1b[L", ["A", "B", "C", "D", "E"], 2),
        ("dl-outside-region", "\x1b[2;4r\x1b[1;3H\x1b[M", ["A", "B", "C", "D", "E"], 2),
        ("il-region", "\x1b[2;4r\x1b[3;1H\x1b[2L", ["A", "B", "", "", "E"], 0),
        ("dl-region", "\x1b[2;4r\x1b[2;1H\x1b[9M", ["A", "", "", "", "E"], 0),
        ("il-outside-columns", "\x1b[?69h\x1b[2;3s\x1b[2;5H\x1b[L", ["A", "B", "C", "D", "E"], 4),
        ("dl-columns", "\x1b[?69h\x1b[1;3s\x1b[2;1H\x1b[M", ["A", "C", "D", "E", ""], 0),
    ];
    for (name, command, expected, x) in cases {
        suite.test(format!("edit-lines-cursor-and-region/{name}"), move || {
            let mut t = T::new(5, 5);
            t.feed(format!("A\r\nB\r\nC\r\nD\r\nE{command}"));
            let actual: Vec<String> = (0..5).map(|y| t.row_text(y).trim_end().to_owned()).collect();
            assert_eq!(actual, expected);
            assert_eq!(t.x(), x);
        });
    }
}

fn wide_edits(suite: &mut Suite) {
    let clusters = [("vs16", "❤\u{fe0f}"), ("devanagari", "क्\u{200d}ष")];
    for horizontal in [false, true] {
        for (name, cluster) in clusters {
            let place = if horizontal { "margin" } else { "edge" };
            suite.test(format!("grapheme-widening-at-margin/{name}-{place}"), move || {
                for chunk in [1, 64] {
                    let mut t = T::new(if horizontal { 8 } else { 4 }, 3);
                    t.feed("\x1b[?2027h");
                    t.feed(if horizontal { "\x1b[?69h\x1b[3;6s\x1b[1;6H" } else { "\x1b[1;4H" });
                    for piece in cluster.as_bytes().chunks(chunk) {
                        t.feed(piece);
                    }
                    let column = if horizontal { 2 } else { 0 };
                    assert_eq!(t.codepoint(if horizontal { 5 } else { 3 }, 0), ' ' as u32);
                    assert_eq!(t.text(t.at(column, 1)), cluster);
                    assert!(t.at(column + 1, 1).is_spacer());
                    assert_eq!(t.cursor(), (column + 2, 1));
                    t.feed("X");
                    assert_eq!(t.codepoint(column + 2, 1), 'X' as u32);
                }
            });
        }
    }

    for (name, cluster) in clusters {
        suite.test(format!("grapheme-widening-over-wide/{name}"), move || {
            for chunk in [1, 64] {
                let mut t = T::new(8, 3);
                t.feed("\x1b[?2027ha界Z\r");
                for piece in cluster.as_bytes().chunks(chunk) {
                    t.feed(piece);
                }
                assert_eq!(t.row_text(0).trim_end(), format!("{cluster} Z"));
                assert!(t.at(1, 0).is_spacer());
                assert!(!t.at(2, 0).is_spacer());
                assert_eq!(wide_cell_error(&t), None);
                assert_eq!(t.x(), 2);
            }
        });
    }

    let cases = [
        ("erase-tail", "\x1b[3G\x1b[X", "A  BC   "),
        ("erase-head", "\x1b[2G\x1b[X", "A  BC   "),
        ("overwrite-tail", "\x1b[3GX", "A XBC   "),
        ("overwrite-head", "\x1b[2GX", "AX BC   "),
        ("unicode-overwrite-tail", "\x1b[3Gé", "A éBC   "),
        ("unicode-overwrite-head", "\x1b[2Gé", "Aé BC   "),
        ("erase-to-end-from-tail", "\x1b[3G\x1b[K", "A       "),
        ("delete-wide", "\x1b[2G\x1b[2P", "ABC     "),
        ("insert-before-wide", "\x1b[2G\x1b[@", "A 界BC  "),
        ("delete-head", "\x1b[2G\x1b[P", "A BC    "),
        ("delete-tail", "\x1b[3G\x1b[P", "A BC    "),
        ("delete-into-head", "\x1b[1G\x1b[2P", " BC     "),
        ("insert-tail", "\x1b[3G\x1b[@", "A   BC  "),
        ("insert-past-edge", "\x1b[1G\x1b[6@", "      A "),
        ("delete-column-head", "\x1b[2G\x1b['~", "A BC    "),
        ("insert-column-tail", "\x1b[3G\x1b['}", "A   BC  "),
        ("forward-index", "\x1b[8G\x1b9\x1b9", " BC     "),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("wide-editing/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("A界BC{command}"));
            assert_eq!(t.row_text(0), expected);
            assert_eq!(wide_cell_error(&t), None);
        });
    }

    suite.test("resize-saved-cursor-bounds", || {
        let mut t = T::new(12, 6);
        t.feed("\x1b[6;12H\x1b[31m\x1b7\x1b[H");
        t.resize(5, 3);
        t.feed("\x1b8X");
        assert_eq!(t.codepoint(4, 2), 'X' as u32);
        assert_eq!(t.at(4, 2).fg, Color::Named(1));
        t.feed("Y");
        assert_eq!(t.cursor(), (1, 2));
    });

    suite.test("saved-pending-wrap", || {
        let mut t = T::new(4, 3);
        t.feed("ABCD\x1b7\x1b[2;1H\x1b8X");
        assert_eq!(t.row_text(0), "ABCD");
        assert_eq!(t.row_text(1), "X   ");
        assert_eq!(t.cursor(), (1, 1));
    });

    suite.test("protected-wide-erase", || {
        let mut t = T::new(8, 3);
        t.feed("A\x1b[1\"q界\x1b[0\"qBC\x1b[2G\x1b[?K");
        assert_eq!(t.text(t.at(1, 0)), "界");
        assert!(t.at(2, 0).is_spacer());
        assert!(t.at(1, 0).flags.contains(Flags::PROTECTED));
        assert_eq!(t.codepoint(3, 0), ' ' as u32);
        t.feed("\x1b[K");
        assert_eq!(t.row_text(0), "A       ");
    });

    suite.test("reflow-history", || {
        let mut t = T::new(10, 4);
        let lines: Vec<String> = (0..20).map(|i| format!("{i:02} 界abcdef")).collect();
        for line in &lines {
            t.feed(format!("{line}\r\n"));
        }
        for width in [6, 17, 8, 10] {
            t.resize(width, 4);
            assert_eq!(t.contents(), lines.join("\n"));
            assert_eq!(wide_cell_error(&t), None);
        }
    });

    for width in [3, 4, 7, 13, 20] {
        suite.test(format!("reflow-keeps-styles/width-{width}"), move || {
            let text = "abcdefghijklmnop";
            let mut t = T::new(10, 10);
            t.feed(format!("\x1b[1;38;5;100;48;5;200m{text}\x1b[0m\r\nplain"));
            for columns in [width, 10] {
                t.resize(columns, 10);
                assert_eq!(t.contents(), format!("{text}\nplain"));
                let rows = text.len().div_ceil(columns);
                for i in 0..rows * columns {
                    let cell = t.absolute_cell(i % columns, i / columns);
                    let styled = i < text.len();
                    assert_eq!(cell.fg, if styled { Color::Indexed(100) } else { Color::Default }, "cell {i}");
                    assert_eq!(cell.bg, if styled { Color::Indexed(200) } else { Color::Default }, "cell {i}");
                    assert_eq!(cell.flags.contains(Flags::BOLD), styled, "cell {i}");
                }
                let plain = t.absolute_cell(0, rows);
                assert_eq!(plain.bg, Color::Default);
                assert!(!plain.flags.contains(Flags::BOLD));
            }
        });
    }
}
