use retty_render::{Cursor, Frame, Rgb, Style, Text, View};
use retty_terminal::{Point, SearchMatch, Underline, xterm_color};
use retty_tests::encode::base64;
use retty_tests::term::T;

use crate::support::Suite;

mod crt;
mod glyphs;
mod gpu;

struct F {
    t: T,
    frame: Frame,
    view: View,
}

impl F {
    fn new() -> Self {
        Self { t: T::new(12, 4), frame: Frame::default(), view: View::default() }
    }

    fn feed(&mut self, bytes: impl AsRef<[u8]>) {
        self.t.feed(bytes);
    }

    /// Updates the frame, frozen while synchronized output is on.
    fn update(&mut self) -> Vec<bool> {
        self.view.frozen = self.t.term.is_synchronized();
        self.frame.update(&mut self.t.term, &self.view);
        self.frame.dirty().to_vec()
    }

    fn texts(&self) -> Vec<Text> {
        self.frame.cells().iter().map(|cell| cell.text.clone()).collect()
    }

    fn scroll_to(&mut self, line: u64) {
        let trimmed = self.t.term.screen().grid.trimmed();
        self.t.term.scroll_viewport_to(trimmed + line);
    }
}

const ALL: [bool; 4] = [true; 4];
const NONE: [bool; 4] = [false; 4];

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb::new(r, g, b)
}

pub fn register(suite: &mut Suite) {
    suite.area("render", |suite| {
        suite.area("frame", |suite| {
            frame(suite);
            colors(suite);
            cursor(suite);
            synchronized(suite);
        });
        suite.area("glyphs", glyphs::register);
        suite.area("gpu", gpu::register);
        suite.area("crt", crt::register);
    });
}

fn frame(suite: &mut Suite) {
    suite.test("resize-displays-input-until-redraw", || {
        let mut f = F::new();
        f.feed("\x1b[4;1H\x1b]133;A\x07\x1b[32m$ \x1b[0m\x1b]133;B\x07pending");
        f.update();
        let prompt = f.frame.row(3)[..9].to_vec();
        for (columns, lines) in [(30, 8), (20, 8), (20, 4), (12, 4)] {
            f.t.resize(columns, lines);
            assert!(f.t.blank(0, f.t.y()));
            f.update();
            assert_eq!(f.frame.row(f.t.y())[..9], prompt);
            f.feed("\r\x1b[K");
            f.update();
            assert_eq!(f.frame.row(f.t.y())[..9], prompt);
        }
        f.feed("\r\x1b]133;A\x07> \x1b]133;B\x07ok");
        f.update();
        assert_eq!(f.frame.row(f.t.y())[0].text, Text::Char('>'));
        assert_eq!(f.frame.row(f.t.y())[4].text, Text::None);
    });

    suite.test("resize-displays-multiline-prompt-and-drops-stale-rows", || {
        let mut f = F::new();
        f.feed("out\r\n\x1b]133;A\x07first\r\n\x1b]133;P;k=s\x07$ \x1b]133;B\x07abc");
        f.update();
        f.t.resize(20, 5);
        f.update();
        assert_eq!(f.frame.row(1)[0].text, Text::Char('f'));
        assert_eq!(f.frame.row(2)[0].text, Text::Char('$'));
        f.feed("\rnew");
        f.update();
        assert_eq!(f.frame.row(1)[0].text, Text::None);
        assert_eq!(f.frame.row(2)[0].text, Text::Char('n'));
    });

    suite.test("resize-drops-prompt-on-command-start", || {
        let mut f = F::new();
        f.feed("\x1b]133;A\x07$ \x1b]133;B\x07");
        f.update();
        f.t.resize(20, 4);
        f.update();
        assert_eq!(f.frame.row(0)[0].text, Text::Char('$'));
        f.feed("\x1b]133;C\x07");
        f.update();
        assert_eq!(f.frame.row(0)[0].text, Text::None);
    });

    suite.test("resize-prompt-clips-wide-glyph-and-restores-it-on-growth", || {
        let mut f = F::new();
        f.feed("\x1b]133;A\x07abc界\x1b]133;B\x07");
        f.t.resize(4, 4);
        f.update();
        assert_eq!(f.frame.row(0)[3].text, Text::None);
        assert_eq!(f.frame.row(0)[3].width, 1);
        f.t.resize(10, 4);
        f.update();
        assert_eq!(f.frame.row(0)[3].text, Text::Char('界'));
        assert_eq!(f.frame.row(0)[3].width, 2);
        assert_eq!(f.frame.row(0)[4].width, 0);
    });

    suite.test("resize-prompt-follows-history-and-stays-out-of-scrollback", || {
        let mut f = F::new();
        f.feed("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n\x1b]133;A\x07$ \x1b]133;B\x07test");
        f.update();
        f.t.resize(20, 6);
        f.update();
        assert_eq!(f.frame.row(5)[0].text, Text::Char('$'));
        assert!(f.update().iter().all(|dirty| !dirty));
        f.t.term.scroll_viewport(-1);
        f.update();
        assert_eq!(f.frame.row(5)[0].text, Text::Char('6'));
        f.t.term.scroll_viewport_to_bottom();
        f.update();
        assert_eq!(f.frame.row(5)[0].text, Text::Char('$'));
        f.t.term.clear_buffer();
        f.update();
        assert_eq!(f.frame.row(5)[0].text, Text::None);
    });

    suite.test("resize-prompt-respects-last-and-off", || {
        for mode in ["last", "0"] {
            let mut f = F::new();
            f.feed(format!("\x1b]133;A;redraw={mode}\x07first\r\n\x1b]133;P;k=s\x07$ \x1b]133;B\x07"));
            f.t.resize(20, 5);
            f.update();
            assert_eq!(f.frame.row(0)[0].text, Text::Char('f'));
            assert_eq!(f.frame.row(1)[0].text, Text::Char('$'));
            assert_eq!(f.t.blank(0, 1), mode == "last");
            f.feed("\x1b[2J");
            f.update();
            assert!(f.texts().iter().all(|text| *text == Text::None));
        }
    });

    suite.test("resize-prompt-restores-rows-after-vertical-shrink", || {
        let mut f = F::new();
        f.feed("1\r\n2\r\n\x1b]133;A\x07first\r\n\x1b]133;P;k=s\x07$ \x1b]133;B\x07");
        f.t.resize(12, 1);
        f.update();
        assert_eq!(f.frame.row(0)[0].text, Text::Char('$'));
        f.t.resize(12, 4);
        f.update();
        assert_eq!(f.frame.row(2)[0].text, Text::Char('f'));
        assert_eq!(f.frame.row(3)[0].text, Text::Char('$'));
    });

    suite.test("first-update-builds-every-row", || {
        let mut f = F::new();
        assert_eq!(f.update(), ALL);
        assert_eq!((f.frame.lines(), f.frame.columns(), f.frame.cells().len()), (4, 12, 48));
        assert_eq!(f.update(), NONE);
    });

    suite.test("rebuilds-changed-rows", || {
        let mut f = F::new();
        f.update();
        f.feed("\x1b[3;1HX");
        assert_eq!(f.update(), [false, false, true, false]);
        assert_eq!(f.frame.cells()[24].text, Text::Char('X'));
        f.view.bold = false;
        assert_eq!(f.update(), ALL, "a style change rebuilds every row");
        assert_eq!(f.update(), NONE);
    });

    suite.test("wide-combining-and-concealed", || {
        let mut f = F::new();
        f.feed("界é\x1b[8msecret");
        f.update();
        let cells = f.frame.cells();
        assert_eq!((&cells[0].text, cells[0].width), (&Text::Char('界'), 2));
        assert_eq!((&cells[1].text, cells[1].width), (&Text::None, 0));
        assert_eq!(cells[2].text, Text::Char('é'));
        assert!(cells[3..9].iter().all(|cell| cell.text == Text::None && cell.style.is_empty()));
    });

    suite.test("blink-rebuilds-only-blinking-rows", || {
        let mut f = F::new();
        f.feed("steady\x1b[2;1H\x1b[5mblink\x1b[0m");
        f.update();
        f.view.blink_visible = false;
        assert_eq!(f.update(), [false, true, false, false]);
        assert_eq!(f.frame.cells()[0].text, Text::Char('s'));
        assert_eq!(f.frame.cells()[12].text, Text::None);
        f.view.blink_visible = true;
        assert_eq!(f.update(), [false, true, false, false]);
        assert_eq!(f.frame.cells()[12].text, Text::Char('b'));
    });

    suite.test("grapheme-mutation-rebuilds-row", || {
        let mut f = F::new();
        f.feed("\x1b[?2027h\x1b[2;1H♥");
        f.update();
        f.feed("\u{fe0f}");
        assert_eq!(f.update(), [false, true, false, false]);
        assert_eq!(f.frame.cells()[12].text, Text::Cluster("♥\u{fe0f}".into()));
        assert_eq!((f.frame.cells()[12].width, f.frame.cells()[13].width), (2, 0));
        assert_eq!(f.update(), NONE);
    });

    suite.test("incremental-matches-fresh", || {
        let mut f = F::new();
        for update in [
            "hello",
            "\x1b[2;1Hworld",
            "\x1b[1;2H\x1b[@X",
            "\x1b[2;3H\x1b[P",
            "\x1b[1;1H\x1b[2X",
            "\x1b[3;1H\x1b[31;44mred",
            "\x1b[0m\r\nnext\r\nscroll",
            "界é",
            "\x1b[2;3r\x1b[3;1H\n",
            "\x1b[r\x1b[2;1H\x1b[L",
            "\x1b[M",
            "\x1b[2J",
            "\x1b[Hreset",
        ] {
            f.feed(update);
            f.update();
            let mut fresh = Frame::default();
            fresh.update(&mut f.t.term, &f.view);
            assert_eq!(f.frame.cells(), fresh.cells(), "after {update:?}");
        }
    });

    suite.test("scrollback-rows", || {
        let mut f = F::new();
        for line in 0..10 {
            f.feed(format!("\r\nL{line}"));
        }
        f.update();
        f.scroll_to(2);
        assert_eq!(f.update(), ALL);
        assert_eq!(
            f.frame.row(0)[..2].iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
            [Text::Char('L'), Text::Char('1')]
        );
        f.feed("\r\nmore");
        assert_eq!(f.update(), NONE, "output below a scrolled viewport changes nothing shown");
        f.t.resize(12, 4);
        f.t.resize(10, 4);
        f.t.resize(12, 4);
        assert_eq!(f.update(), ALL, "a resize rebuilds scrollback rows");
    });

    suite.test("scrollback-rows-lose-double-width", || {
        let mut f = F::new();
        f.feed("\x1b#6wide");
        for _ in 0..4 {
            f.feed("\r\n");
        }
        f.scroll_to(0);
        f.update();
        f.feed("\x1b[?69h");
        assert!(f.update()[0], "the row lost its double width");
    });
}

fn colors(suite: &mut Suite) {
    suite.test("colors-and-decorations", || {
        let mut f = F::new();
        f.feed("\x1b[38;2;12;34;56;48;2;65;43;21;1;3;4;58;2;200;100;50mX");
        f.update();
        let cell = &f.frame.cells()[0];
        assert_eq!((cell.fg, cell.bg), (rgb(12, 34, 56), rgb(65, 43, 21)));
        assert_eq!(cell.style, Style::BOLD | Style::ITALIC);
        assert_eq!((cell.underline, cell.underline_color), (Underline::Single, rgb(200, 100, 50)));
        (f.view.bold, f.view.italic) = (false, false);
        f.update();
        assert!(f.frame.cells()[0].style.is_empty());
    });

    suite.test("underline-takes-text-color-by-default", || {
        let mut f = F::new();
        f.feed("\x1b[4:3;32mX");
        f.update();
        let cell = &f.frame.cells()[0];
        assert_eq!((cell.underline, cell.underline_color), (Underline::Curly, xterm_color(2)));
    });

    suite.test("bold-brightens-named-colors", || {
        let mut f = F::new();
        f.feed("\x1b[1;31mA\x1b[38;5;1mB\x1b[22;31mC");
        f.update();
        let fg: Vec<_> = f.frame.cells()[..3].iter().map(|cell| cell.fg).collect();
        assert_eq!(fg, [xterm_color(9), xterm_color(1), xterm_color(1)]);
    });

    suite.test("bold-default-takes-bold-color", || {
        let mut f = F::new();
        f.feed("\x1b[1mA\x1b]5;0;#102030\x07");
        f.update();
        assert_eq!(f.frame.cells()[0].fg, rgb(0x10, 0x20, 0x30));
    });

    suite.test("faint-mixes-with-background", || {
        let mut f = F::new();
        f.feed("\x1b[2;38;2;200;100;0;48;2;0;0;100;4mX");
        f.update();
        let cell = &f.frame.cells()[0];
        assert_eq!((cell.fg, cell.underline_color), (rgb(100, 50, 50), rgb(100, 50, 50)));
        assert!(cell.style.contains(Style::FAINT));
    });

    suite.test("bold-and-faint-give-both", || {
        let mut f = F::new();
        f.feed("\x1b[1;2;31mX");
        f.update();
        let cell = &f.frame.cells()[0];
        let bright = xterm_color(9);
        assert_eq!(cell.fg, rgb(bright.r / 2, bright.g / 2, bright.b / 2));
        assert_eq!(cell.style, Style::BOLD | Style::FAINT);
    });

    suite.test("inverse-and-reverse-video", || {
        let mut f = F::new();
        f.feed("\x1b[38;2;1;2;3;48;2;4;5;6mA\x1b[7mB");
        f.update();
        let pairs = |f: &F| f.frame.cells()[..2].iter().map(|cell| (cell.fg, cell.bg)).collect::<Vec<_>>();
        let (fg, bg) = (rgb(1, 2, 3), rgb(4, 5, 6));
        assert_eq!(pairs(&f), [(fg, bg), (bg, fg)]);
        f.feed("\x1b[?5h");
        assert_eq!(f.update(), ALL);
        assert_eq!(pairs(&f), [(bg, fg), (fg, bg)]);
    });

    suite.test("palette-change-rebuilds-every-row", || {
        let mut f = F::new();
        f.feed("\x1b[31mred");
        f.update();
        f.feed("\x1b]4;1;#123456\x07");
        assert_eq!(f.update(), ALL);
        assert_eq!(f.frame.cells()[0].fg, rgb(0x12, 0x34, 0x56));
    });

    suite.test("selection-and-search-overlap", || {
        let mut f = F::new();
        f.feed("\x1b[38;2;10;20;30;48;2;80;90;100mABC");
        let (start, end) = (f.t.point(0, 0), f.t.point(1, 0));
        f.t.term.start_selection(start, false);
        f.t.term.extend_selection(end, false);
        f.update();
        let (fg, bg) = (rgb(10, 20, 30), rgb(80, 90, 100));
        assert_eq!((f.frame.cells()[0].fg, f.frame.cells()[0].bg), (bg, fg));
        f.view.search = Some(SearchMatch { start: f.t.point(1, 0), end: f.t.point(2, 0) });
        assert_eq!(f.update(), [true, false, false, false]);
        assert_eq!(f.frame.cells()[1].fg, fg, "a selected match is not inverted twice");
        assert_eq!(f.frame.cells()[2].fg, bg);
    });

    suite.test("selection-colors", || {
        let mut f = F::new();
        f.feed("\x1b[38;2;10;20;30;48;2;80;90;100mAB\x1b]17;#aabbcc\x07");
        let point = f.t.point(0, 0);
        f.t.term.start_selection(point, false);
        f.update();
        let cell = &f.frame.cells()[0];
        assert_eq!((cell.fg, cell.bg), (rgb(80, 90, 100), rgb(0xaa, 0xbb, 0xcc)));
        f.feed("\x1b]19;#010203\x07");
        f.update();
        assert_eq!(f.frame.cells()[0].fg, rgb(1, 2, 3));
    });

    let none = format!("{}|", ".".repeat(12)).repeat(4);
    let all = format!("{}|", "#".repeat(12)).repeat(4);
    for (name, start, end, expected) in [
        ("starts-above", (8, 1), (3, 2), format!("####........|{}", &none[13..])),
        ("spans-viewport", (5, 0), (2, 7), all),
        ("inside", (2, 3), (4, 3), format!("{}..###.......|{}", &none[..13], &none[26..])),
        ("ends-above", (0, 0), (11, 1), none.clone()),
        ("starts-below", (0, 6), (11, 7), none.clone()),
    ] {
        suite.test(format!("search-match-across-viewport-top/{name}"), move || {
            let mut f = F::new();
            f.feed("\x1b[38;2;10;20;30;48;2;80;90;100m");
            for line in 0..10 {
                f.feed(if line == 0 { "abcdefghijkl" } else { "\r\nabcdefghijkl" });
            }
            f.scroll_to(2);
            let point = |(column, row): (usize, u64)| Point::new(row, column);
            f.view.search = Some(SearchMatch { start: point(start), end: point(end) });
            f.update();
            let mut actual = String::new();
            for y in 0..4 {
                for cell in f.frame.row(y) {
                    actual.push(if cell.fg == rgb(80, 90, 100) { '#' } else { '.' });
                }
                actual.push('|');
            }
            assert_eq!(actual, expected);
        });
    }
}

fn cursor(suite: &mut Suite) {
    suite.test("images-follow-the-viewport", || {
        let mut f = F::new();
        f.t.set_history(10);
        f.t.term.set_cell_pixels(8, 16);
        f.feed("\r\n");
        f.t.apc(format!("a=T,f=32,s=8,v=16,C=1,q=2;{}", base64(&[0xff; 8 * 16 * 4])));
        f.update();
        let lines = |f: &F| f.frame.images().iter().map(|image| image.line).collect::<Vec<_>>();
        assert_eq!(lines(&f), [1]);
        f.feed("\r\n\r\n\r\n");
        f.update();
        assert_eq!(lines(&f), [0]);
        f.feed("\r\n");
        f.update();
        assert_eq!(lines(&f), Vec::<i64>::new(), "an image above the viewport is left out");
        f.scroll_to(0);
        f.update();
        assert_eq!(lines(&f), [1]);
        assert_eq!(f.frame.images()[0].placement.image.width(), 8);
    });

    suite.test("cursor/wide-cell-and-visibility", || {
        let mut f = F::new();
        f.feed("界\x1b[1;2H");
        f.update();
        assert_eq!(f.frame.cursor(), Some(Cursor { x: 0, y: 0, width: 2 }));
        f.feed("\x1b[?25l");
        f.update();
        assert_eq!(f.frame.cursor(), None);
        f.feed("\x1b[?25h");
        f.view.cursor_visible = false;
        f.update();
        assert_eq!(f.frame.cursor(), None);
        f.view.cursor_visible = true;
        for _ in 0..10 {
            f.feed("\r\nline");
        }
        f.scroll_to(0);
        f.update();
        assert_eq!(f.frame.cursor(), None, "no cursor in a scrolled-back viewport");
    });
}

fn synchronized(suite: &mut Suite) {
    suite.test("synchronized-output-freezes-cells", || {
        let mut f = F::new();
        f.feed("ABC\r\nDEF");
        f.update();
        let frozen = f.texts();
        assert_eq!(f.frame.cursor(), Some(Cursor { x: 3, y: 1, width: 1 }));
        f.feed("\x1b[?2026h\x1b[HXYZ\x1b[2J\x1b[3;5HQ\x1b[?25l");
        assert_eq!(f.update(), NONE);
        assert_eq!(f.texts(), frozen);
        assert_eq!(f.frame.cursor(), Some(Cursor { x: 3, y: 1, width: 1 }));
        f.feed("\x1b[?25h\x1b[?2026l");
        assert_eq!(f.update(), ALL, "the held erase rewrote every row");
        assert_eq!(f.frame.cursor(), Some(Cursor { x: 5, y: 2, width: 1 }));

        let mut fresh = F::new();
        fresh.feed("ABC\r\nDEF\x1b[HXYZ\x1b[2J\x1b[3;5HQ");
        fresh.update();
        assert_eq!(f.texts(), fresh.texts());
    });

    for (name, before, during, added) in [
        ("tail", None, None, 3),
        ("scrolled-eviction", Some(5), None, 3),
        ("scrolled-eviction-past-viewport", Some(2), None, 6),
        ("scrolled-full-history-eviction", Some(3), None, 20),
        ("scroll-during", None, Some(2), 3),
        ("scroll-during-to-tail", Some(4), Some(100), 3),
        ("scroll-before-and-during", Some(6), Some(1), 3),
    ] {
        suite.test(format!("synchronized-output-viewport/{name}"), move || {
            let initial: String = (0..20).map(|i| format!("\r\nL{i}")).collect();
            let output: String = (0..added).map(|i| format!("\r\nN{i}")).collect();
            let (mut f, mut plain) = (F::new(), F::new());
            for f in [&mut f, &mut plain] {
                f.t.term.set_max_history(8);
                f.feed(&initial);
                if let Some(line) = before {
                    f.scroll_to(line);
                }
            }
            f.update();
            let frozen = f.texts();
            f.feed(format!("\x1b[?2026h{output}"));
            if let Some(line) = during {
                f.scroll_to(line);
            }
            f.update();
            assert_eq!(f.texts(), frozen);
            f.feed("\x1b[?2026l");
            f.update();

            plain.feed(&output);
            if let Some(line) = during {
                plain.scroll_to(line);
            }
            plain.update();
            assert_eq!(f.t.term.viewport_top(), plain.t.term.viewport_top());
            assert_eq!(f.t.term.is_viewport_at_bottom(), plain.t.term.is_viewport_at_bottom());
            assert_eq!(f.texts(), plain.texts());
        });
    }
}
