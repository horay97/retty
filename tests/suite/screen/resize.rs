use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::RowFlags;
use retty_tests::term::{T, Wide, trim_lines};

pub fn register(suite: &mut Suite) {
    resizing(suite);
    row_resizing(suite);
    suite.test("resize-less-cols-with-wide-char-then-print", || {
        let mut t = T::new(3, 3);
        t.print(&['x' as u32, 0x1F600]);
        t.resize(2, 3);
        t.set_cursor_pos(1, 2);
        t.print(&[0x1F600]);
    });
    suite.test("resize-less-cols-without-reflow-cutting-wide-char-tail", || {
        let mut t = T::new(3, 1);
        t.print(&['a' as u32, 0x4E00]);
        t.set(7, false);
        t.resize(2, 1);
        assert!(t.blank(1, 0));
    });
    suite.test("resize-with-left-and-right-margin-set", || {
        let mut t = T::new(70, 23);
        t.set(69, true);
        t.print(&['0' as u32]);
        t.set(40, true);
        t.resize(70, 23);
        t.set_left_and_right_margin(2, 0);
        t.csi("1850b");
        t.set(40, false);
        t.resize(70, 23);
    });
    suite.test("resize-prompt-redraw-clears-prompts-that-reflow-splits-or-joins", || {
        let two_line = "out\r\n\x1b]133;A;cl=line\x07LLLLLLLLLLLLLLLLLLLR\r\n\x1b]133;P;k=s\x07> \x1b]133;B\x07ls";
        let one_line = "out\r\n\x1b]133;A;cl=line\x07user@host ~/d $ \x1b]133;B\x07echo";
        let bash = "out\r\n\x1b]133;A;redraw=last;cl=line\x07first\r\n\x1b]133;P;k=s\x07abcdefghij";
        let bash_wrapped = "out\r\n\x1b]133;A;redraw=last;cl=line\x07first\r\n\x1b]133;P;k=s\x07abcdefghijklmno";
        for (input, columns, new_columns, text, x, y) in [
            (two_line, 20, 15, "out", 4, 2),
            (two_line, 20, 25, "out", 4, 2),
            (one_line, 30, 8, "out", 7, 1),
            (one_line, 30, 40, "out", 20, 1),
            (bash, 12, 6, "out\nfirst", 5, 2),
            (bash_wrapped, 12, 20, "out\nfirst\nabcdefghijkl", 3, 3),
            (bash_wrapped, 12, 6, "out\nfirst\nabcdef\nghijkl", 3, 3),
        ] {
            let mut t = T::new(columns, 6);
            t.feed(input);
            t.resize(new_columns, 6);
            assert_eq!(t.screen_string(), text, "{input:?} at {new_columns} columns");
            assert_eq!((t.x(), t.y()), (x, y), "{input:?} at {new_columns} columns");
        }
    });
    suite.test("resize-prompt-redraw-keeps-the-previous-prompt-when-reflow-joins-rows", || {
        let mut t = T::new(10, 8);
        t.feed("out\r\n\x1b]133;A;cl=line\x07P1-abcdefghijk$ \x1b]133;B\x07\r\n\x1b]133;D;0\x07\x1b]133;A;cl=line\x07P2-abcdefghijk$ \x1b]133;B\x07ls");
        t.resize(30, 8);
        assert_eq!(t.plain_string(), trim_lines("out\nP1-abcdefghijk$ "));
    });
    suite.test("resize-prompt-redraw-doesnt-pile-up-prompts-when-zsh-redraws", || {
        let mut t = T::new(80, 10);
        for (i, columns) in [80, 60, 80, 60, 80, 100, 80, 40, 80].into_iter().enumerate() {
            if i > 0 {
                t.resize(columns, 10);
            }
            let redraw = if i == 0 { "out\r\n" } else { "\r\r\x1b[A\x1b[J" };
            let padding = " ".repeat(columns - 9);
            t.feed(format!("{redraw}\x1b]133;A;cl=line\x07LEFT{padding}RIGHT\r\n\x1b]133;P;k=s\x07> \x1b]133;B\x07ls"));
            let text = t.plain_string();
            assert_eq!(text.matches("out").count(), 1, "at {columns} columns");
            assert_eq!(text.matches("LEFT").count(), 1, "at {columns} columns");
            assert_eq!(t.y(), 2, "at {columns} columns");
        }
    });
    suite.test("resize-moves-an-output-mark-on-a-wrapped-row-to-the-line-start", || {
        let mut t = T::new(10, 4);
        no_history(&mut t);
        t.feed("abcdefghijkl\x1b]133;C\x1b\\");
        assert!(t.row_flags(1).contains(RowFlags::OUTPUT_START));
        t.resize(20, 4);
        assert!(t.row_flags(0).contains(RowFlags::OUTPUT_START));
    });
    suite.test("resize-with-wraparound-off", || {
        let mut t = T::new(4, 2);
        t.set(7, false);
        t.print_string("0123");
        t.resize(2, 2);
        assert_eq!(t.plain_string(), trim_lines("01"));
    });
    suite.test("resize-with-wraparound-on", || {
        let mut t = T::new(4, 2);
        t.set(7, true);
        t.print_string("0123");
        t.resize(2, 2);
        assert_eq!(t.plain_string(), trim_lines("01\n23"));
    });
    suite.test("resize-with-high-unique-style-per-cell", || {
        let mut t = T::new(30, 30);
        for y in 0..30 {
            for x in 0..30 {
                t.set_cursor_pos(y, x);
                t.csi(format!("48;2;{};{};0m", x, y));
                t.print(&['x' as u32]);
            }
        }
        t.resize(60, 30);
    });
    suite.test("resize-with-high-unique-style-per-cell-with-wrapping", || {
        let mut t = T::new(30, 30);
        for i in 0..900 {
            t.csi(format!("48;2;{};{};0m", i >> 8, i & 0xFF));
            t.print(&['x' as u32]);
        }
        t.resize(60, 30);
    });
    suite.test("resize-with-reflow-and-saved-cursor", || {
        let mut t = T::new(2, 3);
        t.print_string("1A2B");
        t.set_cursor_pos(2, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), 'B' as u32);
        assert_eq!(t.plain_string(), trim_lines("1A\n2B"));
        t.feed("\x1b7");
        t.resize(5, 3);
        t.feed("\x1b8");
        assert_eq!(t.plain_string(), trim_lines("1A2B"));
        assert_eq!(t.codepoint(t.x(), t.y()), 'B' as u32);
    });
    suite.test("resize-with-reflow-and-saved-cursor-pending-wrap", || {
        let mut t = T::new(2, 3);
        t.print_string("1A2B");
        assert_eq!(t.codepoint(t.x(), t.y()), 'B' as u32);
        assert_eq!(t.plain_string(), trim_lines("1A\n2B"));
        t.feed("\x1b7");
        t.resize(5, 3);
        t.feed("\x1b8");
        assert_eq!(t.plain_string(), trim_lines("1A2B"));
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("1A2BX"));
    });
    suite.test("resize-pending-wrap-live-and-saved-cursors", || {
        for (text, columns, pending, expected) in [
            ("ABCD", 6, false, "ABCDX"),
            ("ABCD", 3, false, "ABC\nDX"),
            ("ABCD", 2, true, "AB\nCD\nX"),
            ("ABCD", 4, true, "ABCD\nX"),
            ("ABCDEFGH", 6, false, "ABCDEF\nGHX"),
            ("AB界", 6, false, "AB界X"),
            ("ABC", 6, false, "ABCX"),
        ] {
            for restore in [false, true] {
                let mut t = T::new(4, 5);
                t.print_string(text);
                if restore {
                    t.feed("\x1b7");
                }
                t.resize(columns, 6);
                if restore {
                    t.feed("\x1b8");
                }
                assert_eq!(t.pending_wrap(), pending, "{text} at {columns} columns, restore {restore}");
                t.print(&['X' as u32]);
                assert_eq!(t.plain_string(), expected, "{text} at {columns} columns, restore {restore}");
            }
        }
    });
    suite.test("deccolm-without-dec-mode-40", || {
        let mut t = T::new(5, 5);
        t.set(3, true);
        assert_eq!(t.columns(), 5);
        assert_eq!(t.lines(), 5);
        assert!(!t.mode(3));
    });
    suite.test("deccolm-unset", || {
        let mut t = T::new(5, 5);
        t.set(40, true);
        t.set(3, false);
        assert_eq!(t.columns(), 80);
        assert_eq!(t.lines(), 5);
    });
    suite.test("deccolm-resets-pending-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("ABCDE");
        assert!(t.pending_wrap());
        t.set(40, true);
        t.set(3, false);
        assert_eq!(t.columns(), 80);
        assert_eq!(t.lines(), 5);
        assert!(!t.pending_wrap());
    });
    suite.test("deccolm-preserves-sgr-bg", || {
        let mut t = T::new(5, 5);
        t.feed(RED_BG);
        t.set(40, true);
        t.set(3, false);
        assert!(t.red_background(0, 0));
    });
    suite.test("deccolm-resets-scroll-region", || {
        let mut t = T::new(5, 5);
        t.set(69, true);
        t.set_top_and_bottom_margin(2, 3);
        t.set_left_and_right_margin(3, 5);
        t.set(40, true);
        t.set(3, false);
        assert!(t.mode(69));
        t.set(6, true);
        t.set_cursor_pos(1, 1);
        assert_eq!((t.x(), t.y()), (0, 0));
        t.set_cursor_pos(999, 999);
        assert_eq!((t.x(), t.y()), (79, 4));
    });
    suite.test("resize-resets-synchronized-output", || {
        let mut t = T::new(10, 5);
        t.set(2026, true);
        t.resize(10, 5);
        assert!(!t.mode(2026));
    });
    suite.test("resize-erasing-the-cursor-row-leaves-its-pin-not-garbage", || {
        let mut t = T::new(12, 6);
        no_history(&mut t);
        t.cursor_absolute(0, 5);
        t.print_string("x");
        t.cursor_absolute(0, 0);
        t.resize(12, 3);
    });
    suite.test("resize-no-reflow-more-rows", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.resize_without_reflow(10, 10);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
    });
    suite.test("resize-no-reflow-less-rows", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        assert_eq!((t.x(), t.y()), (5, 2));
        t.resize_without_reflow(10, 2);
        assert_eq!((t.x(), t.y()), (5, 1));
        assert_eq!(t.plain_string(), trim_lines("2EFGH\n3IJKL"));
    });
    suite.test("resize-no-reflow-less-rows-trims-blank-lines", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD");
        color_row_starts(&mut t);
        t.cursor_absolute(5, 0);
        t.resize_without_reflow(6, 2);
        assert_eq!((t.x(), t.y()), (5, 0));
        assert_eq!(t.plain_string(), trim_lines("1ABCD"));
    });
    suite.test("resize-no-reflow-more-rows-trims-blank-lines", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD");
        color_row_starts(&mut t);
        t.cursor_absolute(5, 0);
        t.resize_without_reflow(10, 7);
        assert_eq!((t.x(), t.y()), (5, 0));
        assert_eq!(t.plain_string(), trim_lines("1ABCD"));
    });
    suite.test("resize-no-reflow-more-cols", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.resize_without_reflow(20, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
    });
    suite.test("resize-no-reflow-less-cols", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.resize_without_reflow(4, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABC\n2EFG\n3IJK"));
    });
    suite.test("resize-no-reflow-more-rows-with-scrollback-cursor-end", || {
        let mut t = T::new(7, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        t.resize_without_reflow(7, 10);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH"));
    });
    suite.test("resize-no-reflow-less-rows-with-scrollback", || {
        let mut t = T::new(7, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        t.resize_without_reflow(7, 2);
        assert_eq!(t.plain_string(), trim_lines("4ABCD\n5EFGH"));
    });
    suite.test("resize-no-reflow-less-rows-with-empty-trailing", || {
        let mut t = T::new(5, 3);
        t.print_string("1\n2\n3\n4\n5\n6\n7\n8");
        t.csi("22J");
        t.cursor_absolute(0, 0);
        t.print_string("A\nB");
        let x = t.x();
        let y = t.y();
        t.resize_without_reflow(5, 2);
        assert_eq!((t.x(), t.y()), (x, y));
        assert_eq!(t.plain_string(), trim_lines("A\nB"));
    });
    suite.test("resize-no-reflow-more-rows-with-soft-wrapping", || {
        let mut t = T::new(2, 3);
        t.print_string("1A2B\n3C4E\n5F6G");
        for y in 0..6 {
            assert_eq!(t.wrapped_line(y), y % 2 == 0);
        }
        t.resize_without_reflow(2, 10);
        assert_eq!(t.plain_string(), trim_lines("1A\n2B\n3C\n4E\n5F\n6G"));
        for y in 0..6 {
            assert_eq!(t.wrapped_line(y), y % 2 == 0);
        }
    });
    suite.test("resize-more-rows-no-scrollback", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        let x = t.x();
        let y = t.y();
        t.resize(5, 10);
        assert_eq!((t.x(), t.y()), (x, y));
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL");
    });
    suite.test("resize-more-rows-with-empty-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        let x = t.x();
        let y = t.y();
        t.resize(5, 10);
        assert_eq!((t.x(), t.y()), (x, y));
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL");
    });
    suite.test("resize-more-rows-with-populated-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
        t.cursor_absolute(0, 1);
        assert_eq!(t.codepoint(t.x(), t.y()), '4' as u32);
        t.resize(5, 10);
        assert_eq!(t.codepoint(t.x(), t.y()), '4' as u32);
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
    });
    suite.test("resize-more-cols-no-reflow", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        let x = t.x();
        let y = t.y();
        t.resize(10, 3);
        assert!(!t.pending_wrap());
        assert_eq!((t.x(), t.y()), (x + 1, y));
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL");
    });
    suite.test("resize-more-cols-perfect-split", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD2EFGH3IJKL");
        t.resize(10, 3);
        expect_screen(&mut t, "1ABCD2EFGH\n3IJKL");
    });
    suite.test("resize-no-reflow-more-cols-with-scrollback-scrolled-up", || {
        let mut t = T::new(5, 3);
        t.print_string("1\n2\n3\n4\n5\n6\n7\n8");
        assert_eq!((t.x(), t.y()), (1, 2));
        t.resize(8, 3);
        expect_screen(&mut t, "1\n2\n3\n4\n5\n6\n7\n8");
        assert_eq!((t.x(), t.y()), (1, 2));
    });
    suite.test("resize-no-reflow-less-cols-with-scrollback-scrolled-up", || {
        let mut t = T::new(5, 3);
        t.print_string("1\n2\n3\n4\n5\n6\n7\n8");
        assert_eq!((t.x(), t.y()), (1, 2));
        t.resize(4, 3);
        expect_screen(&mut t, "1\n2\n3\n4\n5\n6\n7\n8");
        assert_eq!(t.plain_string(), trim_lines("6\n7\n8"));
        assert_eq!((t.x(), t.y()), (1, 2));
    });
    suite.test("resize-more-cols-no-reflow-preserves-semantic-prompt", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n");
        t.feed("\x1b]133;A\x07");
        t.print_string("2EFGH");
        t.feed("\x1b]133;C\x07");
        t.print_string("\n3IJKL");
        t.resize_without_reflow(10, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL");
    });
    suite.test("resize-more-cols-with-reflow-that-fits-full-width", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD2EFGH\n3IJKL");
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        t.cursor_absolute(0, 1);
        assert_eq!(t.codepoint(t.x(), t.y()), '2' as u32);
        t.resize(10, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD2EFGH\n3IJKL"));
        assert_eq!((t.x(), t.y()), (5, 0));
    });
    suite.test("resize-more-cols-with-reflow-that-ends-in-newline", || {
        let mut t = T::new(6, 3);
        no_history(&mut t);
        t.print_string("1ABCD2EFGH\n3IJKL");
        assert_eq!(t.plain_string(), trim_lines("1ABCD2\nEFGH\n3IJKL"));
        t.cursor_absolute(0, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), '3' as u32);
        t.resize(10, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD2EFGH\n3IJKL"));
        assert_eq!(t.codepoint(t.x(), t.y()), '3' as u32);
    });
    suite.test("resize-more-cols-with-reflow-that-forces-more-wrapping", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD2EFGH\n3IJKL");
        t.cursor_absolute(0, 1);
        assert_eq!(t.codepoint(t.x(), t.y()), '2' as u32);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        t.resize(7, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD2E\nFGH\n3IJKL"));
        assert_eq!((t.x(), t.y()), (5, 0));
    });
    suite.test("resize-more-cols-with-reflow-that-unwraps-multiple-times", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD2EFGH3IJKL");
        t.cursor_absolute(0, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), '3' as u32);
        assert_eq!(t.plain_string(), trim_lines("1ABCD\n2EFGH\n3IJKL"));
        t.resize(15, 3);
        assert_eq!(t.plain_string(), trim_lines("1ABCD2EFGH3IJKL"));
        assert_eq!((t.x(), t.y()), (10, 0));
    });
    suite.test("resize-more-cols-with-populated-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL\n4ABCD5EFGH");
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
        t.cursor_absolute(0, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), '5' as u32);
        t.resize(10, 3);
        assert_eq!(t.plain_string(), trim_lines("2EFGH\n3IJKL\n4ABCD5EFGH"));
        assert_eq!(t.codepoint(t.x(), t.y()), '5' as u32);
    });
    suite.test("resize-more-cols-with-reflow", || {
        let mut t = T::new(2, 3);
        t.print_string("1ABC\n2DEF\n3ABC\n4DEF");
        t.cursor_absolute(0, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), 'E' as u32);
        assert_eq!(t.plain_string(), trim_lines("BC\n4D\nEF"));
        t.resize(7, 3);
        expect_screen(&mut t, "1ABC\n2DEF\n3ABC\n4DEF");
        assert_eq!((t.x(), t.y()), (2, 2));
    });
    suite.test("resize-more-rows-and-cols-with-wrapping", || {
        let mut t = T::new(2, 4);
        no_history(&mut t);
        t.print_string("1A2B\n3C4D");
        assert_eq!(t.plain_string(), trim_lines("1A\n2B\n3C\n4D"));
        t.resize(5, 10);
        assert!(!t.pending_wrap());
        assert_eq!((t.x(), t.y()), (4, 1));
        assert_eq!(t.plain_string(), trim_lines("1A2B\n3C4D"));
        expect_screen(&mut t, "1A2B\n3C4D");
    });
    suite.test("resize-less-rows-no-scrollback", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.cursor_absolute(0, 0);
        t.resize(5, 1);
        assert_eq!((t.x(), t.y()), (0, 0));
        assert_eq!(t.plain_string(), trim_lines("3IJKL"));
        expect_screen(&mut t, "3IJKL");
    });
    suite.test("resize-less-rows-moving-cursor", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.cursor_absolute(1, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), 'I' as u32);
        t.resize(5, 1);
        assert_eq!(t.plain_string(), trim_lines("3IJKL"));
        expect_screen(&mut t, "3IJKL");
        assert_eq!((t.x(), t.y()), (1, 0));
    });
    suite.test("resize-less-rows-with-empty-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL");
        t.resize(5, 1);
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL");
        assert_eq!(t.plain_string(), trim_lines("3IJKL"));
    });
    suite.test("resize-less-rows-with-populated-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
        t.resize(5, 1);
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        assert_eq!(t.plain_string(), trim_lines("5EFGH"));
    });
    suite.test("resize-less-rows-with-full-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("00000\n1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
        assert_eq!((t.x(), t.y()), (4, 2));
        t.resize(5, 2);
        assert_eq!((t.x(), t.y()), (4, 1));
        expect_screen(&mut t, "00000\n1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
        assert_eq!(t.plain_string(), trim_lines("4ABCD\n5EFGH"));
    });
    suite.test("resize-less-cols-no-reflow", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("1AB\n2EF\n3IJ");
        t.cursor_absolute(0, 0);
        t.resize(3, 3);
        assert_eq!((t.x(), t.y()), (0, 0));
        assert_eq!(t.plain_string(), trim_lines("1AB\n2EF\n3IJ"));
        expect_screen(&mut t, "1AB\n2EF\n3IJ");
    });
    suite.test("resize-less-cols-with-reflow-but-row-space", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD");
        t.cursor_absolute(4, 0);
        assert_eq!(t.codepoint(t.x(), t.y()), 'D' as u32);
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines("1AB\nCD"));
        expect_screen(&mut t, "1AB\nCD");
        assert_eq!((t.x(), t.y()), (1, 1));
    });
    suite.test("resize-less-cols-with-reflow-with-trimmed-rows", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("3IJKL\n4ABCD\n5EFGH");
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines("CD\n5EF\nGH"));
        expect_screen(&mut t, "CD\n5EF\nGH");
    });
    suite.test("resize-less-cols-with-reflow-with-trimmed-rows-and-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("3IJKL\n4ABCD\n5EFGH");
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines("CD\n5EF\nGH"));
        expect_screen(&mut t, "3IJ\nKL\n4AB\nCD\n5EF\nGH");
    });
    suite.test("resize-less-cols-with-reflow-previously-wrapped", || {
        let mut t = T::new(5, 3);
        no_history(&mut t);
        t.print_string("3IJKL4ABCD5EFGH");
        expect_screen(&mut t, "3IJKL\n4ABCD\n5EFGH");
        t.resize(3, 3);
        expect_screen(&mut t, "ABC\nD5E\nFGH");
    });
    suite.test("resize-less-cols-with-reflow-and-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1A\n2B\n3C\n4D\n5E");
        t.cursor_absolute(1, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), 'E' as u32);
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines("3C\n4D\n5E"));
        assert_eq!((t.x(), t.y()), (1, 2));
    });
    suite.test("resize-less-cols-with-reflow-previously-wrapped-and-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD2EFGH3IJKL4ABCD5EFGH");
        assert_eq!(t.plain_string(), trim_lines("3IJKL\n4ABCD\n5EFGH"));
        t.cursor_absolute(4, 2);
        assert_eq!(t.codepoint(t.x(), t.y()), 'H' as u32);
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines("CD5\nEFG\nH"));
        expect_screen(&mut t, "1AB\nCD2\nEFG\nH3I\nJKL\n4AB\nCD5\nEFG\nH");
        assert_eq!((t.x(), t.y()), (0, 2));
        assert_eq!(t.codepoint(t.x(), t.y()), 'H' as u32);
    });
    suite.test("resize-less-cols-with-scrollback-keeps-cursor-row", || {
        let mut t = T::new(5, 3);
        t.print_string("1A\n2B\n3C\n4D\n5E");
        t.csi("22J");
        t.cursor_absolute(0, 0);
        t.resize(3, 3);
        assert_eq!(t.plain_string(), trim_lines(""));
        assert_eq!((t.x(), t.y()), (0, 0));
    });
    suite.test("resize-more-rows-less-cols-with-reflow-with-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABCD\n2EFGH3IJKL\n4MNOP");
        expect_screen(&mut t, "1ABCD\n2EFGH\n3IJKL\n4MNOP");
        assert_eq!(t.plain_string(), trim_lines("2EFGH\n3IJKL\n4MNOP"));
        t.resize(2, 10);
        assert_eq!(t.plain_string(), trim_lines("BC\nD\n2E\nFG\nH3\nIJ\nKL\n4M\nNO\nP"));
        expect_screen(&mut t, "1A\nBC\nD\n2E\nFG\nH3\nIJ\nKL\n4M\nNO\nP");
    });
    suite.test("resize-more-rows-less-cols-pulls-scrollback-like-separate-resizes", || {
        let mut t = T::new(5, 2);
        t.print_string("1A\n2B\n3C\n");
        assert_eq!(t.plain_string(), trim_lines("3C"));
        assert_eq!(t.y(), 1);
        t.resize(4, 4);
        assert_eq!(t.plain_string(), trim_lines("1A\n2B\n3C"));
        assert_eq!(t.y(), 3);
    });
    suite.test("resize-more-rows-then-shrink-again", || {
        let mut t = T::new(5, 3);
        t.print_string("1ABC");
        t.resize(5, 10);
        assert_eq!(t.plain_string(), trim_lines("1ABC"));
        expect_screen(&mut t, "1ABC");
        t.resize(5, 3);
        expect_screen(&mut t, "1ABC");
        assert_eq!(t.plain_string(), trim_lines("1ABC"));
        t.resize(5, 10);
        assert_eq!(t.plain_string(), trim_lines("1ABC"));
        expect_screen(&mut t, "1ABC");
    });
    suite.test("resize-less-cols-to-eliminate-wide-char", || {
        let mut t = T::new(2, 1);
        no_history(&mut t);
        t.print_string("\u{1f600}");
        expect_screen(&mut t, "\u{1f600}");
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.codepoint(0, 0), 0x1F600);
        t.resize(1, 1);
        expect_screen(&mut t, "");
        assert!(t.blank(0, 0));
    });
    suite.test("resize-less-cols-to-wrap-wide-char", || {
        let mut t = T::new(3, 3);
        no_history(&mut t);
        t.print_string("x\u{1f600}");
        expect_screen(&mut t, "x\u{1f600}");
        assert_eq!(t.wide(1, 0), Wide::Wide);
        assert_eq!(t.codepoint(1, 0), 0x1F600);
        assert_eq!(t.wide(2, 0), Wide::SpacerTail);
        t.resize(2, 3);
        expect_screen(&mut t, "x\n\u{1f600}");
        assert!(t.blank(1, 0));
        assert!(t.wrapped(0));
    });
    suite.test("resize-less-cols-to-eliminate-wide-char-with-row-space", || {
        let mut t = T::new(2, 2);
        no_history(&mut t);
        t.print_string("\u{1f600}");
        expect_screen(&mut t, "\u{1f600}");
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
        t.resize(1, 2);
        expect_screen(&mut t, "");
    });
    suite.test("resize-less-cols-reflows-cursor-after-wrapped-text", || {
        let mut t = T::new(50, 7);
        no_history(&mut t);
        for _ in 0..30 {
            t.print_string("a");
        }
        assert_eq!((t.x(), t.y()), (30, 0));
        t.resize(25, 7);
        assert_eq!((t.x(), t.y()), (5, 1));
    });
    suite.test("resize-less-cols-reflows-cursor-after-empty-cells", || {
        let mut t = T::new(10, 3);
        no_history(&mut t);
        t.print_string("abc");
        t.csi("6C");
        assert_eq!((t.x(), t.y()), (9, 0));
        t.resize(5, 3);
        assert_eq!((t.x(), t.y()), (4, 1));
    });
    suite.test("resize-more-cols-with-wide-spacer-head", || {
        let mut t = T::new(3, 2);
        no_history(&mut t);
        t.print_string("  \u{1f600}");
        expect_screen(&mut t, "  \n\u{1f600}");
        assert!(t.blank(2, 0));
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
        t.resize(4, 2);
        expect_screen(&mut t, "  \u{1f600}");
        assert_eq!(t.wide(2, 0), Wide::Wide);
        assert_eq!(t.codepoint(2, 0), 0x1F600);
        assert_eq!(t.wide(3, 0), Wide::SpacerTail);
    });
    suite.test("resize-more-cols-with-wide-spacer-head-multiple-lines", || {
        let mut t = T::new(3, 3);
        no_history(&mut t);
        t.print_string("xxxyy\u{1f600}");
        expect_screen(&mut t, "xxx\nyy\n\u{1f600}");
        assert!(t.blank(2, 1));
        assert_eq!(t.wide(0, 2), Wide::Wide);
        assert_eq!(t.wide(1, 2), Wide::SpacerTail);
        t.resize(8, 2);
        expect_screen(&mut t, "xxxyy\u{1f600}");
        assert_eq!(t.wide(5, 0), Wide::Wide);
        assert_eq!(t.codepoint(5, 0), 0x1F600);
        assert_eq!(t.wide(6, 0), Wide::SpacerTail);
    });
    suite.test("resize-more-cols-requiring-a-wide-spacer-head", || {
        let mut t = T::new(2, 2);
        no_history(&mut t);
        t.print_string("xx\u{1f600}");
        expect_screen(&mut t, "xx\n\u{1f600}");
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
        t.resize(3, 2);
        expect_screen(&mut t, "xx\n\u{1f600}");
        assert!(t.blank(2, 0));
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.codepoint(0, 1), 0x1F600);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
    });
    suite.test("resize-more-cols-with-cursor-at-prompt", || {
        let mut t = T::new(10, 3);
        t.print_string("ABCDE\n");
        t.feed("\x1b]133;A\x07");
        t.print_string("> ");
        t.feed("\x1b]133;I\x07");
        t.print_string("echo");
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n> echo"));
        t.resize(20, 3);
        assert_eq!((t.x(), t.y()), (6, 1));
        assert_eq!(t.plain_string(), trim_lines("ABCDE"));
    });
    suite.test("resize-more-cols-with-cursor-not-at-prompt", || {
        let mut t = T::new(10, 3);
        t.print_string("ABCDE\n");
        t.feed("\x1b]133;A\x07");
        t.print_string("> ");
        t.feed("\x1b]133;I\x07");
        t.print_string("echo\noutput");
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n> echo\noutput"));
        t.resize(20, 3);
        assert_eq!((t.x(), t.y()), (6, 2));
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n> echo\noutput"));
    });
    suite.test("resize-with-prompt-redraw-last-clears-only-one-line", || {
        let mut t = T::new(10, 4);
        t.print_string("ABCDE\n");
        t.feed("\x1b]133;A;redraw=last\x07");
        t.print_string("> ");
        t.feed("\x1b]133;B\x07");
        t.print_string("hello\nworld");
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n> hello\nworld"));
        t.resize(20, 4);
        assert_eq!(t.plain_string(), trim_lines("ABCDE\n> hello"));
    });
    suite.test("resize-with-prompt-redraw-last-multiline-prompt-clears-only-last-line", || {
        let mut t = T::new(20, 5);
        t.feed("\x1b]133;A;redraw=last\x07");
        t.print_string("line1\n");
        t.feed("\x1b]133;P;k=c\x07");
        t.print_string("line2\n");
        t.feed("\x1b]133;P;k=c\x07");
        t.print_string("line3");
        assert_eq!(t.plain_string(), trim_lines("line1\nline2\nline3"));
        t.resize(30, 5);
        assert_eq!(t.plain_string(), trim_lines("line1\nline2"));
    });
    suite.test("hyperlink-cursor-state-on-resize", || {
        let mut t = T::new(5, 10);
        no_history(&mut t);
        t.start_hyperlink("http://example.com");
        t.resize(10, 10);
        t.print(&['A' as u32]);
        assert_eq!(t.link(0, 0), "http://example.com");
        t.end_hyperlink();
        t.print(&['B' as u32]);
        assert_eq!(t.link(1, 0), "");
    });
    suite.test("resize-reflow-more-cols-no-wrapped-rows", || {
        let mut t = T::new(5, 3);
        t.print_string("AAAAA\nAAAAA\nAAAAA");
        t.resize(10, 3);
        assert_eq!(total_rows(&t), 3);
        for y in 0..3 {
            assert_eq!(screen_codepoint(&t, 0, y), 'A' as u32);
        }
    });
    suite.test("resize-reflow-more-cols-wrapped-rows", || {
        let mut t = T::new(2, 4);
        t.print_string("AAAA\nAAAA");
        t.resize(4, 4);
        assert_eq!(total_rows(&t), 4);
        assert_eq!(t.history(), 0);
        assert!(!t.wrapped_line(0));
        assert_eq!(screen_codepoint(&t, 0, 0), 'A' as u32);
        assert_eq!(screen_codepoint(&t, 2, 0), 'A' as u32);
    });
    suite.test("resize-reflow-more-cols-cursor-in-wrapped-row", || {
        let mut t = T::new(2, 4);
        t.print_string("abab");
        t.cursor_absolute(1, 1);
        t.resize(4, 4);
        assert_eq!(total_rows(&t), 4);
        assert_eq!((t.x(), t.y()), (3, 0));
    });
    suite.test("resize-reflow-more-cols-cursor-in-not-wrapped-row", || {
        let mut t = T::new(2, 4);
        t.print_string("abab");
        t.cursor_absolute(1, 0);
        t.resize(4, 4);
        assert_eq!(total_rows(&t), 4);
        assert_eq!((t.x(), t.y()), (1, 0));
    });
    suite.test("resize-reflow-more-cols-cursor-in-wrapped-row-that-isnt-unwrapped", || {
        let mut t = T::new(2, 4);
        t.print_string("ababab");
        t.cursor_absolute(1, 2);
        t.resize(4, 4);
        assert_eq!(total_rows(&t), 4);
        assert_eq!((t.x(), t.y()), (1, 1));
    });
    suite.test("resize-reflow-more-cols-unwrap-wide-spacer-head", || {
        let mut t = T::new(2, 2);
        t.print_string("x\u{1f600}");
        t.resize(4, 2);
        assert_eq!(total_rows(&t), 2);
        assert_eq!(screen_codepoint(&t, 0, 0), 'x' as u32);
        assert_eq!(screen_wide(&t, 0, 0), Wide::Narrow);
        assert!(!t.wrapped_line(0));
        assert_eq!(screen_codepoint(&t, 1, 0), 0x1F600);
        assert_eq!(screen_wide(&t, 1, 0), Wide::Wide);
        assert_eq!(screen_wide(&t, 2, 0), Wide::SpacerTail);
    });
    suite.test("resize-reflow-more-cols-unwrap-wide-spacer-head-across-two-rows", || {
        let mut t = T::new(2, 3);
        t.print_string("xxx\u{1f600}");
        t.resize(4, 3);
        assert_eq!(total_rows(&t), 3);
        for x in 0..3 {
            assert_eq!(screen_codepoint(&t, x, 0), 'x' as u32);
            assert_eq!(screen_wide(&t, x, 0), Wide::Narrow);
        }
        assert!(t.wrapped_line(0));
        assert!(screen_blank(&t, 3, 0));
        assert_eq!(screen_codepoint(&t, 0, 1), 0x1F600);
        assert_eq!(screen_wide(&t, 0, 1), Wide::Wide);
        assert_eq!(screen_wide(&t, 1, 1), Wide::SpacerTail);
    });
    suite.test("resize-reflow-more-cols-unwrap-still-requires-wide-spacer-head", || {
        let mut t = T::new(2, 2);
        t.print_string("xx\u{1f600}");
        t.resize(3, 2);
        assert_eq!(total_rows(&t), 2);
        assert_eq!(screen_codepoint(&t, 0, 0), 'x' as u32);
        assert_eq!(screen_codepoint(&t, 1, 0), 'x' as u32);
        assert!(t.wrapped_line(0));
        assert!(screen_blank(&t, 2, 0));
        assert_eq!(screen_codepoint(&t, 0, 1), 0x1F600);
        assert_eq!(screen_wide(&t, 0, 1), Wide::Wide);
        assert_eq!(screen_wide(&t, 1, 1), Wide::SpacerTail);
    });
    suite.test("resize-reflow-less-cols-no-wrapped-rows", || {
        let mut t = T::new(10, 3);
        t.print_string("abcd\nabcd\nabcd");
        t.resize(5, 3);
        assert_eq!(total_rows(&t), 3);
        for y in 0..3 {
            for x in 0..4 {
                assert_eq!(screen_codepoint(&t, x, y), (97 + x) as u32);
            }
        }
    });
    suite.test("resize-reflow-less-cols-wrapped-rows", || {
        let mut t = T::new(4, 2);
        t.print_string("abcd\nabcd");
        t.resize(2, 2);
        assert_eq!(total_rows(&t), 4);
        assert_eq!(t.history(), 2);
        expect_wrapped_pairs(&t, 4);
    });
    suite.test("resize-reflow-less-cols-wrapped-rows-with-graphemes", || {
        let mut t = T::new(4, 2);
        t.print_string("abc\u{301}d\nabc\u{301}d");
        t.resize(2, 2);
        assert_eq!(total_rows(&t), 4);
        assert_eq!(t.history(), 2);
        expect_wrapped_pairs(&t, 4);
        for y in [1, 3] {
            assert_eq!(t.text(t.absolute_cell(0, y)), "c\u{301}");
        }
    });
    suite.test("resize-reflow-less-cols-cursor-in-wrapped-row", || {
        let mut t = T::new(4, 2);
        t.print_string("abcd\nabcd");
        t.cursor_absolute(2, 1);
        t.resize(2, 2);
        assert_eq!(total_rows(&t), 4);
        assert_eq!((t.x(), t.y()), (0, 1));
    });
    suite.test("resize-reflow-less-cols-wraps-spacer-head", || {
        let mut t = T::new(4, 3);
        t.print_string("xxx\u{1f600}");
        t.resize(3, 3);
        assert_eq!(total_rows(&t), 3);
        for x in 0..3 {
            assert_eq!(screen_codepoint(&t, x, 0), 'x' as u32);
        }
        assert!(t.wrapped_line(0));
        assert_eq!(screen_codepoint(&t, 0, 1), 0x1F600);
        assert_eq!(screen_wide(&t, 0, 1), Wide::Wide);
        assert_eq!(screen_wide(&t, 1, 1), Wide::SpacerTail);
    });
    suite.test("resize-reflow-less-cols-cursor-in-unchanged-row", || {
        let mut t = T::new(4, 2);
        two_short_rows(&mut t);
        t.cursor_absolute(1, 0);
        t.resize(2, 2);
        assert_eq!(total_rows(&t), 2);
        assert_eq!((t.x(), t.y()), (1, 0));
    });
    suite.test("resize-reflow-less-cols-cursor-in-blank-cell", || {
        let mut t = T::new(6, 2);
        two_short_rows(&mut t);
        t.cursor_absolute(2, 0);
        t.resize(4, 2);
        assert_eq!(total_rows(&t), 2);
        assert_eq!((t.x(), t.y()), (2, 0));
    });
    suite.test("resize-reflow-less-cols-cursor-in-final-blank-cell", || {
        let mut t = T::new(6, 2);
        two_short_rows(&mut t);
        t.cursor_absolute(3, 0);
        t.resize(4, 2);
        assert_eq!(total_rows(&t), 2);
        assert_eq!((t.x(), t.y()), (3, 0));
    });
    suite.test("resize-reflow-pin-in-blank-cells-after-line-break", || {
        for (first, wrap, pin_x, columns, x, y) in
            [("abc", false, 5, 8, 5, 1), ("abcdef", true, 3, 8, 7, 0), ("abcdef", true, 2, 3, 2, 2)]
        {
            let mut t = T::new(6, 4);
            t.print_string(first);
            if !wrap {
                t.feed("\r\n");
            }
            t.print(&['g' as u32]);
            t.cursor_absolute(pin_x, 1);
            t.feed("\x1b7");
            t.cursor_absolute(0, 0);
            t.resize(columns, 4);
            t.feed("\x1b8");
            assert_eq!((t.x(), t.y()), (x, y), "{first} at {columns} columns");
            assert!(t.blank(t.x(), t.y()));
        }
    });
    suite.test("resize-reflow-less-cols-cursor-in-wrapped-blank-cell", || {
        let mut t = T::new(6, 2);
        two_short_rows(&mut t);
        t.cursor_absolute(5, 0);
        t.feed("\x1b7");
        t.cursor_absolute(0, 1);
        t.resize(4, 2);
        assert_eq!(total_rows(&t), 2);
        t.feed("\x1b8");
        assert_eq!((t.x(), t.y()), (3, 0));
    });
    suite.test("resize-reflow-less-cols-blank-lines", || {
        let mut t = T::new(4, 3);
        t.print_string("abcd");
        t.resize(2, 3);
        assert_eq!(total_rows(&t), 3);
        assert!(t.wrapped(0));
        assert_eq!(t.codepoint(0, 0), 'a' as u32);
        assert!(!t.wrapped(1));
        assert_eq!(t.codepoint(0, 1), 'c' as u32);
    });
    suite.test("resize-reflow-less-cols-blank-lines-between", || {
        let mut t = T::new(4, 3);
        t.print_string("abcd\n\nabcd");
        t.resize(2, 3);
        assert_eq!(total_rows(&t), 5);
        assert!(!t.wrapped(0));
        assert!(t.wrapped(1));
        assert_eq!(t.codepoint(0, 1), 'a' as u32);
        assert!(!t.wrapped(2));
        assert_eq!(t.codepoint(0, 2), 'c' as u32);
    });
    suite.test("resize-reflow-less-cols-blank-lines-between-no-scrollback", || {
        let mut t = T::new(5, 3);
        t.print_string("A\n\nC");
        t.resize(2, 3);
        assert_eq!(total_rows(&t), 3);
        assert!(!t.wrapped(0));
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert!(t.blank(0, 1));
        assert!(!t.wrapped(2));
        assert_eq!(t.codepoint(0, 2), 'C' as u32);
    });
    suite.test("resize-reflow-less-cols-copy-style", || {
        let mut t = T::new(4, 2);
        t.csi("1m");
        t.print_string("abc");
        t.resize(2, 2);
        assert_eq!(total_rows(&t), 2);
        assert!(t.bold(0, 0));
        assert!(t.bold(0, 1));
    });
    suite.test("resize-reflow-less-cols-to-eliminate-a-wide-char", || {
        let mut t = T::new(2, 1);
        t.print_string("\u{1f600}");
        t.resize(1, 1);
        assert_eq!(total_rows(&t), 1);
        assert!(screen_blank(&t, 0, 0));
    });
    suite.test("resize-reflow-less-cols-to-wrap-a-wide-char", || {
        let mut t = T::new(3, 1);
        t.print_string("x\u{1f600}");
        t.resize(2, 1);
        assert_eq!(total_rows(&t), 2);
        assert_eq!(screen_codepoint(&t, 0, 0), 'x' as u32);
        assert!(t.wrapped_line(0));
        assert!(screen_blank(&t, 1, 0));
        assert_eq!(screen_codepoint(&t, 0, 1), 0x1F600);
        assert_eq!(screen_wide(&t, 0, 1), Wide::Wide);
        assert_eq!(screen_wide(&t, 1, 1), Wide::SpacerTail);
    });
    suite.test("resize-reflow-less-cols-wide-char-bulk-run", || {
        let mut t = T::new(8, 1);
        t.print(&[0x4E00, 0x4E01, 0x4E02, 0x4E03]);
        t.resize(4, 1);
        assert_eq!(total_rows(&t), 2);
        for i in 0..4 {
            let y = i / 2;
            let x = (i % 2) * 2;
            assert_eq!(screen_codepoint(&t, x, y), (0x4E00 + i) as u32);
            assert_eq!(screen_wide(&t, x, y), Wide::Wide);
            assert_eq!(screen_wide(&t, x + 1, y), Wide::SpacerTail);
        }
        assert!(t.wrapped_line(0));
        assert!(!t.wrapped_line(1));
    });
    suite.test("resize-reflow-less-cols-wide-char-bulk-run-mixed-narrow-round-trip", || {
        let mut t = T::new(9, 1);
        t.print(&[0x4E00, 'x' as u32, 0x4E01, 'y' as u32, 0x4E02, 'z' as u32]);
        let shape = [
            (0x4E00, Wide::Wide),
            (0, Wide::SpacerTail),
            ('x' as u32, Wide::Narrow),
            (0x4E01, Wide::Wide),
            (0, Wide::SpacerTail),
            ('y' as u32, Wide::Narrow),
            (0x4E02, Wide::Wide),
            (0, Wide::SpacerTail),
            ('z' as u32, Wide::Narrow),
        ];
        t.resize(6, 1);
        assert_eq!(total_rows(&t), 2);
        for (x, &(point, wide)) in shape.iter().enumerate() {
            let (column, row) = (x % 6, x / 6);
            assert_eq!((screen_codepoint(&t, column, row), screen_wide(&t, column, row)), (point, wide));
        }
        assert!(t.wrapped_line(0));
        t.resize(9, 1);
        assert_eq!(total_rows(&t), 1);
        for (x, &(point, wide)) in shape.iter().enumerate() {
            assert_eq!((screen_codepoint(&t, x, 0), screen_wide(&t, x, 0)), (point, wide));
        }
        assert!(!t.wrapped_line(0));
    });
}

fn resizing(suite: &mut Suite) {
    let cases = [
        (
            "last-output",
            "\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\cmd\r\n\x1b]133;C\x1b\\0123456789abcdefghij\r\nsecond\r\n\x1b]133;D;0\x1b\\\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\",
            "0123456789abcdefghij\nsecond",
        ),
        (
            "input",
            "0123456789abcdefghijklmno\r\n\x1b]133;A;redraw=0\x1b\\$ \x1b]133;B\x1b\\echo 0123456789abc",
            "echo 0123456789abc",
        ),
    ];
    for (name, input, expected) in cases {
        suite.test(format!("copy-fallback-after-reflow/{name}"), move || {
            let mut t = T::new(20, 6);
            t.feed(input);
            assert_eq!(copied(&t), expected);
            for width in [10, 7, 30, 20] {
                t.resize(width, 6);
                assert_eq!(copied(&t), expected, "width {width}");
            }
        });
    }

    let cases = [
        (
            "last-output",
            "\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\cmd\r\n\x1b]133;C\x1b\\ABCDEFGHIJabcdefghijklmnopqrstuvw\r\nxyz\r\n\x1b]133;D;0\x1b\\\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\",
            "ABCDEFGHIJabcdefghijklmnopqrstuvw\nxyz",
        ),
        (
            "running-output",
            "\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\cmd\r\n\x1b]133;C\x1b\\ABCDEFGHIJabcdefghijklmnopqrstuvw\r\nxyz\r\nlast",
            "ABCDEFGHIJabcdefghijklmnopqrstuvw\nxyz\nlast",
        ),
        (
            "input",
            "\x1b]133;A;redraw=0\x1b\\$ \x1b]133;B\x1b\\echo 0123456789abcdefghijklmnopqrstuvwxyz",
            "echo 0123456789abcdefghijklmnopqrstuvwxyz",
        ),
    ];
    for (name, input, expected) in cases {
        suite.test(format!("copy-fallback-after-history-reflow/{name}"), move || {
            let mut t = T::new(10, 3);
            t.feed(input);
            assert!(t.history() > 0);
            assert_eq!(copied(&t), expected);
            for width in [5, 7, 30, 10, 4, 10] {
                t.resize(width, 3);
                assert_eq!(copied(&t), expected, "width {width}");
            }
        });
    }

    let cases = [
        ("kept", 8, "AAAAA\n0123456789abcdefghijklmnoABCDE\nFGHIJ"),
        ("start-line-trimmed", 5, "0123456789abcdefghijklmnoABCDE\nFGHIJ"),
        ("start-partly-trimmed", 3, "abcdefghijklmnoABCDE\nFGHIJ"),
        ("only-tail-kept", 0, "ABCDE\nFGHIJ"),
    ];
    for (name, history, expected) in cases {
        suite.test(format!("copy-fallback-after-reflow-trims-history/{name}"), move || {
            let mut t = T::new(15, 3);
            t.set_history(history);
            t.feed("\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\cmd\r\n\x1b]133;C\x1b\\AAAAA\r\n0123456789abcdefghijklmnoABCDE\r\nFGHIJ\r\n\x1b]133;D;0\x1b\\\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\");
            t.resize(5, 3);
            assert_eq!(copied(&t), expected);
        });
    }

    suite.test("reflow-cursor-inside-history-wrapped-line", || {
        let text = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHI";
        let mut t = T::new(10, 3);
        t.feed(format!("{text}\x1b[2A"));
        t.resize(8, 3);
        assert_eq!(t.contents(), text);
        assert!(t.y() < 3);
    });

    let cases = [("fits", 5, 0, "prompt>X"), ("blank-tail", 6, 1, "prompt>X"), ("overflow", 4, 0, "pager1 X")];
    for (name, rows, cursor_y, cursor_row) in cases {
        suite.test(format!("height-shrink-keeps-rows-below-cursor/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed("top\r\nprompt> \r\npager1\r\npager2\r\npager3\r\npager4\x1b[4A\x1b[8G");
            t.resize(20, rows);
            assert_eq!(t.contents(), "top\nprompt>\npager1\npager2\npager3\npager4");
            assert_eq!(t.cursor(), (7, cursor_y));
            t.feed("X");
            assert_eq!(t.row_text(t.line(cursor_y)).trim(), cursor_row);
        });
    }

    for (name, cursor, cursor_x) in [("home", "\x1b[H", 0), ("second-row", "\x1b[2;3H", 2)] {
        suite.test(format!("narrowing-keeps-rows-below-cursor/{name}"), move || {
            let expected = "AAAAAAAAAA\nBBBBBBBBBB\nCCCCCCCCCC\nDDDDDDDDDD";
            let mut t = T::new(10, 4);
            t.feed(format!("AAAAAAAAAA\r\nBBBBBBBBBB\r\nCCCCCCCCCC\r\nDDDDDDDDDD{cursor}"));
            t.resize(5, 4);
            assert_eq!(t.contents(), expected);
            assert_eq!(t.cursor(), (cursor_x, 0));
            t.resize(10, 4);
            assert_eq!(t.contents(), expected);
        });
    }

    suite.test("alternate-narrowing-keeps-cursor-row", || {
        let mut t = T::new(10, 4);
        t.feed("\x1b[?1049hAAAAAAAAAA\r\nBBBBBBBBBB\r\nCCCCCCCCCC\r\nDDDDDDDDDD\x1b[H");
        t.resize(5, 4);
        assert_eq!(t.row_text(0), "AAAAA");
        assert_eq!(t.y(), 0);
    });

    suite.test("alternate-shrink-keeps-own-cursor-row", || {
        let mut t = T::new(10, 6);
        t.feed("\x1b[?1049h\x1b[1;1HTop\x1b[2;1HOther\x1b[5;1HActive\x1b[6;1HCursor");
        t.resize(10, 2);
        assert_eq!(t.row_text(0).trim(), "Active");
        assert_eq!(t.row_text(1).trim(), "Cursor");
        assert_eq!(t.cursor(), (6, 1));
    });

    for (name, enter, leave) in
        [("1049", "\x1b[?1049h", "\x1b[?1049l"), ("1048-1047", "\x1b[?1048h\x1b[?1047h", "\x1b[?1047l\x1b[?1048l")]
    {
        suite.test(format!("primary-reflow-during-alternate-keeps-cursor-cell/{name}"), move || {
            let mut t = T::new(12, 3);
            t.feed(format!("abcdefghijkl\x1b[1;9H{enter}"));
            t.resize(6, 3);
            t.feed(format!("{leave}X"));
            assert_eq!(t.row_text(0), "abcdef");
            assert_eq!(t.row_text(1), "ghXjkl");
        });
    }

    suite.test("prompt-kept-without-redraw", || {
        let prompt = "~/Desktop/projects/retty> ";
        let mut t = T::new(26, 6);
        t.feed(format!("\x1b]133;A;redraw=0\x1b\\{prompt}\x1b]133;B\x1b\\\r\n"));
        t.resize(18, 6);
        assert_eq!(t.contents(), prompt.trim());
        assert_eq!(t.y(), 2);
    });

    suite.test("output-reflows-after-command-start", || {
        let mut t = T::new(20, 6);
        t.feed("\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\cmd\r\n\x1b]133;C\x1b\\abcdefghijklmnopq\r\n");
        t.resize(10, 6);
        assert_eq!(t.contents(), "$ cmd\nabcdefghijklmnopq");
        assert_eq!(t.y(), 3);
    });
}

fn row_resizing(suite: &mut Suite) {
    for width in [3, 4, 5, 7, 11] {
        suite.test(format!("reflow-keeps-graphemes/width-{width}"), move || {
            let unit = "xe\u{301}👩\u{200d}💻🇩🇪1\u{fe0f}\u{20e3}y";
            let text = unit.repeat(3);
            let mut t = T::new(10, 12);
            t.feed(format!("\x1b[?2027h{text}\r\n"));
            for columns in [width, 10] {
                t.resize(columns, 12);
                assert_eq!(t.contents(), text);
                for line in 0..t.history() + t.lines() {
                    assert!(!t.absolute_cell(0, line).is_spacer());
                }
            }
        });
    }

    let cases: [(&str, &[usize]); 3] = [("grow", &[10, 3]), ("shrink", &[2, 3]), ("cycle", &[2, 10, 2, 7, 3])];
    for (name, heights) in cases {
        suite.test(format!("resize-rows-keeps-content-and-cursor/{name}"), move || {
            let mut t = T::new(5, 3);
            t.feed("1ABCD\r\n2EFGH\r\n3IJKL\r\n4ABCD\r\n5EFGH\x1b[2;1H");
            assert_eq!(t.history(), 2);
            for &rows in heights {
                t.resize(5, rows);
                assert_eq!(t.contents(), "1ABCD\n2EFGH\n3IJKL\n4ABCD\n5EFGH");
                assert_eq!(t.text(t.at(t.x(), t.y())), "4", "rows {rows}");
            }
            t.feed("X");
            assert_eq!(t.contents(), "1ABCD\n2EFGH\n3IJKL\nXABCD\n5EFGH");
        });
    }

    suite.test("resize-rows-round-trip-adds-no-history", || {
        let mut t = T::new(5, 5);
        t.feed("1ABC");
        for rows in [10, 3, 10, 1, 5] {
            t.resize(5, rows);
            assert_eq!(t.history(), 0);
            assert_eq!(t.row_text(0).trim_end(), "1ABC");
            assert_eq!(t.cursor(), (4, 0));
        }
    });

    for width in [2, 3, 4, 5] {
        suite.test(format!("reflow-with-bounded-history/width-{width}"), move || {
            let mut t = T::new(8, 4);
            t.set_history(3);
            let lines: Vec<String> = (0..10).map(|i| format!("{i:02}abcdef")).collect();
            let last = lines.last().unwrap().clone();
            t.feed(lines.join("\r\n"));
            for columns in [width, 8] {
                t.resize(columns, 4);
                assert!(t.history() <= 3);
                assert!(t.contents().ends_with(&last));
                let cursor_row = t.row_text(t.line(t.y())).trim_end().to_owned();
                assert!(!cursor_row.is_empty() && last.ends_with(&cursor_row));
                assert_eq!(t.x(), if 8 % columns != 0 { 8 % columns } else { columns - 1 });
                for line in 0..t.history() + 4 {
                    assert!(!t.absolute_cell(0, line).is_spacer());
                }
            }
            t.feed("\r\nnext");
            assert!(t.contents().ends_with(&format!("{last}\nnext")));
        });
    }

    suite.test("resize-with-horizontal-margins", || {
        let mut t = T::new(20, 6);
        t.feed("\x1b[?69h\x1b[5;18s\x1b[2;5r");
        t.resize(8, 6);
        let margins = t.term.margins();
        assert!(margins.left <= margins.right && margins.right < 8 && margins.bottom < 6);
        t.feed(format!("\x1b[1;1H{}\x1b[L\x1b[M\x1b[@\x1b[P\x1b[S\x1b[T", "x".repeat(40)));
        t.resize(20, 6);
        assert!(t.term.margins().right < 20);
        t.feed("\x1b[1;1Hok");
        assert_eq!(&t.row_text(t.history())[..2], "ok");
    });
}
