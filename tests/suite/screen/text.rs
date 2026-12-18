use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Flags, RowFlags};
use retty_tests::term::{T, Wide, trim_lines};
use retty_tests::ucd;

pub fn register(suite: &mut Suite) {
    unicode(suite);
    double_size(suite);
    charsets(suite);
    wide(suite);
    graphemes(suite);
    suite.test("input-with-no-control-characters", || {
        let mut t = T::new(40, 40);
        t.print_string("hello");
        assert_eq!((t.x(), t.y()), (5, 0));
        assert_eq!(t.plain_string(), trim_lines("hello"));
    });
    suite.test("input-with-basic-wraparound", || {
        let mut t = T::new(5, 40);
        t.print_string("helloworldabc12");
        assert_eq!((t.x(), t.y()), (4, 2));
        assert!(t.pending_wrap());
        assert_eq!(t.plain_string(), trim_lines("hello\nworld\nabc12"));
    });
    suite.test("input-that-forces-scroll", || {
        let mut t = T::new(1, 5);
        t.print_string("abcdef");
        assert_eq!((t.x(), t.y()), (0, 4));
        assert_eq!(t.plain_string(), trim_lines("b\nc\nd\ne\nf"));
    });
    suite.test("input-unique-style-per-cell", || {
        let mut t = T::new(30, 30);
        for y in 0..30 {
            for x in 0..30 {
                t.set_cursor_pos(y, x);
                t.csi(format!("48;2;{};{};0m", x, y));
                t.print(&['x' as u32]);
            }
        }
    });
    suite.test("zero-width-character-at-start", || {
        let mut t = T::new(80, 80);
        t.print(&[0x200D]);
        assert_eq!((t.x(), t.y()), (0, 0));
    });
    suite.test("zero-width-character-attaches-to-pending-wrap-cell", || {
        let mut t = T::new(2, 2);
        t.set(2027, false);
        t.print(&['x' as u32, 229, 0x0332]);
        assert_eq!(t.plain_string(), trim_lines("x\u{e5}\u{332}"));
    });
    suite.test("enabling-grapheme-mode-handles-stored-breaks", || {
        let mut t = T::new(5, 1);
        t.set(2027, false);
        t.print(&['a' as u32, 0x200B]);
        t.set(2027, true);
        t.print(&[0x0301]);
        assert_eq!(t.plain_string(), trim_lines("a\u{200b}\u{301}"));
    });
    suite.test("print-single-very-long-line", || {
        let mut t = T::new(5, 5);
        for _ in 0..1000 {
            t.print(&['x' as u32]);
        }
    });
    suite.test("print-wide-char", || {
        let mut t = T::new(80, 80);
        t.print(&[0x1F600]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F600);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("print-wide-char-at-edge-creates-spacer-head", || {
        let mut t = T::new(10, 10);
        t.set_cursor_pos(1, 10);
        t.print(&[0x1F600]);
        assert_eq!((t.x(), t.y()), (2, 1));
        assert!(t.blank(9, 0));
        assert!(t.wrapped(0));
        assert_eq!(t.codepoint(0, 1), 0x1F600);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
    });
    suite.test("text-over-a-wrapped-wide-char-drops-its-spacer-head", || {
        for text in ["y", "yz"] {
            let mut t = T::new(4, 3);
            t.feed(format!("abc\u{4e2d}\r{text}"));
            assert!(!t.at(3, 0).flags.contains(Flags::SPACER_HEAD), "{text}");
        }
    });
    suite.test("print-wide-char-with-1-column-width", || {
        let mut t = T::new(1, 2);
        t.print(&[0x1F600]);
    });
    suite.test("print-wide-char-in-single-width-terminal", || {
        let mut t = T::new(1, 80);
        t.print(&[0x1F600]);
        assert_eq!((t.x(), t.y()), (0, 0));
        assert!(t.pending_wrap());
        assert!(t.blank(0, 0));
    });
    suite.test("grapheme-that-widens-stays-narrow-in-one-column", || {
        for text in ["3\u{fe0f}", "\u{fffd}\u{602}\u{fffd}\u{602}"] {
            let mut t = T::new(1, 4);
            t.set_history(50);
            t.feed(format!("\x1b[?2027h{text}"));
            assert_eq!(t.x(), 0, "{text:?}: cursor {:?}", t.cursor());
            assert!((0..t.lines()).all(|y| t.term.screen().grid.row(y).len() <= 1 && t.wide(0, y) == Wide::Narrow));
            let saved = t.term.snapshot(10_000);
            assert_eq!(T::new(1, 4).term.restore(&saved), Ok(()), "{text:?}");
        }
    });
    suite.test("print-over-wide-char-at-0-0", || {
        let mut t = T::new(80, 80);
        t.print(&[0x1F600]);
        t.set_cursor_pos(0, 0);
        t.print(&['A' as u32]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert!(t.blank(1, 0));
    });
    suite.test("print-over-wide-char-at-col-0-corrupts-previous-row", || {
        let mut t = T::new(10, 3);
        for _ in 0..10 {
            t.print(&[0x4E2D]);
        }
        t.set_cursor_pos(2, 1);
        t.print(&['A' as u32]);
        assert_eq!(t.wide(0, 1), Wide::Narrow);
        assert_eq!(t.wide(8, 0), Wide::Wide);
        assert_eq!(t.wide(9, 0), Wide::SpacerTail);
    });
    suite.test("print-over-wide-spacer-tail", || {
        let mut t = T::new(5, 5);
        t.print(&[27211]);
        t.set_cursor_pos(1, 2);
        t.print(&['X' as u32]);
        assert!(t.blank(0, 0));
        assert_eq!(t.codepoint(1, 0), 'X' as u32);
        assert_eq!(t.wide(1, 0), Wide::Narrow);
        assert_eq!(t.plain_string(), trim_lines(" X"));
    });
    suite.test("print-multicodepoint-grapheme-disabled-mode-2027", || {
        let mut t = T::new(80, 80);
        print_family(&mut t);
        assert_eq!((t.x(), t.y()), (6, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F468);
        assert_eq!(t.grapheme(0, 0), vec![0x200D]);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
        assert_eq!(t.codepoint(2, 0), 0x1F469);
        assert_eq!(t.grapheme(2, 0), vec![0x200D]);
        assert_eq!(t.wide(2, 0), Wide::Wide);
        assert_eq!(t.wide(3, 0), Wide::SpacerTail);
        assert_eq!(t.codepoint(4, 0), 0x1F467);
        assert_eq!(t.grapheme(4, 0), Vec::<u32>::new());
        assert_eq!(t.wide(4, 0), Wide::Wide);
        assert_eq!(t.wide(5, 0), Wide::SpacerTail);
    });
    suite.test("vs16-doesnt-make-character-with-2027-disabled", || {
        let mut t = T::new(5, 5);
        t.set(2027, false);
        t.print(&[0x2764, 0xFE0F]);
        assert_eq!(t.plain_string(), trim_lines("\u{2764}\u{fe0f}"));
        assert_eq!(t.codepoint(0, 0), 0x2764);
        assert_eq!(t.grapheme(0, 0), vec![0xFE0F]);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("print-invalid-vs16-non-grapheme", || {
        let mut t = T::new(80, 80);
        t.print(&['x' as u32, 0xFE0F]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 'x' as u32);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert!(t.blank(1, 0));
    });
    suite.test("variation-selectors-apply-to-preceding-codepoint", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x1F3F4, 0x200D, 0x2620, 0xFE0F]);
        assert_eq!(t.codepoint(0, 0), 0x1F3F4);
        assert_eq!(t.grapheme(0, 0), vec![0x200D, 0x2620, 0xFE0F]);
    });
    suite.test("print-multicodepoint-grapheme-mode-2027", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        print_family(&mut t);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F468);
        assert_eq!(t.grapheme(0, 0).len(), 4);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("keypad-sequence-vs15", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x23, 0xFE0E]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 0x23);
        assert!(!t.grapheme(0, 0).is_empty());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("vs15-without-mode-2027-needs-a-pictographic-base", || {
        let mut t = T::new(10, 2);
        t.print(&[0x37, 0xFE0E, 0x2614, 0xFE0E]);
        assert!(t.grapheme(0, 0).is_empty());
        assert_eq!(t.grapheme(1, 0), vec![0xFE0E]);
    });
    suite.test("combining-mark-after-a-tab-is-dropped", || {
        let mut t = T::new(10, 2);
        t.feed("a\t\u{324}b");
        assert_eq!(t.plain_string(), trim_lines("a       b"));
    });
    suite.test("marks-new-in-unicode-18-take-no-column", || {
        let mut t = T::new(10, 2);
        t.print(&[0x41, 0x5C8, 0x42]);
        assert_eq!(t.x(), 2);
    });
    suite.test("keypad-sequence-vs16", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x23, 0xFE0F]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x23);
        assert!(!t.grapheme(0, 0).is_empty());
        assert_eq!(t.wide(0, 0), Wide::Wide);
    });
    suite.test("fitzpatrick-skin-tone-next-valid-base", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x1F44B, 0x1F3FF]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F44B);
        assert!(!t.grapheme(0, 0).is_empty());
        assert_eq!(t.wide(0, 0), Wide::Wide);
    });
    suite.test("fitzpatrick-skin-tone-next-to-non-base", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x22, 0x1F3FF, 0x22]);
        assert_eq!((t.x(), t.y()), (4, 0));
        assert_eq!(t.codepoint(0, 0), 0x22);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert_eq!(t.codepoint(1, 0), 0x1F3FF);
        assert_eq!(t.grapheme(1, 0), Vec::<u32>::new());
        assert_eq!(t.wide(1, 0), Wide::Wide);
        assert_eq!(t.codepoint(3, 0), 0x22);
        assert_eq!(t.grapheme(3, 0), Vec::<u32>::new());
        assert_eq!(t.wide(3, 0), Wide::Narrow);
    });
    suite.test("vs15-to-make-narrow-character", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x2614]);
        assert_eq!((t.x(), t.y()), (2, 0));
        t.print(&[0xFE0E]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.plain_string(), trim_lines("\u{2614}\u{fe0e}"));
        assert_eq!(t.codepoint(0, 0), 0x2614);
        assert_eq!(t.grapheme(0, 0), vec![0xFE0E]);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("vs15-on-already-narrow-emoji", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x26C8, 0xFE0E]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.plain_string(), trim_lines("\u{26c8}\u{fe0e}"));
        assert_eq!(t.codepoint(0, 0), 0x26C8);
        assert_eq!(t.grapheme(0, 0), vec![0xFE0E]);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("print-invalid-vs15-following-emoji-is-wide", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x1F9E0, 0xFE0E]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F9E0);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("print-invalid-vs15-in-emoji-zwj-sequence", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&[0x1F469, 0xFE0E, 0x200D, 0x1F466]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x1F469);
        assert_eq!(t.grapheme(0, 0), vec![0x200D, 0x1F466]);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("vs15-to-make-narrow-character-with-pending-wrap", || {
        let mut t = T::new(4, 5);
        t.set(2027, true);
        t.print(&[0x1F34B, 0x2614]);
        assert_eq!((t.x(), t.y()), (3, 0));
        assert!(t.pending_wrap());
        t.print(&[0xFE0E]);
        assert_eq!((t.x(), t.y()), (3, 0));
        assert!(!t.pending_wrap());
        assert_eq!(t.plain_string(), trim_lines("\u{1f34b}\u{2614}\u{fe0e}"));
        assert_eq!(t.codepoint(2, 0), 0x2614);
        assert_eq!(t.grapheme(2, 0), vec![0xFE0E]);
        assert_eq!(t.wide(2, 0), Wide::Narrow);
        assert_eq!(t.codepoint(0, 0), 0x1F34B);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("vs15-narrows-wide-cell-under-cursor-with-wraparound-disabled", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.set(7, false);
        t.set_cursor_pos(1, 4);
        t.print(&[0x2614]);
        t.set(69, true);
        t.set_left_and_right_margin(1, 4);
        t.set_cursor_pos(1, 4);
        t.print(&[0xFE0E]);
        assert_eq!(t.x(), 3);
        assert!(!t.pending_wrap());
        assert_eq!(t.wide(3, 0), Wide::Narrow);
        assert!(!t.grapheme(3, 0).is_empty());
        assert_eq!(t.wide(4, 0), Wide::Narrow);
    });
    suite.test("vs15-narrows-wide-cell-under-restored-pending-cursor", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.set(69, true);
        t.set_left_and_right_margin(1, 4);
        t.set_cursor_pos(1, 4);
        t.print(&['X' as u32]);
        assert!(t.pending_wrap());
        t.feed("\x1b7");
        t.set_left_and_right_margin(1, 5);
        t.set_cursor_pos(1, 4);
        t.print(&[0x2614]);
        t.feed("\x1b8");
        assert!(t.pending_wrap());
        t.print(&[0xFE0E]);
        assert_eq!(t.x(), 4);
        assert!(!t.pending_wrap());
        assert_eq!(t.wide(3, 0), Wide::Narrow);
        assert!(!t.grapheme(3, 0).is_empty());
        assert_eq!(t.wide(4, 0), Wide::Narrow);
    });
    suite.test("vs16-to-make-wide-character-on-next-line", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.csi("2C");
        t.print(&['#' as u32]);
        assert_eq!(t.x(), 2);
        assert!(t.pending_wrap());
        t.print(&[0xFE0F]);
        assert_eq!((t.x(), t.y()), (2, 1));
        assert!(!t.pending_wrap());
        assert!(t.blank(2, 0));
        assert_eq!(t.codepoint(0, 1), '#' as u32);
        assert_eq!(t.grapheme(0, 1), vec![0xFE0F]);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
    });
    suite.test("vs16-to-make-wide-character-on-next-line-with-hyperlink", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.start_hyperlink("http://example.com");
        t.csi("2C");
        t.print(&['#' as u32]);
        assert_eq!(t.x(), 2);
        assert!(t.pending_wrap());
        t.print(&[0xFE0F]);
        assert_eq!((t.x(), t.y()), (2, 1));
        assert!(!t.pending_wrap());
        assert!(t.blank(2, 0));
        assert!(t.wrapped(0));
        assert_eq!(t.codepoint(0, 1), '#' as u32);
        assert_eq!(t.grapheme(0, 1), vec![0xFE0F]);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.link(0, 1), "http://example.com");
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
        assert_eq!(t.link(1, 1), "http://example.com");
    });
    suite.test("grapheme-transfer-when-widening-wraps-to-the-next-line", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.csi("2C");
        t.print(&[0x263A, 0x200D, 0x2764]);
        assert!(t.blank(2, 0));
        assert!(t.wrapped(0));
        assert_eq!(t.codepoint(0, 1), 0x263A);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.grapheme(0, 1), vec![0x200D, 0x2764]);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
    });
    suite.test("grapheme-transfer-when-widening-wraps-below-the-scroll-region", || {
        let mut t = T::new(3, 3);
        t.set(2027, true);
        t.set_top_and_bottom_margin(1, 2);
        t.set_cursor_pos(3, 3);
        t.print(&[0x2764, 0x200D, 0x1F44D]);
        assert_eq!(t.codepoint(0, 2), 0x2764);
        assert_eq!(t.grapheme(0, 2), vec![0x200D, 0x1F44D]);
    });
    suite.test("grapheme-transfer-when-widening-scrolls-a-single-row", || {
        for alternate in [false, true] {
            for margins in [false, true] {
                let mut t = T::new(5, 1);
                t.set(2027, true);
                if alternate {
                    t.set(1047, true);
                }
                t.set_cursor_pos(1, 5);
                t.print(&['a' as u32, 0x0301]);
                t.feed("\x1bD");
                if margins {
                    t.set(69, true);
                    t.set_left_and_right_margin(3, 0);
                }
                t.set_cursor_pos(1, 5);
                t.print(&[0x2764, 0x200D, 0x1F44D]);
                let x = if margins { 2 } else { 0 };
                assert_eq!(t.codepoint(x, 0), 0x2764);
                assert_eq!(t.grapheme(x, 0), vec![0x200D, 0x1F44D]);
                if !alternate {
                    assert_eq!(t.text(t.absolute_cell(4, 0)), "a\u{301}");
                }
            }
        }
    });
    suite.test("vs16-to-make-wide-character-with-pending-wrap", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.csi("1C");
        t.print(&['#' as u32]);
        assert_eq!(t.x(), 2);
        assert!(!t.pending_wrap());
        t.print(&[0xFE0F]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert!(t.pending_wrap());
        assert_eq!(t.codepoint(1, 0), '#' as u32);
        assert_eq!(t.grapheme(1, 0), vec![0xFE0F]);
        assert_eq!(t.wide(1, 0), Wide::Wide);
        assert_eq!(t.wide(2, 0), Wide::SpacerTail);
    });
    suite.test("vs16-to-make-wide-character-with-mode-2027", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x2764, 0xFE0F]);
        assert_eq!(t.plain_string(), trim_lines("\u{2764}\u{fe0f}"));
        assert_eq!(t.codepoint(0, 0), 0x2764);
        assert_eq!(t.grapheme(0, 0), vec![0xFE0F]);
        assert_eq!(t.wide(0, 0), Wide::Wide);
    });
    suite.test("vs16-repeated-with-mode-2027", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x2764, 0xFE0F, 0x2764, 0xFE0F]);
        assert_eq!(t.plain_string(), trim_lines("\u{2764}\u{fe0f}\u{2764}\u{fe0f}"));
        for col in [0, 2] {
            assert_eq!(t.codepoint(col, 0), 0x2764);
            assert_eq!(t.grapheme(col, 0), vec![0xFE0F]);
            assert_eq!(t.wide(col, 0), Wide::Wide);
        }
    });
    suite.test("print-invalid-vs16-grapheme", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&['x' as u32, 0xFE0F]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 'x' as u32);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert!(t.blank(1, 0));
    });
    suite.test("print-invalid-vs16-with-second-char", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&['x' as u32, 0xFE0F, 'y' as u32]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 'x' as u32);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert_eq!(t.codepoint(1, 0), 'y' as u32);
        assert_eq!(t.grapheme(1, 0), Vec::<u32>::new());
        assert_eq!(t.wide(1, 0), Wide::Narrow);
    });
    suite.test("print-grapheme-u-f2-o-with-nonspacing-mark-should-be-narrow", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&['o' as u32, 0x0300]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 'o' as u32);
        assert_eq!(t.grapheme(0, 0), vec![0x0300]);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("print-devanagari-grapheme-should-be-wide", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x0915, 0x094D, 0x200D, 0x0937]);
        assert_eq!((t.x(), t.y()), (2, 0));
        assert_eq!(t.codepoint(0, 0), 0x0915);
        assert_eq!(t.grapheme(0, 0), vec![0x094D, 0x200D, 0x0937]);
        assert_eq!(t.wide(0, 0), Wide::Wide);
        assert_eq!(t.wide(1, 0), Wide::SpacerTail);
    });
    suite.test("print-devanagari-grapheme-should-be-wide-on-next-line", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.csi("2C");
        t.print(&[0x0915, 0x094D, 0x200D]);
        assert_eq!(t.x(), 2);
        assert!(t.pending_wrap());
        t.print(&[0x0937]);
        assert_eq!((t.x(), t.y()), (2, 1));
        assert!(!t.pending_wrap());
        assert!(t.blank(2, 0));
        assert_eq!(t.codepoint(0, 1), 0x0915);
        assert_eq!(t.grapheme(0, 1), vec![0x094D, 0x200D, 0x0937]);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
    });
    suite.test("print-invalid-vs16-with-second-char-combining", || {
        let mut t = T::new(80, 80);
        t.set(2027, true);
        t.print(&['n' as u32, 0xFE0F, 0x0303]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 'n' as u32);
        assert_eq!(t.grapheme(0, 0), vec![0x0303]);
        assert_eq!(t.wide(0, 0), Wide::Narrow);
        assert!(t.blank(1, 0));
    });
    suite.test("overwrite-grapheme-should-clear-grapheme-data", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&[0x26C8, 0xFE0E]);
        t.set_cursor_pos(1, 1);
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("A"));
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert_eq!(t.grapheme(0, 0), Vec::<u32>::new());
        assert_eq!(t.wide(0, 0), Wide::Narrow);
    });
    suite.test("overwrite-multicodepoint-grapheme-clears-grapheme-data", || {
        let mut t = T::new(10, 10);
        t.set(2027, true);
        print_family(&mut t);
        assert_eq!((t.x(), t.y()), (2, 0));
        t.set_cursor_pos(1, 1);
        t.print(&['X' as u32]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.plain_string(), trim_lines("X"));
    });
    suite.test("overwrite-multicodepoint-grapheme-tail-clears-grapheme-data", || {
        let mut t = T::new(10, 10);
        t.set(2027, true);
        print_family(&mut t);
        assert_eq!((t.x(), t.y()), (2, 0));
        t.set_cursor_pos(1, 2);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines(" X"));
        assert_eq!((t.x(), t.y()), (2, 0));
    });
    suite.test("print-breaks-valid-grapheme-cluster-with-prepend-ascii-for-speed", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.print(&['_' as u32, 0x0600, '1' as u32]);
        assert_eq!((t.x(), t.y()), (3, 0));
        assert_eq!(t.codepoint(1, 0), 0x0600);
        assert_eq!(t.grapheme(1, 0), Vec::<u32>::new());
        assert_eq!(t.wide(1, 0), Wide::Narrow);
        assert_eq!(t.codepoint(2, 0), '1' as u32);
        assert_eq!(t.grapheme(2, 0), Vec::<u32>::new());
        assert_eq!(t.wide(2, 0), Wide::Narrow);
    });
    suite.test("print-writes-to-bottom-if-scrolled", || {
        let mut t = T::new(5, 2);
        t.print_string("hello");
        t.set_cursor_pos(0, 0);
        t.feed("\x1bD\x1bD\x1bD");
        assert_eq!(t.plain_string(), trim_lines(""));
        t.print(&['A' as u32]);
        assert_eq!(t.plain_string(), trim_lines("\nA"));
    });
    suite.test("print-charset", || {
        let mut t = T::new(80, 80);
        t.feed("\x1b)0\x1b*0\x1b+0");
        t.print(&['`' as u32]);
        t.feed("\x1b(B");
        t.print(&['`' as u32]);
        t.feed("\x1b(B");
        t.print(&['`' as u32]);
        t.feed("\x1b(0");
        t.print(&['`' as u32]);
        assert_eq!(t.plain_string(), trim_lines("```\u{25c6}"));
    });
    suite.test("print-charset-outside-of-ascii", || {
        let mut t = T::new(80, 80);
        t.feed("\x1b)0\x1b*0\x1b+0\x1b(0");
        t.print(&['`' as u32, 0x1F600]);
        assert_eq!(t.plain_string(), trim_lines("\u{25c6}\u{1f600}"));
    });
    suite.test("print-wide-codepoint-in-a-charset-prints-it-unmapped", || {
        let mut t = T::new(10, 2);
        t.feed("\x1b(0");
        t.print(&['`' as u32, 0x1F600, 'a' as u32]);
        assert_eq!(t.x(), 4);
        assert_eq!(t.codepoint(1, 0), 0x1F600);
        assert_eq!(t.wide(1, 0), Wide::Wide);
        assert_eq!(t.plain_string(), trim_lines("\u{25c6}\u{1f600}\u{2592}"));
    });
    suite.test("print-single-shift-is-used-up-by-a-combining-character", || {
        for cluster in [false, true] {
            let mut t = T::new(10, 2);
            t.set(2027, cluster);
            t.feed("\x1b*A");
            t.print(&['#' as u32]);
            t.feed("\x1bN");
            t.print(&[0x0301, '#' as u32]);
            assert_eq!(t.x(), 2);
            assert_eq!(t.codepoint(1, 0), '#' as u32);
        }
    });
    suite.test("vs16-moving-a-character-to-the-next-line-keeps-it-unmapped", || {
        let mut t = T::new(3, 5);
        t.set(2027, true);
        t.csi("2C");
        t.print(&['#' as u32]);
        t.feed("\x1b(A");
        t.print(&[0xFE0F]);
        assert_eq!(t.codepoint(0, 1), '#' as u32);
        assert_eq!(t.wide(0, 1), Wide::Wide);
    });
    suite.test("print-invoke-charset", || {
        let mut t = T::new(80, 80);
        t.feed("\x1b)0");
        t.print(&['`' as u32]);
        t.feed("\x0e");
        t.print(&['`' as u32, '`' as u32]);
        t.feed("\x0f");
        t.print(&['`' as u32]);
        assert_eq!(t.plain_string(), trim_lines("`\u{25c6}\u{25c6}`"));
    });
    suite.test("print-kitty-unicode-placeholder", || {
        let mut t = T::new(10, 10);
        t.print(&[0x10EEEE]);
        assert_eq!((t.x(), t.y()), (1, 0));
        assert_eq!(t.codepoint(0, 0), 0x10EEEE);
    });
    suite.test("soft-wrap", || {
        let mut t = T::new(3, 80);
        t.print_string("hello");
        assert_eq!((t.x(), t.y()), (2, 1));
        assert_eq!(t.plain_string(), trim_lines("hel\nlo"));
    });
    suite.test("disabled-wraparound-with-wide-char-and-one-space", || {
        let mut t = T::new(5, 5);
        t.set(7, false);
        t.print_string("AAAA");
        t.print(&[0x1F6A8]);
        assert_eq!((t.x(), t.y()), (4, 0));
        assert_eq!(t.plain_string(), trim_lines("AAAA"));
        assert!(t.blank(4, 0));
    });
    suite.test("disabled-wraparound-with-wide-char-and-no-space", || {
        let mut t = T::new(5, 5);
        t.set(7, false);
        t.print_string("AAAAA");
        t.print(&[0x1F6A8]);
        assert_eq!((t.x(), t.y()), (4, 0));
        assert_eq!(t.plain_string(), trim_lines("AAAAA"));
        assert_eq!(t.codepoint(4, 0), 'A' as u32);
        assert_eq!(t.wide(4, 0), Wide::Narrow);
    });
    suite.test("disabled-wraparound-with-wide-grapheme-and-half-space", || {
        let mut t = T::new(5, 5);
        t.set(2027, true);
        t.set(7, false);
        t.print_string("AAAA");
        t.print(&[0x2764, 0xFE0F]);
        assert_eq!((t.x(), t.y()), (4, 0));
        assert_eq!(t.plain_string(), trim_lines("AAAA\u{2764}"));
        assert_eq!(t.codepoint(4, 0), 0x2764);
        assert_eq!(t.wide(4, 0), Wide::Narrow);
    });
    suite.test("print-with-wraparound-disabled-clears-pending-wrap-after-cbt", || {
        for wrap_on_fill in [true, false] {
            let mut t = T::new(6, 2);
            t.set(7, wrap_on_fill);
            t.print_string("abcdef");
            t.set(7, false);
            t.csi("Z");
            assert!(t.pending_wrap());
            t.print(&['x' as u32]);
            assert!(!t.pending_wrap());
            t.set(7, true);
            t.print(&['y' as u32]);
            assert_eq!((t.x(), t.y()), (2, 0));
            assert_eq!(t.plain_string(), trim_lines("xycdef"));
        }
    });
    suite.test("print-right-margin-wrap", || {
        let mut t = T::new(10, 5);
        t.print_string("123456789");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 5);
        t.print_string("XY");
        assert_eq!(t.plain_string(), trim_lines("1234X6789\n  Y"));
        assert!(!t.wrapped(0));
    });
    suite.test("print-right-margin-outside", || {
        let mut t = T::new(10, 5);
        t.print_string("123456789");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 6);
        t.print_string("XY");
        assert_eq!(t.plain_string(), trim_lines("12345XY89"));
    });
    suite.test("print-right-margin-outside-wrap", || {
        let mut t = T::new(10, 5);
        t.print_string("123456789");
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 10);
        t.print_string("XY");
        assert_eq!(t.plain_string(), trim_lines("123456789X\n  Y"));
    });
    suite.test("print-wide-after-pending-wrap-from-outside-right-margin", || {
        let mut t = T::new(5, 3);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 4);
        t.print(&[32, 32]);
        assert_eq!(t.x(), 4);
        assert!(t.pending_wrap());
        t.print(&[0x1F1E6]);
        assert_eq!((t.x(), t.y()), (1, 1));
        assert!(t.pending_wrap());
        t.print(&['X' as u32]);
        assert_eq!((t.x(), t.y()), (1, 2));
        assert_eq!(t.plain_string(), trim_lines("     \n\u{1f1e6}\nX"));
    });
    suite.test("print-narrow-after-pending-wrap-from-outside-right-margin", || {
        let mut t = T::new(5, 3);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 5);
        t.print(&['A' as u32]);
        assert!(t.pending_wrap());
        t.print(&['B' as u32]);
        assert_eq!((t.x(), t.y()), (1, 1));
        assert!(!t.pending_wrap());
        t.print(&['C' as u32]);
        assert_eq!(t.x(), 1);
        assert!(t.pending_wrap());
        t.print(&['D' as u32]);
        assert_eq!((t.x(), t.y()), (1, 2));
        assert_eq!(t.plain_string(), trim_lines("    A\nBC\nD"));
    });
    suite.test("print-wide-wrapping-from-outside-right-margin-lands-on-margin", || {
        let mut t = T::new(5, 3);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 5);
        t.print(&[0x1F1E6]);
        assert_eq!((t.x(), t.y()), (1, 1));
        assert!(t.pending_wrap());
        assert!(t.blank(4, 0));
        assert!(t.wrapped(0));
    });
    suite.test("print-grapheme-widened-at-outside-right-margin-wraps-onto-margin", || {
        let mut t = T::new(5, 3);
        t.set(2027, true);
        t.set(69, true);
        t.set_left_and_right_margin(1, 2);
        t.set_cursor_pos(1, 5);
        t.print(&[0x261D]);
        assert!(t.pending_wrap());
        t.print(&[0xFE0F]);
        assert_eq!((t.x(), t.y()), (1, 1));
        assert!(t.pending_wrap());
        assert_eq!(t.codepoint(0, 1), 0x261D);
        assert_eq!(t.wide(0, 1), Wide::Wide);
    });
    suite.test("print-wide-char-at-right-margin-does-not-create-spacer-head", || {
        let mut t = T::new(10, 10);
        t.set(69, true);
        t.set_left_and_right_margin(3, 5);
        t.set_cursor_pos(1, 5);
        t.print(&[0x1F600]);
        assert_eq!((t.x(), t.y()), (4, 1));
        assert!(t.blank(4, 0));
        assert!(!t.wrapped(0));
        assert_eq!(t.codepoint(2, 1), 0x1F600);
        assert_eq!(t.wide(2, 1), Wide::Wide);
        assert_eq!(t.wide(3, 1), Wide::SpacerTail);
    });
    suite.test("print-with-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://example.com");
        t.print_string("123456");
        for x in 0..6 {
            assert_eq!(t.link(x, 0), "http://example.com");
        }
    });
    suite.test("print-over-cell-with-same-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://example.com");
        t.print_string("123456");
        t.set_cursor_pos(1, 1);
        t.print_string("123456");
        for x in 0..6 {
            assert_eq!(t.link(x, 0), "http://example.com");
        }
    });
    suite.test("print-and-end-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://example.com");
        t.print_string("123");
        t.end_hyperlink();
        t.print_string("456");
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "http://example.com");
        }
        for x in 3..6 {
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("print-and-change-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://one.example.com");
        t.print_string("123");
        t.start_hyperlink("http://two.example.com");
        t.print_string("456");
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "http://one.example.com");
        }
        for x in 3..6 {
            assert_eq!(t.link(x, 0), "http://two.example.com");
        }
    });
    suite.test("overwrite-hyperlink", || {
        let mut t = T::new(80, 80);
        t.start_hyperlink("http://one.example.com");
        t.print_string("123");
        t.set_cursor_pos(1, 1);
        t.end_hyperlink();
        t.print_string("456");
        for x in 0..3 {
            assert_eq!(t.link(x, 0), "");
        }
    });
    suite.test("print-wide-char-at-right-edge-with-hyperlink", || {
        let mut t = T::new(10, 5);
        t.start_hyperlink("http://example.com");
        t.set_cursor_pos(1, 10);
        t.print(&[0x4E2D]);
        assert_eq!((t.x(), t.y()), (2, 1));
        assert!(t.blank(9, 0));
        assert!(t.wrapped(0));
        assert_eq!(t.codepoint(0, 1), 0x4E2D);
        assert_eq!(t.wide(0, 1), Wide::Wide);
        assert_eq!(t.link(0, 1), "http://example.com");
        assert_eq!(t.wide(1, 1), Wide::SpacerTail);
        assert_eq!(t.link(1, 1), "http://example.com");
    });
    suite.test("insert-mode-with-space", || {
        let mut t = T::new(10, 2);
        t.print_string("hello");
        t.set_cursor_pos(1, 2);
        t.set_ansi(4, true);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("hXello"));
    });
    suite.test("insert-mode-doesnt-wrap-pushed-characters", || {
        let mut t = T::new(5, 2);
        t.print_string("hello");
        t.set_cursor_pos(1, 2);
        t.set_ansi(4, true);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("hXell"));
    });
    suite.test("insert-mode-does-nothing-at-the-end-of-the-line", || {
        let mut t = T::new(5, 2);
        t.print_string("hello");
        t.set_ansi(4, true);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("hello\nX"));
    });
    suite.test("insert-mode-with-wide-characters", || {
        let mut t = T::new(5, 2);
        t.print_string("hello");
        t.set_cursor_pos(1, 2);
        t.set_ansi(4, true);
        t.print(&[0x1F600]);
        assert_eq!(t.plain_string(), trim_lines("h\u{1f600}el"));
    });
    suite.test("insert-mode-with-wide-characters-at-end", || {
        let mut t = T::new(5, 2);
        t.print_string("well");
        t.set_ansi(4, true);
        t.print(&[0x1F600]);
        assert_eq!(t.plain_string(), trim_lines("well\n\u{1f600}"));
    });
    suite.test("insert-mode-pushing-off-wide-character", || {
        let mut t = T::new(5, 2);
        t.print_string("123");
        t.print(&[0x1F600]);
        t.set_ansi(4, true);
        t.set_cursor_pos(1, 1);
        t.print(&['X' as u32]);
        assert_eq!(t.plain_string(), trim_lines("X123"));
    });
    suite.test("print-repeat-simple", || {
        let mut t = T::new(5, 5);
        t.print_string("A");
        t.csi("1b");
        assert_eq!(t.plain_string(), trim_lines("AA"));
    });
    suite.test("print-repeat-wrap", || {
        let mut t = T::new(5, 5);
        t.print_string("    A");
        t.csi("1b");
        assert_eq!(t.plain_string(), trim_lines("    A\nA"));
    });
    suite.test("print-repeat-no-previous-character", || {
        let mut t = T::new(5, 5);
        t.csi("1b");
        assert_eq!(t.plain_string(), trim_lines(""));
    });
    suite.test("print-slice-simple-ascii", || {
        let mut t = T::new(10, 3);
        t.feed("hello");
        assert_eq!(t.x(), 5);
        assert_eq!(t.plain_string(), trim_lines("hello"));
        t.csi("b");
        assert_eq!(t.plain_string(), trim_lines("helloo"));
    });
    suite.test("print-slice-charset-batched-fill", || {
        let mut t = T::new(5, 2);
        t.feed("\x1b)0\x0e");
        t.set(2027, true);
        t.csi("41m");
        t.csi("2J");
        for sgr in ["0", "0", "1", "1", "0"] {
            t.set_cursor_pos(1, 1);
            t.csi(format!("{}m", sgr));
            t.feed("lqqqkmqqqj");
            assert_eq!(
                t.plain_string(),
                trim_lines("\u{250c}\u{2500}\u{2500}\u{2500}\u{2510}\n\u{2514}\u{2500}\u{2500}\u{2500}\u{2518}")
            );
            assert!(t.pending_wrap());
        }
    });
    suite.test("print-slice-charset-single-shift-and-repeat", || {
        let mut t = T::new(10, 2);
        t.feed("\x1b(0\x1b*A\x1bN");
        t.feed("#q");
        t.csi("2b");
        t.feed("\x1b(B");
        t.csi("2b");
        assert_eq!(t.plain_string(), trim_lines("\u{a3}\u{2500}\u{2500}\u{2500}qq"));
    });
    suite.test("print-slice-wraps-and-scrolls", || {
        let mut t = T::new(5, 2);
        t.feed("abcdefghijkl");
        assert_eq!(t.plain_string(), trim_lines("fghij\nkl"));
        assert_eq!(t.x(), 2);
        assert!(!t.pending_wrap());
    });
    suite.test("print-slice-pending-wrap-state", || {
        let mut t = T::new(5, 2);
        t.feed("abcde");
        assert_eq!(t.x(), 4);
        assert!(t.pending_wrap());
        assert_eq!(t.plain_string(), trim_lines("abcde"));
    });
    suite.test("print-slice-width-transition-at-a-pending-wrap", || {
        let mut t = T::new(4, 2);
        t.set(2027, true);
        t.feed("abcd\u{4e00}");
        assert_eq!(t.plain_string(), trim_lines("abcd\n\u{4e00}"));
        assert_eq!(t.x(), 2);
    });
    suite.test("print-attributes", || {
        let mut t = T::new(5, 5);
        let sorted = |sgr: &str| {
            let mut params: Vec<String> = sgr.split(';').map(str::to_owned).collect();
            params.sort();
            params
        };
        let decrqss = |t: &mut T, sgr: &str| {
            t.csi(format!("{sgr}m"));
            let reply = t.query("\x1bP$qm\x1b\\");
            sorted(reply.strip_prefix("\x1bP1$r").and_then(|rest| rest.strip_suffix("m\x1b\\")).unwrap_or(&reply))
        };
        assert_eq!(decrqss(&mut t, "38;2;1;2;3"), sorted("0;38:2::1:2:3"));
        t.csi("0m");
        t.csi("1m");
        assert_eq!(decrqss(&mut t, "48;2;1;2;3"), sorted("0;1;48:2::1:2:3"));
        t.csi("0m");
        t.csi("1;2;3;4;5;7;8;9;53m");
        t.csi("38;2;100;200;255m");
        assert_eq!(
            decrqss(&mut t, "48;2;101;102;103"),
            sorted("0;1;2;3;4;53;5;7;8;9;38:2::100:200:255;48:2::101:102:103")
        );
        for sgr in ["4", "4:2", "4:3", "4:4", "4:5"] {
            t.csi("0m");
            assert_eq!(decrqss(&mut t, sgr), sorted(&format!("0;{sgr}")));
        }
        assert_eq!(decrqss(&mut t, "0"), sorted("0"));
    });
    suite.test("fitzpatrick-skin-tone-widens-a-narrow-base-like-vs16", || {
        let layouts = [
            (0, true, 0, 0, true, 2, 0, false),
            (0, false, 0, 0, true, 2, 0, false),
            (1, true, 1, 0, true, 2, 0, true),
            (1, false, 1, 0, true, 2, 0, true),
            (2, true, 0, 1, true, 2, 1, false),
            (2, false, 2, 0, false, 2, 0, true),
        ];
        let bases = [0x261D, 0x26F9, 0x270C, 0x270D, 0x1F3CB, 0x1F3CC, 0x1F574, 0x1F575, 0x1F590];
        let seconds = [0xFE0F, 0x1F3FB, 0x1F3FC, 0x1F3FD, 0x1F3FE, 0x1F3FF];
        for (x, wraparound, base_x, base_y, wide, cursor_x, cursor_y, pending) in layouts {
            for base in bases {
                for second in seconds {
                    let label = format!("x={x} wraparound={wraparound} base={base:x} second={second:x}");
                    let mut t = T::new(3, 5);
                    t.set(2027, true);
                    t.set(7, wraparound);
                    t.set_cursor_pos(1, x + 1);
                    t.print(&[base]);
                    t.print(&[second]);
                    assert_eq!((t.x(), t.y(), t.pending_wrap()), (cursor_x, cursor_y, pending), "{label}");
                    assert_eq!(t.codepoint(base_x, base_y), base, "{label}");
                    if wide {
                        assert_eq!(t.wide(base_x, base_y), Wide::Wide, "{label}");
                        assert_eq!(t.grapheme(base_x, base_y), vec![second], "{label}");
                        assert_eq!(t.wide(base_x + 1, base_y), Wide::SpacerTail, "{label}");
                        if base_y == 1 {
                            assert!(t.blank(2, 0) && t.wrapped(0), "{label}");
                        }
                    } else {
                        assert_eq!(t.wide(base_x, base_y), Wide::Narrow, "{label}");
                        assert!(t.grapheme(base_x, base_y).is_empty(), "{label}");
                    }
                }
            }
        }
    });
    suite.test("print-over-wide-char-with-bold", || {
        let mut t = T::new(80, 80);
        t.csi("1m");
        t.print(&[0x1F600]);
        t.set_cursor_pos(0, 0);
        t.csi("0m");
        t.print(&['A' as u32]);
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert!(!t.bold(0, 0));
        assert!(t.blank(1, 0));
        assert!(!t.bold(1, 0));
    });
    suite.test("print-over-wide-char-with-bg-color", || {
        let mut t = T::new(80, 80);
        t.feed(RED_BG);
        t.print(&[0x1F600]);
        t.set_cursor_pos(0, 0);
        t.csi("0m");
        t.print(&['A' as u32]);
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert!(!t.red_background(0, 0));
        assert!(t.blank(1, 0));
        assert!(!t.red_background(1, 0));
    });
    suite.test("caps-zero-width-codepoints-attached-to-one-cell", || {
        let mut t = T::new(2, 2);
        t.set(2027, false);
        t.print(&['A' as u32]);
        for _ in 0..64 * 4 {
            t.print(&[0x0301]);
        }
        assert!(!t.grapheme(0, 0).is_empty());
        assert!(t.grapheme(0, 0).len() <= 64);
    });
    suite.test("input-glitch-text", || {
        let glitch = include_str!("fixtures/glitch.txt");
        let mut t = T::new(30, 30);
        for _ in 0..20 {
            t.print_string(glitch);
        }
        assert!(t.y() < 30);
    });
    suite.test("print", || {
        let mut t = T::new(10, 3);
        t.feed("x");
        assert_eq!(t.codepoint(0, 0), 'x' as u32);
    });
    suite.test("basic-print", || {
        let mut t = T::new(10, 10);
        t.feed("Hello");
        assert_eq!((t.x(), t.y()), (5, 0));
        assert_eq!(t.plain_string(), trim_lines("Hello"));
    });
    suite.test("draw-fast", || {
        let mut s = K::new();
        s.feed("aaaaa");
        s.expect_line(0, "aaaaa");
        s.expect_pos(5, 0);
        s.feed("bbbbbbb");
        assert!(s.continued(1));
        assert!(s.continued(2));
        s.expect_line(0, "aaaaa");
        s.expect_line(1, "bbbbb");
        s.expect_line(2, "bb");
        s.expect_pos(2, 2);
        s.feed("c".repeat(15));
        s.expect_line(0, "bbbbb");
        s.expect_line(1, "bbccc");

        s.reset();
        s.set(7, false);
        s.feed("0123456789");
        s.expect_line(0, "01239");
        s.expect_pos(5, 0);
        s.feed("ab");
        s.expect_line(0, "0123b");
        s.expect_pos(5, 0);

        s.reset();
        s.set_ansi(4, true);
        s.feed("12345".repeat(5));
        s.cursor_back(5);
        s.expect_pos(0, 4);
        s.feed("ab");
        s.expect_line(4, "ab123");
        s.expect_pos(2, 4);
    });
    suite.test("draw-char", || {
        let mut s = K::new();
        s.feed("ココx");
        s.expect_line(0, "ココx");
        let widths: Vec<Wide> = (0..5).map(|x| s.wide(x, 0)).collect();
        assert_eq!(widths, [Wide::Wide, Wide::SpacerTail, Wide::Wide, Wide::SpacerTail, Wide::Narrow]);
        s.expect_pos(5, 0);
        s.feed("ニチハ");
        s.expect_line(0, "ココx");
        s.expect_line(1, "ニチ");
        s.expect_line(2, "ハ");
        s.expect_pos(2, 2);
        s.feed("Ƶ̧̈");
        s.expect_line(2, "ハƵ̧̈");
        s.expect_pos(3, 2);
        s.feed("xy");
        s.feed("\u{306}");
        s.expect_line(2, "ハƵ̧̈xy̆");
        s.expect_pos(5, 2);
        s.feed("c".repeat(15));
        s.expect_line(0, "ニチ");

        let expected = format!("{}\u{306}", "a".repeat(5));
        s.reset();
        s.feed(&expected);
        assert_eq!(s.line_text(0), expected);
        s.reset();
        s.feed("aaaaa");
        s.feed("\u{306}");
        assert_eq!(s.line_text(0), expected);
        s.reset();
        s.feed("aaaaa\n\r\u{306}");
        assert_eq!(s.line_text(0), "aaaaa");

        s.reset();
        s.set(7, false);
        s.feed("0\u{306}12345\u{306}6789\u{306}");
        s.expect_line(0, "0\u{306}1239\u{306}");
        s.expect_pos(5, 0);
        s.feed("ab\u{306}");
        s.expect_line(0, "0\u{306}123b\u{306}");
        s.expect_pos(5, 0);

        s.reset();
        let text = "1\u{306}2345";
        s.set_ansi(4, true);
        s.feed(text.repeat(5));
        assert_eq!(s.line_text(0), text);
        s.cursor_back(5);
        s.expect_pos(0, 4);
        s.feed("ăb");
        s.expect_line(4, "ăb1\u{306}23");
        s.expect_pos(2, 4);
    });
    suite.test("rep", || {
        let mut s = K::new();
        s.feed("a\x1b[b");
        s.expect_line(0, "aa");
        s.feed("\x1b[3b");
        s.expect_line(0, "aaaaa");
        s.feed(" \x1b[3b");
        s.expect_line(1, "    ");
    });
    suite.test("emoji-skin-tone-modifiers", || {
        let mut s = K::new();
        s.feed("\u{1f469}\u{1f3fd}");
        assert_eq!(s.line_text(0), "\u{1f469}\u{1f3fd}");
        assert_eq!(s.x(), 2);
    });
    suite.test("regional-indicators", || {
        let flag = "\u{1f1ee}\u{1f1f3}";
        let mut s = K::new();
        s.feed(flag);
        assert_eq!(s.line_text(0), flag);
        assert_eq!(s.x(), 2);
        let mut s = K::new();
        s.feed("a\u{1f1ee}b");
        assert_eq!(s.line_text(0), "a\u{1f1ee}b");
        assert_eq!(s.x(), 4);
    });
    suite.test("zwj", || {
        let mut s = K::sized(20, 5, 5);
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";
        s.feed(family);
        assert_eq!(s.line_text(0), family);
        assert_eq!(s.x(), 2);
        for (joiner, kept) in [('\u{200b}', ""), ('\u{200c}', "\u{200c}"), ('\u{200d}', "\u{200d}")] {
            s.reset();
            s.feed(format!("X{joiner}Y"));
            assert_eq!(s.line_text(0), format!("X{kept}Y"));
            assert_eq!(s.x(), 2);
        }
    });
    suite.test("variation-selectors", || {
        let mut s = K::sized(3, 5, 5);
        let q = "*\u{fe0f}";
        s.feed(q.repeat(4));
        assert_eq!(s.line_text(0), q);

        let mut s = K::sized(8, 5, 5);
        s.feed("一一⚫\u{fe0e}");
        assert_eq!([s.wide(0, 0), s.wide(2, 0), s.wide(4, 0)], [Wide::Wide, Wide::Wide, Wide::Narrow]);

        let mut s = K::new();
        s.feed("abc\u{1f44d}\u{fe0e}d");
        assert_eq!(s.line_text(0), "abc\u{1f44d}\u{fe0e}d");
        let steps: [&[(&str, usize)]; 10] = [
            &[("\u{1f610}", 2), ("\u{fe0e}", 1), ("\u{fe0e}", 1)],
            &[("\u{1f610}\u{fe0e}", 1), ("\u{fe0e}", 1)],
            &[("▶", 1), ("\u{fe0f}", 2)],
            &[("▶\u{fe0f}", 2)],
            &[("⛔\u{fe0f}", 2), ("\u{fe0f}", 2)],
            &[("⛔", 2), ("\u{fe0f}", 2)],
            &[("▶", 1), ("\u{fe0e}", 1)],
            &[("▶\u{fe0e}", 1)],
            &[("▶", 1), ("\u{fe0f}", 2), ("\u{fe0e}", 2)],
            &[("\u{1f610}", 2), ("\u{fe0e}", 1), ("\u{fe0f}", 1)],
        ];
        for steps in steps {
            s.reset();
            for &(text, x) in steps {
                s.feed(text);
                assert_eq!(s.x(), x, "{text:?} in {steps:?}");
            }
        }

        let mut w = K::new();
        w.feed("abc\u{1f610}f\r");
        w.expect_pos(0, 1);
        w.feed("\u{fe0e}");
        w.expect_pos(0, 1);
        assert_eq!(w.wide(3, 0), Wide::Wide);
        w.feed("gh");
        w.expect_pos(2, 1);
        assert_eq!(w.line_text(0), "abc\u{1f610}");
        w.expect_line(1, "gh");

        s.reset();
        s.feed(format!("\u{2757}{}", "\u{fe0f}".repeat(4500)));
    });
    suite.test("spacing-mark-widens-narrow-cell", || {
        let mut s = K::new();
        s.feed("จำ");
        assert_eq!(s.x(), 2);
        assert!(s.line_text(0).starts_with("จำ"));
        assert_eq!(s.wide(0, 0), Wide::Wide);
        for (steps, x) in [(&["จ"][..], 1), (&["จ", "ำ"][..], 2), (&["จำำ"][..], 2), (&["ກຳ"][..], 2), (&["กิ"][..], 1)]
        {
            s.reset();
            for step in steps {
                s.feed(step);
            }
            assert_eq!(s.x(), x, "{steps:?}");
        }
        let mut s = K::sized(2, 5, 5);
        s.feed("aจำ");
        s.expect_pos(2, 1);
        s.expect_line(0, "a");
        s.expect_line(1, "จำ");
    });
    suite.test("writing-with-cursor-on-trailer-of-wide-character", || {
        let mut s = K::new();
        for (text, x, expected) in [("a", 2, " a"), ("😸", 3, " 😸"), ("\u{304}", 1, "😸\u{304}"), ("\r", 0, "😸")]
        {
            s.reset();
            s.feed("😸");
            assert_eq!(s.x(), 2);
            s.cursor_to(1, 0);
            s.feed(text);
            assert_eq!(s.x(), x, "{text:?}");
            s.expect_line(0, expected);
        }
    });
    suite.test("split-utf8-and-dec-blank", || {
        let mut s = K::new();
        s.feed(b"\xc3");
        s.feed(b"\xa1");
        s.expect_line(0, "á");
        for input in ["\x1b)0\x0e/_", "\x1b(0/_"] {
            let mut s = K::new();
            s.feed(input);
            assert_eq!(s.line_text(0), "/");
            assert_eq!(s.at(1, 0).content.as_char(), Some(' '));
        }
    });
}

fn unicode(suite: &mut Suite) {
    let flag = "\u{1F1E6}\u{1F1E7}";
    let lone = "\u{1F1E8}";
    let wave = "\u{1F44B}\u{1F3FF}";
    let clusters: [(&str, String, usize, Vec<&str>); 3] = [
        ("odd-regional-indicators", format!("{flag}{lone}"), 4, vec![flag, "", lone, ""]),
        ("lone-regional-indicator", format!("a{lone}b"), 4, vec!["a", lone, "", "b"]),
        ("skin-tone-on-base", wave.to_owned(), 2, vec![wave, ""]),
    ];
    for (name, text, cursor, cells) in clusters {
        suite.test(format!("unicode-cluster-widths/{name}"), move || {
            let mut t = fixture();
            t.feed(format!("\x1b[?2027h{text}"));
            assert_eq!(t.x(), cursor);
            let actual: Vec<String> = (0..cells.len()).map(|x| t.text(t.at(x, 0))).collect();
            assert_eq!(actual, cells);
        });
    }

    suite.test("unicode-width-table", || {
        let wide = &ucd::property("EastAsianWidth.txt", &["W", "F"])
            | &ucd::property("emoji-data.txt", &["Emoji_Presentation"]);
        let marks = ucd::property("DerivedGeneralCategory.txt", &["Mn", "Me"]);
        let width = |c: u32| char::from_u32(c).and_then(retty_terminal::unicode::char_width);
        let not_wide: Vec<u32> =
            wide.iter().copied().filter(|c| !marks.contains(c) && width(*c).is_some_and(|w| w != 2)).collect();
        let not_zero: Vec<u32> =
            marks.iter().copied().filter(|c| !wide.contains(c) && width(*c).is_some_and(|w| w != 0)).collect();
        assert!(
            not_wide.is_empty(),
            "{} wide code points are not width 2: {}",
            not_wide.len(),
            ucd::ranges(not_wide, 40)
        );
        assert!(not_zero.is_empty(), "{} marks are not width 0: {}", not_zero.len(), ucd::ranges(not_zero, 40));
    });

    let excluded = ucd::property("DerivedGeneralCategory.txt", &["Cc", "Cs"]);
    let data = std::fs::read_to_string(ucd::path("GraphemeBreakTest.txt")).expect("GraphemeBreakTest.txt");
    for (number, line) in data.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut clusters: Vec<String> = Vec::new();
        let mut skip = false;
        for part in line.split_whitespace() {
            match part {
                "÷" => clusters.push(String::new()),
                "×" => {}
                hex => {
                    let c = u32::from_str_radix(hex, 16).unwrap();
                    skip |= excluded.contains(&c);
                    if let (Some(last), Some(c)) = (clusters.last_mut(), char::from_u32(c)) {
                        last.push(c);
                    }
                }
            }
        }
        clusters.retain(|cluster| !cluster.is_empty());
        if skip {
            continue;
        }
        suite.test(format!("grapheme-break-test/line-{}", number + 1), move || grapheme_break_case(&clusters));
    }

    suite.test("wrap-at-the-last-column-inside-margins-marks-the-row", || {
        let mut t = T::new(10, 3);
        t.feed("\x1b[?69h\x1b[3;10s\x1b[1;3Habcdefghij");
        assert!(t.wrapped(0));
        assert_eq!(t.row_text(1).trim(), "ij");
    });
    suite.test("soft-hyphen", || {
        for grapheme in [false, true] {
            let mut t = fixture();
            t.feed(format!("{}a\u{ad}b", if grapheme { "\x1b[?2027h" } else { "" }));
            let row = t.row_text(0);
            assert!(row.contains('\u{ad}'));
            assert_eq!(row.replace('\u{ad}', "").trim(), "ab");
        }
    });
}

fn double_size(suite: &mut Suite) {
    let cases = [
        ("double-width", "\x1b[2;1H\x1b#6", ".W...."),
        ("double-height-top", "\x1b[2;1H\x1b#3", ".T...."),
        ("double-height-bottom", "\x1b[2;1H\x1b#4", ".B...."),
        ("single-width", "\x1b[2;1H\x1b#3\x1b#5\x1b[3;1H\x1b#6\x1b#5", "......"),
        ("linefeed-scroll", "\x1b[6;1H\x1b#6\n", "....W."),
        ("reverse-index-scroll", "\x1b#6\x1bM", ".W...."),
        ("insert-line", "\x1b[3;1H\x1b#6\x1b[2;1H\x1b[L", "...W.."),
        ("delete-line", "\x1b[3;1H\x1b#6\x1b[2;1H\x1b[M", ".W...."),
        ("erase-below", "\x1b#6\x1b[5;1H\x1b#6\x1b[3;5H\x1b[J", "W....."),
        ("erase-above", "\x1b#6\x1b[5;1H\x1b#6\x1b[3;5H\x1b[1J", "....W."),
        ("erase-display", "\x1b#6\x1b[5;1H\x1b#3\x1b[2J", "......"),
        ("erase-line-keeps", "\x1b[2;1H\x1b#6\x1b[2K", ".W...."),
        ("alignment-pattern", "\x1b#6\x1b[4;1H\x1b#4\x1b#8", "......"),
        ("full-reset", "\x1b#6\x1b[4;1H\x1b#4\x1bc", "......"),
        ("column-mode", "\x1b[?40h\x1b#6\x1b[4;1H\x1b#4\x1b[?3h", "......"),
        ("left-right-mode-resets", "\x1b#6\x1b[4;1H\x1b#4\x1b[?69h", "......"),
        ("left-right-mode-ignores", "\x1b[?69h\x1b[2;1H\x1b#6\x1b#3", "......"),
    ];
    for (name, sequence, sizes) in cases {
        suite.test(format!("double-size-line-attributes/{name}"), move || {
            let mut t = T::new(20, 6);
            t.feed(sequence);
            assert_eq!(line_sizes(&t), sizes);
        });
    }

    suite.test("double-width-cursor-and-wrap", || {
        let mut t = T::new(20, 6);
        t.feed("\x1b#6\x1b[1;1H\x1b[30C");
        assert_eq!(t.x(), 9);
        t.feed("\x1b[1;1HABCDEFGHIJKL");
        assert_eq!(t.row_text(0).trim(), "ABCDEFGHIJ");
        assert_eq!(t.row_text(1).trim(), "KL");
        assert!(t.wrapped_line(0));
    });

    suite.test("double-width-moves-a-cursor-in-the-right-half-to-the-margin", || {
        for sequence in ["\x1b#6", "\x1b#3", "\x1b#4"] {
            let mut t = T::new(10, 3);
            t.feed(format!("abcdefgh{sequence}"));
            assert_eq!((t.x(), t.y(), t.pending_wrap()), (4, 0, false), "{sequence:?}");
            t.feed("X");
            assert!(t.row_text(0).starts_with("abcdX"), "{sequence:?}");
        }
    });
    suite.test("double-width-cursor-report", || {
        let mut t = T::new(12, 4);
        t.feed("\x1b#6ABCDEF\x1b[6n");
        assert_eq!(t.replies(), "\x1b[1;6R");
        assert_eq!(t.x(), 5);
        t.feed("G");
        assert_eq!(t.row_text(0).trim(), "ABCDEF");
        assert_eq!(t.row_text(1).trim(), "G");
    });

    suite.test("double-width-cursor-report-one-column", || {
        let mut t = T::new(1, 4);
        t.feed("\x1b#6\x1b[6n");
        assert!(t.row_flags(0).contains(RowFlags::DOUBLE_WIDTH));
        assert_eq!(t.replies(), "\x1b[1;1R");
    });

    let cases = [
        ("lf", "\n", "\x1b[2;1R", 1),
        ("ind", "\x1bD", "\x1b[2;1R", 1),
        ("cud", "\x1b[B", "\x1b[2;1R", 1),
        ("cuu", "\x1b[2;1H\x1b#6\x1b[A", "\x1b[1;1R", 0),
        ("dch", "\x1b[P", "\x1b[1;1R", 0),
        ("ich", "\x1b[@", "\x1b[1;1R", 0),
    ];
    for (name, command, report, row) in cases {
        suite.test(format!("double-width-one-column-keeps-cursor-in-line/{name}"), move || {
            let mut t = T::new(1, 4);
            t.feed(format!("\x1b#6{command}\x1b[6n"));
            assert_eq!(t.replies(), report);
            t.feed("x");
            assert_eq!(t.row_text(row), "x");
        });
    }

    for (name, save, restore) in [("decsc", "\x1b7", "\x1b8"), ("scosc", "\x1b[s", "\x1b[u")] {
        suite.test(format!("double-width-save-restore-keeps-pending-wrap/{name}"), move || {
            let mut t = T::new(12, 4);
            t.feed(format!("\x1b#6ABCDEF{save}\x1b[3;1H{restore}Z"));
            assert_eq!(t.row_text(0).trim(), "ABCDEF");
            assert_eq!(t.row_text(1).trim(), "Z");
        });
    }

    for (name, command) in [("cup", "\x1b[1;8H"), ("cha", "\x1b[8G"), ("hpa", "\x1b[8`")] {
        suite.test(format!("double-width-addressing/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("\x1b#6{command}"));
            assert_eq!(t.x(), 3);
            t.feed("X");
            assert_eq!(t.row_text(0).trim(), "X");
            assert_eq!(t.text(t.at(3, 0)), "X");
            assert_eq!(t.row_text(1).trim(), "");
            t.feed("\x1b[2;8H");
            assert_eq!(t.x(), 7);
        });
    }

    let arrivals = [
        ("cud", "\x1b[1;8H\x1b[B"),
        ("cuu", "\x1b[3;8H\x1b[A"),
        ("vpa", "\x1b[1;8H\x1b[2d"),
        ("vpr", "\x1b[1;8H\x1b[e"),
        ("lf", "\x1b[1;8H\n"),
        ("lf-pending-wrap", "\x1b[1;1H12345678\n"),
        ("ind", "\x1b[1;8H\x1bD"),
        ("ri", "\x1b[3;8H\x1bM"),
    ];
    for (name, command) in arrivals {
        suite.test(format!("double-width-vertical-arrival/{name}"), move || {
            let mut t = T::new(8, 3);
            t.feed(format!("\x1b[2;1H\x1b#6{command}"));
            assert_eq!(t.cursor(), (3, 1));
            t.feed("X");
            assert_eq!(t.row_text(1), "   X    ");
            assert_eq!(t.row_text(2).trim(), "");
            t.feed("\x1b[B");
            assert_eq!(t.x(), 3);
        });
    }

    suite.test("double-size-lines-in-history", || {
        let mut t = T::new(10, 3);
        t.feed("\x1b#6w\r\n\x1b#3t\r\n\x1b#4b\r\np\r\nm");
        assert_eq!(t.history(), 2);
        let flags = |line: usize| t.term.screen().grid.line(line).flags & RowFlags::DOUBLE;
        assert_eq!(flags(0), RowFlags::DOUBLE_WIDTH);
        assert_eq!(flags(1), RowFlags::DOUBLE_WIDTH | RowFlags::DOUBLE_HEIGHT_TOP);
        assert_eq!(line_sizes(&t), "B..");
    });
}

fn charsets(suite: &mut Suite) {
    let cases = [
        ("g1-shift-out-in", "\x1b)0a\x0eq\x0fq", "a─q"),
        ("g1-designated-not-invoked", "\x1b)0\x1b*0\x1b+0q", "q"),
        ("g2-locking-shift", "\x1b*0\x1bnq\x0fq", "─q"),
        ("g3-locking-shift", "\x1b+A\x1bo#\x0f#", "£#"),
        ("g2-single-shift", "\x1b*0\x1bNqq", "─q"),
        ("g3-single-shift", "\x1b+A\x1bO##", "£#"),
        ("single-shift-in-ascii-run", "\x1b*0ab\x1bNqq", "ab─q"),
        ("single-shift-cleared-by-reset", "\x1b*0\x1bN\x1bcq", "q"),
        ("uk-g0", "\x1b(A#\x1b(B#", "£#"),
        ("repeat-remaps-graphics", "\x1b(0q\x1b(B\x1b[2b", "─qq"),
        ("repeat-twice-remaps", "\x1b(0q\x1b[b\x1b(B\x1b[b", "──q"),
        ("repeat-remaps-uk", "\x1b(A#\x1b(B\x1b[b", "£#"),
        ("graphics-only-ascii", "\x1b(0`qé🙂", "◆─é🙂"),
        ("restore-designations", "\x1b7\x1b(0\x1b8\x0e\x0fq", "q"),
        ("restore-shift", "\x1b)0\x0e\x1b7\x0f\x1b8q", "─"),
        ("designation-shared-with-alternate", "\x1b(0\x1b[?1049hq", "─"),
        ("designation-keeps-other-screen-shift", "\x1b[?1049h\x0e\x1b[?1049l\x1b)0q", "q"),
    ];
    for (name, sequence, text) in cases {
        suite.test(format!("charsets/{name}"), move || {
            let mut t = fixture();
            t.feed(sequence);
            assert_eq!(t.row_text(0).trim(), text);
        });
    }
}

fn wide(suite: &mut Suite) {
    suite.test("wide-and-combining", || {
        let mut t = fixture();
        t.feed("A界e\u{301}🙂");
        assert_eq!(t.text(t.at(1, 0)), "界");
        assert!(t.at(2, 0).is_spacer());
        assert_eq!(t.text(t.at(3, 0)), "e\u{301}");
        assert!(t.at(5, 0).is_spacer());
        assert_eq!(t.x(), 6);
    });

    suite.test("emoji-selector-widens-cell", || {
        let mut t = T::new(8, 3);
        t.feed("\x1b[?2027h♥\u{fe0f}");
        assert_eq!(t.codepoint(0, 0), 0x2665);
        assert!(t.at(1, 0).is_spacer());
        assert_eq!(t.x(), 2);
        t.feed("X");
        assert_eq!(t.codepoint(2, 0), 'X' as u32);
    });

    suite.test("wide-at-edge", || {
        let mut t = T::new(5, 3);
        t.feed("abcd界Z");
        assert_eq!(t.row_text(0).trim(), "abcd");
        assert_eq!(t.row_text(1).trim(), "界Z");
        assert!(t.at(1, 1).is_spacer());
    });

    for width in [3, 4, 5, 7, 9, 13, 20, 31] {
        for text in ["abcdefghijklmnopqrstuvwxyz0123456789", "A界B漢C字D中文E終F", "éä🙂XYZ界"] {
            suite.test(format!("reflow/width-{width}-{text}"), move || {
                let mut t = T::new(10, 12);
                t.feed(format!("{text}\r\n"));
                t.resize(width, 12);
                assert_eq!(t.contents(), text);
                for line in 0..t.history() + t.lines() {
                    assert!(!t.absolute_cell(0, line).is_spacer());
                }
                t.resize(10, 12);
                assert_eq!(t.contents(), text);
            });
        }
    }

    for width in [1, 2] {
        for text in ["界", "a界b", "界界", "😀x", "x😀", "ab界cd"] {
            suite.test(format!("narrow-reflow-with-wide-characters/width-{width}-{text}"), move || {
                let mut t = T::new(4, 6);
                t.feed(text);
                t.resize(width, 6);
                assert_eq!(wide_cell_error(&t), None);
                assert!(t.x() < width);
                if width > 1 {
                    assert_eq!(t.contents(), text);
                } else {
                    assert_eq!(t.contents().replace('\n', ""), narrow_only(text));
                }
                t.resize(4, 6);
                assert_eq!(wide_cell_error(&t), None);
                if width > 1 {
                    assert_eq!(t.contents(), text);
                }
                t.feed("\r\nZ");
                assert_eq!(t.row_text(t.line(t.y())).trim(), "Z");
            });
        }
    }

    suite.test("wide-character-in-single-column", || {
        let mut t = T::new(1, 3);
        t.feed("界a😀b");
        assert_eq!(wide_cell_error(&t), None);
        assert_eq!(t.x(), 0);
        assert_eq!(t.contents().replace('\n', ""), "ab");
    });

    let cases: [(&str, &str, [&str; 2]); 5] = [
        ("inserted-wide", "hello\x1b[1;2H\x1b[4h😀", ["h😀el", ""]),
        ("wide-at-margin-wraps", "well\x1b[4h😀", ["well", "😀"]),
        ("pushed-off-wide", "123😀\x1b[1;1H\x1b[4hX", ["X123", ""]),
        ("pushed-wide-fits", "1😀\x1b[1;1H\x1b[4hXY", ["XY1😀", ""]),
        ("narrow-pushes-no-wrap", "hello\x1b[1;2H\x1b[4hX", ["hXell", ""]),
    ];
    for (name, bytes, rows) in cases {
        suite.test(format!("insert-mode-wide-characters/{name}"), move || {
            let mut t = T::new(5, 2);
            t.feed(bytes);
            assert_eq!(wide_cell_error(&t), None);
            let actual: Vec<String> = (0..2).map(|row| t.row_text(row).trim_end().to_owned()).collect();
            assert_eq!(actual, rows);
        });
    }

    for (name, before) in [("below-output", "output line\r\n"), ("top-row", "")] {
        suite.test(format!("prompt-redraw-after-reflow/{name}"), move || {
            let prompt = |width: usize| {
                let text = "~/Desktop/projects/retty (main)> ";
                format!("…{}", &text[text.len() - (width - 1)..])
            };
            let draw = |width: usize| format!("\x1b]133;A\x1b\\{}\x1b]133;B\x1b\\\r\n\x1b[J", prompt(width));
            let prompt_row = usize::from(!before.is_empty());
            let mut t = T::new(22, 6);
            t.feed(format!("{before}{}", draw(22)));
            for width in [20, 17, 12, 22] {
                t.resize(width, 6);
                assert_eq!(t.y(), prompt_row + 1);
                assert_eq!(t.row_text(prompt_row).trim(), "");
                t.feed(format!("\r\x1b[A{}", draw(width)));
                let expected = format!("{}{}", before.replace('\r', ""), prompt(width));
                assert_eq!(t.contents(), expected.trim());
                assert_eq!(t.y(), prompt_row + 1);
            }
        });
    }

    suite.test("prompt-redraw-after-history-reflow", || {
        let mut t = T::new(10, 4);
        t.feed(format!("{}\r\n\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\", "x".repeat(35)));
        t.resize(8, 4);
        assert_eq!(t.contents(), "x".repeat(35));
        assert_eq!(t.y(), 3);
        t.feed("\r\x1b]133;A\x1b\\$ \x1b]133;B\x1b\\");
        assert_eq!(t.contents(), format!("{}\n$", "x".repeat(35)));
    });

    let history = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabc";
    let replaced = |at: usize| format!("{}Z{}", &history[..at], &history[at + 1..]);
    type Case = (&'static str, String, usize, (usize, usize), String);
    let cases: Vec<Case> = vec![
        ("pending-shrink", "0123456789".into(), 8, (2, 1), "0123456789Z".into()),
        ("pending-exact", "0123456789".into(), 5, (4, 1), "0123456789Z".into()),
        ("pending-widen", "0123456789".into(), 20, (10, 0), "0123456789Z".into()),
        ("middle", "0123456".into(), 5, (2, 1), "0123456Z".into()),
        ("blank-before-cursor", "ab\x1b[7C".into(), 5, (4, 1), "abZ".into()),
        ("below-cursor", "x\r\n0123456789abc\x1b[H".into(), 5, (0, 0), "Z\n0123456789abc".into()),
        ("joined-shrink", "abcdefghijklm".into(), 5, (3, 2), "abcdefghijklmZ".into()),
        ("joined-widen", "abcdefghijklm".into(), 20, (13, 0), "abcdefghijklmZ".into()),
        ("joined-chain", "abcdefghijklmnopqrstuvwxy".into(), 12, (1, 2), "abcdefghijklmnopqrstuvwxyZ".into()),
        ("history-widen", history.into(), 20, (5, 3), format!("{history}Z")),
        ("history-shrink", history.into(), 8, (1, 5), format!("{history}Z")),
        ("history-middle", format!("{history}\x1b[3A"), 20, (15, 1), replaced(35)),
        ("history-below-shrink", format!("{history}\r\nnext\x1b[3A"), 8, (4, 1), format!("{}\nnext", replaced(44))),
        ("history-below-widen", format!("{history}\r\nnext\x1b[3A"), 20, (4, 2), format!("{}\nnext", replaced(44))),
        ("history-middle-shrink", format!("{history}\x1b[3A"), 8, (3, 1), replaced(35)),
    ];
    for (name, input, width, cursor, expected) in cases {
        suite.test(format!("reflow-cursor-row/{name}"), move || {
            let mut t = T::new(10, 6);
            t.feed(&input);
            t.resize(width, 6);
            assert_eq!(t.cursor(), cursor);
            t.feed("Z");
            assert_eq!(t.contents(), expected);
        });
    }
}

fn graphemes(suite: &mut Suite) {
    let cases = [
        ("combining", "e\u{301}", 1),
        ("emoji-zwj", "👩\u{200d}💻", 2),
        ("skin-tone", "👍🏽", 2),
        ("flag", "🇺🇦", 2),
        ("emoji-selector", "♥\u{fe0f}", 2),
        ("text-selector", "♥\u{fe0e}", 1),
        ("keycap", "1\u{fe0f}\u{20e3}", 2),
    ];
    for (name, cluster, width) in cases {
        suite.test(format!("grapheme-boundaries/{name}"), move || {
            for chunk in [1, 3, 64] {
                let mut t = T::new(6, 4);
                t.feed("\x1b[?2027h");
                for piece in cluster.as_bytes().chunks(chunk) {
                    t.feed(piece);
                }
                assert_eq!(t.text(t.at(0, 0)), cluster, "chunk {chunk}");
                assert_eq!(t.x(), width);
                assert_eq!(t.at(1, 0).is_spacer(), width == 2);
                t.feed("X");
                assert_eq!(t.codepoint(width, 0), 'X' as u32);
            }
        });
    }

    suite.test("combining-at-pending-wrap", || {
        for grapheme in [false, true] {
            let mut t = T::new(4, 3);
            if grapheme {
                t.feed("\x1b[?2027h");
            }
            t.feed("abcE");
            t.feed("\u{301}");
            assert_eq!(t.text(t.at(3, 0)), "E\u{301}");
            assert_eq!(t.y(), 0);
            t.feed("X");
            assert_eq!(t.row_text(1).trim(), "X");
            assert!(t.wrapped_line(0));
        }
    });

    suite.test("variation-selector-wrap", || {
        let mut t = T::new(4, 3);
        t.feed("\x1b[?2027habc♥");
        t.feed("\u{fe0f}");
        assert_eq!(t.row_text(0), "abc ");
        assert_eq!(t.text(t.at(0, 1)), "♥\u{fe0f}");
        assert!(t.at(1, 1).is_spacer());
        assert_eq!(t.cursor(), (2, 1));
        t.feed("X");
        assert_eq!(t.codepoint(2, 1), 'X' as u32);
    });

    suite.test("variation-selector-narrows-pending-wrap", || {
        let mut t = T::new(4, 3);
        t.feed("\x1b[?2027h🍋☔");
        assert!(t.at(1, 0).is_spacer());
        assert!(t.at(3, 0).is_spacer());
        t.feed("\u{fe0e}");
        assert_eq!(t.text(t.at(2, 0)), "☔\u{fe0e}");
        assert!(!t.at(3, 0).is_spacer());
        assert_eq!(t.x(), 3);
        t.feed("X");
        assert_eq!(t.codepoint(3, 0), 'X' as u32);
        assert_eq!(t.y(), 0);
        assert_eq!(t.text(t.at(0, 0)), "🍋");
    });

    suite.test("text-variation-ignored-after-non-base", || {
        for wide in ["😀", "中"] {
            let mut t = T::new(6, 3);
            t.feed("\x1b[?2027h");
            t.feed(format!("{wide}\u{fe0e}X"));
            assert_eq!(t.text(t.at(0, 0)), wide);
            assert!(t.at(1, 0).is_spacer());
            assert_eq!(t.codepoint(2, 0), 'X' as u32);
        }
    });

    let cases = [
        ("spacing-mark", "कि", 2),
        ("zwj-conjunct", "क्\u{200d}ष", 2),
        ("thai-sara-am", "กำ", 2),
        ("nonspacing-marks", "بِّ", 1),
        ("combining-acute", "\u{e9}", 1),
        ("newer-nonspacing-mark", "ب\u{897}", 1),
        ("hangul-jamo", "\u{1100}\u{1161}\u{11a8}", 2),
    ];
    for (name, cluster, width) in cases {
        suite.test(format!("grapheme-cluster-width/{name}"), move || {
            let mut t = T::new(10, 3);
            t.feed(format!("\x1b[?2027h{cluster}X"));
            assert_eq!(t.text(t.at(0, 0)), cluster);
            assert_eq!(t.at(1, 0).is_spacer(), width == 2);
            assert_eq!(t.codepoint(width, 0), 'X' as u32);
            assert_eq!(t.x(), width + 1);
        });
    }

    for (name, mark) in [("vs15", "\u{fe0e}"), ("vs16", "\u{fe0f}"), ("zwj", "\u{200d}"), ("combining", "\u{301}")] {
        suite.test(format!("grapheme-zero-width-without-base/{name}"), move || {
            let mut t = T::new(5, 3);
            t.feed(format!("\x1b[?2027habc😐f\r{mark}"));
            assert_eq!(t.row_text(1).trim(), "f");
            assert_eq!(t.x(), 0);
            assert_eq!(t.row_text(0), "abc😐");
        });
    }
}
