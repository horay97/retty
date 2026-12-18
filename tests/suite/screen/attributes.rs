use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Color, Event, Flags, Underline};
use retty_tests::term::{T, trim_lines};

pub fn register(suite: &mut Suite) {
    attributes(suite);
    colors(suite);
    links(suite);
    more_links(suite);
    link_edits(suite);
    suite.test("default-style-is-empty", || {
        let mut t = T::new(5, 5);
        t.print(&['A' as u32]);
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        let cell = t.at(0, 0);
        assert_eq!((cell.fg, cell.bg, cell.flags - Flags::WRITTEN), (Color::Default, Color::Default, Flags::empty()));
    });
    suite.test("bold-style", || {
        let mut t = T::new(5, 5);
        t.csi("1m");
        t.print(&['A' as u32]);
        assert_eq!(t.codepoint(0, 0), 'A' as u32);
        assert!(t.bold(0, 0));
    });
    suite.test("garbage-collect-overwritten", || {
        let mut t = T::new(5, 5);
        t.csi("1m");
        t.print(&['A' as u32]);
        t.set_cursor_pos(1, 1);
        t.csi("0m");
        t.print(&['B' as u32]);
        assert_eq!(t.codepoint(0, 0), 'B' as u32);
        assert!(!t.bold(0, 0));
    });
    suite.test("do-not-garbage-collect-old-styles-in-use", || {
        let mut t = T::new(5, 5);
        t.csi("1m");
        t.print(&['A' as u32]);
        t.csi("0m");
        t.print(&['B' as u32]);
        assert_eq!(t.codepoint(1, 0), 'B' as u32);
        assert!(!t.bold(1, 0));
        assert!(t.bold(0, 0));
    });
    suite.test("attributes", || {
        let mut t = T::new(80, 24);
        t.feed("\x1b[1mBold\x1b[0m");
        assert_eq!(t.plain_string(), trim_lines("Bold"));
        assert!(t.bold(0, 0));
    });
    suite.test("sgr-with-several-attributes-interns-one-style", || {
        let mut t = T::new(80, 24);
        t.feed("\x1b[31mA");
        t.feed("\x1b[0;1;3;4;38;2;10;20;30;48;5;200mBC");
        for x in [1, 2] {
            let cell = t.at(x, 0);
            assert!(cell.flags.contains(Flags::BOLD | Flags::ITALIC));
            assert_eq!(cell.flags.underline(), Underline::Single);
            assert_eq!((cell.fg, cell.bg), (Color::Rgb(10, 20, 30), Color::Indexed(200)));
        }
        let a = t.at(0, 0);
        assert!(!a.flags.contains(Flags::BOLD));
        assert_eq!(a.fg, Color::Named(1));
        t.feed("\x1b[1;0m");
        assert_eq!(t.query("\x1bP$qm\x1b\\"), "\x1bP1$r0m\x1b\\");
    });
    suite.test("sgr-parser", || {
        expect_sgr(vec![
            ("", "0"),
            ("0", "0"),
            ("38;2;40;44;52", "0;38:2::40:44:52"),
            ("48;2;40;44;52", "0;48:2::40:44:52"),
        ]);
        assert!(!sgr_after("38;2;44;52").contains("38:"));
        assert!(!sgr_after("48;2;44;52").contains("48:"));
    });
    suite.test("sgr-parser-multiple", || {
        expect_sgr([("0;38;2;40;44;52", "0;38:2::40:44:52")]);
    });
    suite.test("sgr-unsupported-with-colon", || {
        expect_sgr([("0:4;1", "0;1")]);
    });
    suite.test("sgr-unsupported-with-multiple-colon", || {
        expect_sgr([("0:4:2;1", "0;1")]);
    });
    suite.test("sgr-bold", || {
        expect_sgr([("1", "0;1"), ("1;22", "0")]);
    });
    suite.test("sgr-italic", || {
        expect_sgr([("3", "0;3"), ("3;23", "0")]);
    });
    suite.test("sgr-underline", || {
        expect_sgr([("4", "0;4"), ("4;24", "0")]);
    });
    suite.test("sgr-underline-styles", || {
        expect_sgr([
            ("4:2", "0;4:2"),
            ("4;4:0", "0"),
            ("4:1", "0;4"),
            ("4:3", "0;4:3"),
            ("4:4", "0;4:4"),
            ("4:5", "0;4:5"),
        ]);
    });
    suite.test("sgr-underline-style-with-more", || {
        expect_sgr([("4:2;1", "0;1;4:2")]);
    });
    suite.test("sgr-underline-style-with-too-many-colons", || {
        expect_sgr([("4:2:3;1", "0;1")]);
    });
    suite.test("sgr-blink", || {
        expect_sgr([("5", "0;5"), ("6", "0;5"), ("5;25", "0")]);
    });
    suite.test("sgr-inverse", || {
        expect_sgr([("7", "0;7"), ("7;27", "0")]);
    });
    suite.test("sgr-strikethrough", || {
        expect_sgr([("9", "0;9"), ("9;29", "0")]);
    });
    suite.test("sgr-8-color", || {
        expect_sgr([("31", "0;31"), ("43", "0;43"), ("90", "0;90"), ("103", "0;103"), ("31;43;90;103", "0;90;103")]);
    });
    suite.test("sgr-256-color", || {
        expect_sgr([("38;5;161;48;5;236", "0;38:5:161;48:5:236")]);
    });
    suite.test("sgr-256-color-underline", || {
        expect_sgr([("58;5;9", "0;58:5:9")]);
    });
    suite.test("sgr-24-bit-bg-color", || {
        expect_sgr([("48:2:1:2:3", "0;48:2::1:2:3")]);
    });
    suite.test("sgr-underline-color", || {
        expect_sgr([("58:2:1:2:3", "0;58:2::1:2:3"), ("58:2:0:1:2:3", "0;58:2::1:2:3")]);
    });
    suite.test("sgr-reset-underline-color", || {
        expect_sgr([("58:2::1:2:3;59", "0")]);
    });
    suite.test("sgr-invisible", || {
        expect_sgr([("8", "0;8"), ("8;28", "0")]);
    });
    suite.test("sgr-underline-bg-and-fg", || {
        expect_sgr([("4;38;2;255;247;219;48;2;242;93;147;4", "0;4;38:2::255:247:219;48:2::242:93:147")]);
    });
    suite.test("sgr-direct-color-fg-missing-color", || {
        assert!(sgr_after("38;5").starts_with('0'));
    });
    suite.test("sgr-direct-color-bg-missing-color", || {
        assert!(sgr_after("48;5").starts_with('0'));
    });
    suite.test("sgr-direct-fg-bg-underline-ignore-optional-color-space", || {
        expect_sgr([
            ("38:2:0:1:2:3", "0;38:2::1:2:3"),
            ("48:2:0:1:2:3", "0;48:2::1:2:3"),
            ("58:2:0:1:2:3", "0;58:2::1:2:3"),
            ("38;2;0;1;2;3", "0;3;38:2::0:1:2"),
            ("48;2;0;1;2;3", "0;3;48:2::0:1:2"),
            ("58;2;0;1;2;3", "0;3;58:2::0:1:2"),
        ]);
    });
    suite.test("sgr-color-component-above-255-is-ignored", || {
        expect_sgr([
            ("38;2;300;1;2", "0"),
            ("48:2::1:256:2", "0"),
            ("58;2;1;2;999;1", "0;1"),
            ("38;5;256", "0"),
            ("31;38;5;300", "0;31"),
            ("38;2;255;255;255", "0;38:2::255:255:255"),
        ]);
    });
    suite.test("sgr-empty-and-extra-sub-parameters", || {
        expect_sgr([("4::", "0"), ("38:5::", "0"), ("48;2;;;", "0;48:2::0:0:0"), ("38;5;", "0;38:5:0")]);
    });
    suite.test("sgr-direct-fg-colon-with-too-many-colons", || {
        expect_sgr([("38:2:0:1:2:3:4;1", "0;1")]);
    });
    suite.test("sgr-direct-fg-colon-with-colorspace-and-extra-param", || {
        expect_sgr([("38:2:0:1:2:3;1", "0;1;38:2::1:2:3")]);
    });
    suite.test("sgr-direct-fg-colon-no-colorspace-and-extra-param", || {
        expect_sgr([("38:2:1:2:3;1", "0;1;38:2::1:2:3")]);
    });
    suite.test("sgr-kakoune-input", || {
        expect_sgr([("0;4:3;38;2;175;175;215;58:2:0:190:80:70", "0;4:3;38:2::175:175:215;58:2::190:80:70")]);
    });
    suite.test("sgr-kakoune-input-issue-underline-fg-and-bg", || {
        expect_sgr([(
            "4:3;38;2;51;51;51;48;2;170;170;170;58;2;255;97;136",
            "0;4:3;38:2::51:51:51;48:2::170:170:170;58:2::255:97:136",
        )]);
    });
    suite.test("sgr-underline-colon-with-trailing-separator-and-short-slice", || {
        expect_sgr([("58:4:", "0")]);
    });
}

fn attributes(suite: &mut Suite) {
    let mut underlines: Vec<(String, String, Option<Underline>, bool)> = vec![
        ("plain".into(), "4".into(), Some(Underline::Single), false),
        ("colon-none".into(), "4;4:0".into(), Some(Underline::None), false),
    ];
    for style in 1..=5u16 {
        underlines.push((format!("colon-{style}"), format!("4:{style}"), Underline::from_sgr(style), false));
    }
    underlines.extend([
        ("double-21".into(), "21".into(), Some(Underline::Double), false),
        ("plain-after-curly".into(), "4:3;4".into(), Some(Underline::Single), false),
        ("reset-24".into(), "4:3;24".into(), Some(Underline::None), false),
        ("reset-0".into(), "4:3;0".into(), Some(Underline::None), false),
        ("then-bold".into(), "4:2;1".into(), Some(Underline::Double), true),
    ]);
    for style in [6, 9, 16, 255] {
        underlines.push((format!("unknown-{style}"), format!("4:{style}"), None, false));
    }
    for (name, sgr, style, bold) in underlines {
        suite.test(format!("underline-styles/{name}"), move || {
            let mut t = fixture();
            t.feed(format!("\x1b[{sgr}mX"));
            let flags = t.at(0, 0).flags;
            match style {
                Some(style) => assert_eq!(flags.underline(), style),
                None => assert_ne!(flags.underline(), Underline::None),
            }
            assert_eq!(flags.contains(Flags::BOLD), bold);
        });
    }

    let colors = [
        ("indexed-colon", "4;58:5:196", Some(Color::Indexed(196))),
        ("indexed-semicolon", "4;58;5;196", Some(Color::Indexed(196))),
        ("rgb-colon", "4;58:2::1:2:3", Some(Color::Rgb(1, 2, 3))),
        ("rgb-colon-colorspace", "4;58:2:0:1:2:3", Some(Color::Rgb(1, 2, 3))),
        ("rgb-semicolon", "4;58;2;1;2;3", Some(Color::Rgb(1, 2, 3))),
        ("reset-59", "4;58:2::1:2:3;59", None),
        ("reset-0", "4;58:5:9;0;4", None),
        ("kept-by-24", "4;58:5:9;24;4", Some(Color::Indexed(9))),
        ("then-foreground", "4;58:5:9;31", Some(Color::Indexed(9))),
    ];
    for (name, sgr, color) in colors {
        suite.test(format!("underline-colors/{name}"), move || {
            let mut t = fixture();
            t.feed(format!("\x1b[{sgr}mX"));
            let cell = t.at(0, 0);
            assert_eq!(t.term.extra(&cell).and_then(|extra| extra.underline_color), color);
        });
    }

    suite.test("osc-title-kinds", || {
        let mut t = fixture();
        let titles = |t: &mut T, bytes: &str| -> Vec<String> {
            t.feed(bytes);
            t.term
                .take_events()
                .into_iter()
                .filter_map(|event| match event {
                    Event::TitleChanged(title) => Some(title),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(titles(&mut t, "\x1b]0;zero\x07"), ["zero"]);
        assert!(titles(&mut t, "\x1b]1;icon\x07").is_empty());
        assert_eq!(titles(&mut t, "\x1b]2;two\x07"), ["two"]);
        assert!(titles(&mut t, "\x1b]2\x07").is_empty());
        assert_eq!(titles(&mut t, "\x1b]2;\x07"), [""]);
        assert!(t.contents().is_empty());
    });
}

fn colors(suite: &mut Suite) {
    for color in 0..=255u8 {
        for background in [false, true] {
            for colon in [false, true] {
                let name = format!(
                    "sgr-colors/{}-{}-{color}",
                    if background { "bg" } else { "fg" },
                    if colon { "colon" } else { "semi" }
                );
                suite.test(name, move || {
                    let mut t = fixture();
                    let separator = if colon { ':' } else { ';' };
                    t.feed(format!("\x1b[{}{separator}5{separator}{color}mX", if background { 48 } else { 38 }));
                    let cell = t.at(0, 0);
                    assert_eq!(if background { cell.bg } else { cell.fg }, Color::Indexed(color));
                });
            }
        }
    }

    for parameters in ["38;2;12;34;56", "38:2::12:34:56", "38:2:0:12:34:56"] {
        suite.test(format!("true-color/{parameters}"), move || {
            let mut t = fixture();
            t.feed(format!("\x1b[{parameters}mX"));
            assert_eq!(t.at(0, 0).fg, Color::Rgb(12, 34, 56));
        });
    }

    let cases = [
        ("bold", 1, 22, Flags::BOLD),
        ("faint", 2, 22, Flags::FAINT),
        ("italic", 3, 23, Flags::ITALIC),
        ("underline", 4, 24, Flags::UNDERLINE),
        ("blink", 5, 25, Flags::BLINK),
        ("reverse", 7, 27, Flags::INVERSE),
        ("conceal", 8, 28, Flags::INVISIBLE),
        ("strikeout", 9, 29, Flags::STRIKE),
        ("overline", 53, 55, Flags::OVERLINE),
    ];
    for (name, on, off, mask) in cases {
        suite.test(format!("sgr-attributes/{name}"), move || {
            let mut t = fixture();
            t.feed(format!("\x1b[{on}mA\x1b[{off}mB"));
            assert!(t.at(0, 0).flags.intersects(mask));
            assert!(!t.at(1, 0).flags.intersects(mask));
        });
    }

    suite.test("sgr-reset", || {
        let mut t = fixture();
        t.feed("\x1b[1;3;4;31;42mA\x1b[0mB");
        let b = t.at(1, 0);
        assert_eq!((b.fg, b.bg), (Color::Default, Color::Default));
        assert!(!b.flags.intersects(Flags::BOLD | Flags::ITALIC | Flags::UNDERLINE));
    });
}

fn links(suite: &mut Suite) {
    for width in [3, 5, 7, 13, 30] {
        suite.test(format!("reflow-keeps-hyperlinks/width-{width}"), move || {
            let mut t = T::new(10, 10);
            t.feed("\x1b]8;;https://a.example\x1b\\linklinklink\x1b]8;;\x1b\\-tail\r\n");
            let expected = format!("{}{}", "L".repeat(12), ".".repeat(5));
            for columns in [width, 10] {
                t.resize(columns, 10);
                assert_eq!(t.contents(), "linklinklink-tail");
                assert_eq!(t.history(), 0);
                let actual: String = (0..17)
                    .map(|i| match link_uri(&t, i % columns, i / columns).as_str() {
                        "https://a.example" => 'L',
                        "" => '.',
                        _ => '?',
                    })
                    .collect();
                assert_eq!(actual, expected);
            }
        });
    }

    suite.test("resize-does-not-revive-overwritten-links", || {
        let mut t = T::new(10, 4);
        t.feed("\x1b]8;;https://a.example\x1b\\link\x1b]8;;\x1b\\\r\x1b[2CXY");
        assert_eq!(link_map(&t, 1, 10), "LL........|");
        t.resize(6, 4);
        t.resize(10, 4);
        assert_eq!(link_map(&t, 1, 10), "LL........|");
    });

    suite.test("resize-keeps-history-links", || {
        let mut t = T::new(10, 3);
        t.feed("\x1b]8;;https://a.example\x1b\\abcdefgh\x1b]8;;\x1b\\\r\n1\r\n2\r\n3\r\n4");
        assert_eq!(t.history(), 2);
        t.resize(5, 3);
        assert!(link_map(&t, t.history() + 3, 5).starts_with("LLLLL|LLL..|"));
        t.resize(10, 3);
        assert!(link_map(&t, t.history() + 3, 10).starts_with("LLLLLLLL..|"));
    });

    for (name, below, rows) in [("to-three", "", 3), ("to-three-text-below", "\x1b[6;1Hzz", 3), ("to-one", "", 1)] {
        suite.test(format!("shrink-past-cursor-keeps-links/{name}"), move || {
            let mut t = T::new(10, 6);
            t.feed(format!("\x1b]8;;https://a.example\x1b\\word\x1b]8;;\x1b\\\x1b[4;1Hword{below}\x1b[1;5H"));
            t.resize(10, rows);
            assert_eq!(link_map(&t, 4, 10), "LLLL......|..........|..........|..........|");
        });
    }

    for history in [1, 2, 3, 4, 6] {
        for width in [3, 4, 5, 6, 7, 9] {
            suite.test(format!("resize-trimmed-history-keeps-link-text/history-{history}-width-{width}"), move || {
                let mut t = T::new(10, 3);
                t.set_history(history);
                t.feed("abcdefghij\x1b]8;;https://a.example\x1b\\LINK\x1b]8;;\x1b\\xyzuvwqrst\r\n1\r\n2\r\n3");
                for columns in [width, 10, width] {
                    t.resize(columns, 3);
                    let rows = t.history() + 3;
                    let map = link_map(&t, rows, columns);
                    let mut linked = String::new();
                    for row in 0..rows {
                        for column in 0..columns {
                            if map.as_bytes()[row * (columns + 1) + column] == b'L' {
                                linked.push_str(&t.text(t.absolute_cell(column, row)));
                            }
                        }
                    }
                    let text = t.contents().replace('\n', "");
                    let kept = ["LINK", "INK", "NK", "K"]
                        .into_iter()
                        .find(|part| text.contains(&format!("{part}xyz")))
                        .unwrap_or("");
                    assert_eq!(linked, kept);
                }
            });
        }
    }

    suite.test("resize-keeps-newest-links", || {
        let mut t = T::new(10, 3);
        t.set_history(10000);
        let mut data = String::new();
        for i in 0..4096 {
            data += &format!("\x1b]8;;https://x.example/{i}\x1b\\abcd\x1b]8;;\x1b\\\r\n");
        }
        t.feed(data);
        for columns in [2, 10] {
            t.resize(columns, 3);
            let cursor = t.history() + t.y();
            let newest = cursor - if columns == 2 { 2 } else { 1 };
            assert_eq!(link_uri(&t, 0, newest), "https://x.example/4095");
        }
    });
}

fn more_links(suite: &mut Suite) {
    let open = "\x1b]8;;https://a.example\x1b\\";
    let close = "\x1b]8;;\x1b\\";
    let cases: [(&str, String, usize, usize, &str); 4] = [
        ("last-row", format!("\x1b[14;1H{open}word{close}"), 2, 10, "..........|..........|LLLL......|"),
        (
            "text-below",
            format!("\x1b[12;1H{open}word{close}\x1b[14;1Hzz"),
            3,
            10,
            "..........|LLLL......|..........|..........|",
        ),
        ("wrapped", format!("\x1b[13;1H{open}abcdefghijkl{close}"), 2, 10, "..........|LLLLLLLLLL|LL........|"),
        ("narrowed", format!("\x1b[14;1H{open}word{close}"), 2, 8, "........|........|LLLL....|"),
    ];
    for (name, text, rows, columns, links) in cases {
        suite.test(format!("shrink-evicting-cursor-keeps-links/{name}"), move || {
            let mut t = T::new(10, 14);
            t.set_history(1);
            t.feed(format!("{text}\x1b[1;1Hx"));
            t.resize(columns, rows);
            assert_eq!(link_map(&t, t.history() + rows, columns), links);
        });
    }

    let open = "\x1b]8;;https://h.example\x1b\\";
    let cases: [(&str, String, usize, &str, &str); 5] = [
        ("wrapped", format!("ABC{open}"), 4, "", "....|LL..|....|"),
        ("wrapped-after-linked-text", format!("AB{open}C"), 4, "", "..L.|LL..|....|"),
        ("wrapped-scrolls", format!("\x1b[3;1HABC{open}"), 4, "", "....|....|....|LL..|"),
        ("in-place", format!("ABC{open}"), 6, "", "...LL.|......|......|"),
        ("closed-before-selector", format!("ABC{open}"), 6, close, "...LL.|......|......|"),
    ];
    for (name, before, columns, close_first, links) in cases {
        suite.test(format!("linked-emoji-widened-by-variation-selector/{name}"), move || {
            let mut t = T::new(columns, 3);
            t.feed(format!("\x1b[?2027h{before}❤{close_first}"));
            t.feed("\u{fe0f}\x1b]8;;\x1b\\");
            assert_eq!(link_map(&t, t.history() + 3, columns), links);
        });
    }

    let cases = [
        ("grapheme-wider", 7, "\u{fe0f}", "...LL..|"),
        ("grapheme-taller", 6, "\u{fe0f}", "...LL.|"),
        ("text-after-resize", 7, "xy", "...LLL.|"),
    ];
    for (name, columns, after, links) in cases {
        suite.test(format!("linked-emoji-widened-after-resize/{name}"), move || {
            let mut t = T::new(6, 3);
            t.feed(format!("\x1b[?2027hABC{open}❤"));
            t.resize(columns, if columns == 6 { 4 } else { 3 });
            t.feed(format!("{after}\x1b]8;;\x1b\\"));
            assert_eq!(link_map(&t, t.history() + 1, columns), links);
        });
    }

    for (name, cluster, links) in [("combining-mark", "e\u{301}", ".L..|"), ("wide-emoji-vs16", "😀\u{fe0f}", ".LL.|")]
    {
        suite.test(format!("linked-cluster-join-keeps-link/{name}"), move || {
            let mut t = T::new(4, 3);
            t.feed(format!("\x1b[?2027hA{open}{cluster}\x1b]8;;\x1b\\"));
            assert_eq!(link_map(&t, 1, 4), links);
        });
    }

    suite.test("resize-keeps-open-link", || {
        let mut t = T::new(10, 4);
        t.feed("\x1b]8;;https://a.example\x1b\\abc");
        t.resize(8, 4);
        t.feed("def\x1b]8;;\x1b\\ x");
        assert_eq!(link_map(&t, 1, 8), "LLLLLL..|");
    });

    let cases = [
        ("erase-display", "\x1b[2J", "LLLL......|..........|..........|..........|..........|"),
        ("erase-scrollback", "\x1b[3J", "..........|..........|LLLL......|"),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("erase-keeps-other-links/{name}"), move || {
            let mut t = T::new(10, 3);
            t.feed("\x1b]8;;https://a.example\x1b\\hist\x1b]8;;\x1b\\\r\n1\r\n2\r\n3\r\n\x1b]8;;https://b.example\x1b\\seen\x1b]8;;\x1b\\");
            assert_eq!(t.history(), 2);
            t.feed(command);
            assert_eq!(link_map(&t, t.history() + 3, 10), expected);
        });
    }

    let decsca = "\x1b]8;;https://p.example\x1b\\\x1b[1\"qkeep\x1b[0\"q\x1b]8;;\x1b\\";
    let iso = "\x1b]8;;https://p.example\x1b\\\x1bVkeep\x1bW\x1b]8;;\x1b\\";
    let half = "\x1b]8;;https://p.example\x1b\\\x1b[1\"qke\x1b[0\"qep\x1b]8;;\x1b\\";
    let cases = [
        ("decsed", decsca, "\x1b[?2J", "LLLL......|..........|..........|"),
        ("iso-ed", iso, "\x1b[2J", "LLLL......|..........|..........|"),
        ("decsed-half-protected", half, "\x1b[?2J", "LL........|..........|..........|"),
        ("unprotected-ed", decsca, "\x1b[2J", "..........|..........|..........|"),
    ];
    for (name, protected, erase, expected) in cases {
        suite.test(format!("protected-erase-keeps-links/{name}"), move || {
            let mut t = T::new(10, 3);
            t.feed(format!("{protected} \x1b]8;;https://u.example\x1b\\gone\x1b]8;;\x1b\\{erase}"));
            assert_eq!(link_map(&t, 3, 10), expected);
            if expected.starts_with('L') {
                assert_eq!(link_uri(&t, 0, 0), "https://p.example");
            }
            t.feed("\x1b[1;6Hgone");
            assert_eq!(link_map(&t, 3, 10), expected);
        });
    }

    let none = "..........|..........|..........|..........|..........|";
    let moved = "..........|..........|..........|LLLLL.....|..........|";
    let raised = "..........|LLLLL.....|..........|..........|..........|";
    let kept = "..........|..........|LLLLL.....|..........|..........|";
    let cases: [(&str, &str, String); 15] = [
        ("insert-line", "\x1b[2;1H\x1b[L", moved.into()),
        ("delete-line", "\x1b[2;1H\x1b[M", raised.into()),
        ("scroll-up-region", "\x1b[2;5r\x1b[S", raised.into()),
        ("scroll-down", "\x1b[T", moved.into()),
        ("reverse-index", "\x1b[1;1H\x1bM", moved.into()),
        ("insert-pushes-out", "\x1b[2;3r\x1b[2;1H\x1b[L", none.into()),
        ("delete-pulls-in", "\x1b[2;5r\x1b[2;1H\x1b[4M", none.into()),
        ("scroll-up-above-link", "\x1b[1;2r\x1b[S", format!("{moved}..........|")),
        ("margins-scroll-up", "\x1b[?69h\x1b[1;6s\x1b[2;5r\x1b[S", raised.into()),
        ("margins-scroll-down", "\x1b[?69h\x1b[1;6s\x1b[T", moved.into()),
        ("margins-insert-line", "\x1b[?69h\x1b[1;6s\x1b[2;1H\x1b[L", moved.into()),
        ("margins-delete-line", "\x1b[?69h\x1b[1;6s\x1b[2;1H\x1b[M", raised.into()),
        ("margins-push-out", "\x1b[?69h\x1b[1;6s\x1b[2;3r\x1b[2;1H\x1b[L", none.into()),
        (
            "margins-split-link",
            "\x1b[?69h\x1b[4;9s\x1b[S",
            "..........|...LL.....|LLL.......|..........|..........|".into(),
        ),
        ("margins-other-columns", "\x1b[?69h\x1b[7;10s\x1b[S", kept.into()),
    ];
    for (name, command, expected) in cases {
        suite.test(format!("scrolled-rows-keep-links/{name}"), move || {
            let mut t = T::new(10, 5);
            t.feed(format!("\x1b[2;1Hlabel\x1b[3;1H\x1b]8;;https://a.example\x1b\\label\x1b]8;;\x1b\\{command}"));
            assert_eq!(link_map(&t, t.history() + 5, 10), expected);
        });
    }
}

fn link_edits(suite: &mut Suite) {
    let cases = [
        ("insert-before", "\x1b[1G\x1b[2@", 4, true),
        ("delete-before", "\x1b[1G\x1b[2P", 0, true),
        ("soft-reset", "\x1b[!p", 2, true),
        ("delete-link-before-same-text", "\x1b[7Glink\x1b[3G\x1b[4P", 2, false),
        (
            "insert-before-after-later-link",
            "\r\n\x1b]8;;https://example.org\x1b\\x\x1b]8;;\x1b\\\x1b[1;1H\x1b[2@",
            4,
            true,
        ),
        ("overwrite-linked-text", "\x1b[3GX", 2, false),
        ("erase-linked-text", "\x1b[3G\x1b[4X", 2, false),
        ("overwrite-other-row", "\x1b[2;1HX", 2, true),
        ("overwrite-before-link", "\x1b[1GX", 2, true),
        ("overwrite-after-link", "\x1b[7GX", 5, true),
        ("rewrite-overwritten-text-plain", "\x1b[3GX\x1b[3Gl", 2, false),
        ("rewrite-erased-text-plain", "\x1b[3G\x1b[4X\x1b[3Glink", 2, false),
        ("redraw-same-link", "\x1b[3G\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\", 2, true),
        ("margin-insert-other-row", "\x1b[?69h\x1b[3;8s\x1b[2;4H\x1b[2@", 2, true),
        ("margin-insert-before", "\x1b[?69h\x1b[1;20s\x1b[1;1H\x1b[2@", 4, true),
        ("margin-delete-before", "\x1b[?69h\x1b[1;20s\x1b[1;1H\x1b[2P", 0, true),
        ("margin-insert-past-right", "\x1b[?69h\x1b[1;6s\x1b[1;1H\x1b[2@", 4, true),
        ("margin-scroll-other-rows", "\x1b[?69h\x1b[3;8s\x1b[2;5r\x1b[2;1H\x1b[S", 2, true),
    ];
    for (name, command, column, linked) in cases {
        suite.test(format!("hyperlink-editing/{name}"), move || {
            let mut t = fixture();
            t.feed(format!("..\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\tail{command}"));
            assert_eq!(link_uri(&t, column, 0), if linked { "https://example.com" } else { "" });
        });
    }

    suite.test("rectangle-scroll-keeps-row-text", || {
        let mut t = T::new(20, 6);
        t.feed("foo\r\nbar\r\n\x1b[?69h\x1b[10;15s\x1b[1;3r\x1b[S\x1b[T");
        for (row, text) in [(0, "foo"), (1, "bar"), (2, "")] {
            assert_eq!(t.row_text(row).trim_end(), text);
        }
    });

    let open = "\x1b]8;;https://example.com\x1b\\";
    let close = "\x1b]8;;\x1b\\";
    let cases: [(&str, String, &str); 8] = [
        ("dch/deleted-cell-same-text", format!("\x1b[2GA\x1b[1G{open}A\x1b[1G\x1b[P{close}"), "....................|"),
        ("dch/delete-after-span", format!("{open}link\x1b[10G\x1b[P\x1b[5Gmore{close}"), "LLLLLLLL............|"),
        (
            "margins/dch-deleted-cell-same-text",
            format!("\x1b[?69h\x1b[2GA\x1b[1G{open}A\x1b[1G\x1b[P{close}"),
            "....................|",
        ),
        ("margins/dch-before-span", format!("\x1b[?69hx{open}AB\x1b[1G\x1b[P{close}"), "LL..................|"),
        (
            "margins/dch-before-span-then-write",
            format!("\x1b[?69hx{open}AB\x1b[1G\x1b[P\x1b[3GCD{close}"),
            "LLLL................|",
        ),
        ("margins/ich-before-span", format!("\x1b[?69h{open}AB\x1b[1G\x1b[2@{close}"), "..LL................|"),
        (
            "margins/ich-pushes-span-past-right",
            format!("\x1b[?69h\x1b[1;3s{open}AB\x1b[1G\x1b[2@{close}"),
            "..L.................|",
        ),
        (
            "margins/dch-outside-span",
            format!("\x1b[?69h{open}AB\x1b[5G\x1b[P\x1b[3GCD{close}"),
            "LLLL................|",
        ),
    ];
    for (name, text, map) in cases {
        suite.test(format!("editing-on-open-link/{name}"), move || {
            let mut t = fixture();
            t.feed(&text);
            assert_eq!(link_map(&t, 1, 20), map);
        });
    }

    suite.test("soft-reset-keeps-open-link", || {
        let mut t = fixture();
        t.feed("\x1b]8;;https://example.com\x1b\\li\x1b[!pnk\x1b]8;;\x1b\\ tail");
        assert_eq!(link_map(&t, 1, 20), "LLLL................|");
    });

    suite.test("hyperlink-history-eviction", || {
        let mut t = T::new(8, 2);
        t.set_history(8);
        let (mut shifted, mut evicted) = (false, false);
        for i in 0..32 {
            if i > 0 {
                t.feed("\r\n");
            }
            if i == 6 {
                t.feed("\x1b]8;;https://example.com\x1b\\");
            }
            t.feed(i.to_string());
            if i == 6 {
                t.feed("\x1b]8;;\x1b\\");
            }
            if i < 6 {
                continue;
            }
            let first: usize = t.row_text(0).trim().parse().unwrap();
            for row in 0..t.history() + t.lines() {
                assert_eq!(link_uri(&t, 0, row), if row + first == 6 { "https://example.com" } else { "" });
            }
            shifted |= first > 0 && first <= 6;
            if first > 6 {
                evicted = true;
                break;
            }
        }
        assert!(shifted && evicted);
    });
}
