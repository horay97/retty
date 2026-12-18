use proptest::collection::vec;
use proptest::prelude::*;
use retty_tests::trace::{Event, Trace};
use retty_vt::{MAX_PARAMS, MAX_SUBPARAMS, MAX_VALUE, StringKind, Terminator};

use crate::fixtures::*;
use crate::support::Suite;
use retty_terminal::{Color, Flags, Underline};
use retty_tests::term::T;

fn print(text: &str) -> Event {
    Event::Print(text.to_owned())
}

fn csi(seq: &[u8]) -> Event {
    let events = Trace::of([b"\x1b[".as_slice(), seq].concat());
    assert_eq!(events.len(), 1, "{events:?}");
    events.into_iter().next().unwrap()
}

pub fn register(suite: &mut Suite) {
    suite.area("vt", |suite| {
        utf8(suite);
        ascii(suite);
        chunking(suite);
        csi_sequences(suite);
        strings(suite);
        recovery(suite);
        controls(suite);
        vt52(suite);
    });
}

fn utf8(suite: &mut Suite) {
    suite.test("raw-c1-control-ends-a-pm-string", || {
        let mut t = T::new(10, 2);
        t.feed(b"\x1b^ab\x97c");
        assert_eq!(t.plain_string(), "c");
    });
    suite.test("utf8/every-code-point-whole-and-split", || {
        let samples = (0xa0..=0x7ff).chain([
            0x800, 0xfff, 0x1000, 0x200d, 0x20ac, 0xd7ff, 0xe000, 0xffff, 0x10000, 0x1f600, 0x3ffff, 0x40000, 0xfffff,
            0x10_0000, 0x10_ffff,
        ]);
        for point in samples {
            let c = char::from_u32(point).unwrap();
            let encoded = c.to_string();
            let expected = vec![print(&encoded)];
            assert_eq!(Trace::of(&encoded), expected, "U+{point:04X} whole");
            let cuts: Vec<usize> = (1..encoded.len()).collect();
            assert_eq!(Trace::split(encoded.as_bytes(), &cuts), expected, "U+{point:04X} split");
        }
    });

    let invalid: Vec<(String, Vec<u8>, usize)> = (0x80..=0xffu8)
        .filter(|b| !(0xc2..=0xf4).contains(b))
        .map(|b| (format!("illegal-lead-{b:02x}"), vec![b], 1))
        .chain([
            ("overlong-2".into(), vec![0xc0, 0x80], 2),
            ("overlong-3".into(), vec![0xe0, 0x80, 0x80], 3),
            ("overlong-4".into(), vec![0xf0, 0x80, 0x80, 0x80], 4),
            ("surrogate".into(), vec![0xed, 0xa0, 0x80], 3),
            ("above-unicode".into(), vec![0xf4, 0x90, 0x80, 0x80], 4),
            ("truncated-2".into(), vec![0xc2], 1),
            ("truncated-3".into(), vec![0xe2, 0x82], 1),
            ("truncated-4".into(), vec![0xf0, 0x9f, 0x98], 1),
            ("truncated-before-escape".into(), vec![0xf0, 0x9f, 0x58, 0x1b, 0xe2, 0x82, 0xac], 1),
        ])
        .collect();
    for (name, bytes, replacements) in invalid {
        suite.test(format!("utf8/invalid/{name}"), move || {
            let mut input = bytes.clone();
            input.push(b'X');
            let events = Trace::of(&input);
            let text: String = events
                .iter()
                .filter_map(|event| if let Event::Print(text) = event { Some(text.as_str()) } else { None })
                .collect();
            assert_eq!(text.matches('\u{fffd}').count(), replacements, "{events:?}");
            assert!(text.ends_with('X'), "{events:?}");
        });
    }
}

fn ascii(suite: &mut Suite) {
    for length in [0, 1, 2, 7, 8, 9, 15, 16, 17, 63, 64, 65, 4095, 4096, 4097, 65535, 65536] {
        suite.test(format!("ascii/run-{length}"), move || {
            let text = "a".repeat(length);
            let expected = if length == 0 { vec![] } else { vec![print(&text)] };
            assert_eq!(Trace::of(&text), expected);
        });
    }
    suite.test("ascii/every-printable", || {
        let text: String = (0x20u8..0x7f).map(char::from).collect();
        assert_eq!(Trace::of(&text), vec![print(&text)]);
    });
}

fn chunking(suite: &mut Suite) {
    let sequences: Vec<Vec<u8>> = [
        b"hello\r\nworld".to_vec(),
        b"\x1b[1;2H".to_vec(),
        b"\x1b[38:2::10:20:30mX".to_vec(),
        b"\x1b[?1049hALT\x1b[?1049l".to_vec(),
        b"\x1b]2;title\x07X".to_vec(),
        b"\x1b]2;title\x1b\\X".to_vec(),
        b"\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\".to_vec(),
        b"\x1bP1;2$qpayload\x1b\\X".to_vec(),
        b"\x1b_Ga=q,i=1;YWJj\x1b\\X".to_vec(),
        b"\x1b]52;c;YQ==\x07".to_vec(),
        b"\x1b[12\x18X".to_vec(),
        b"\x1b]2;cancel\x18X".to_vec(),
        b"\x1bPqcancel\x1aX".to_vec(),
        b"\x1b_Gcancel\x18X".to_vec(),
        b"\x1b[9999999999999999999999999999999mX".to_vec(),
        [b"\x1b[".as_slice(), &b"1;".repeat(40), b"m"].concat(),
        [b"\x1b[38:".as_slice(), &b"1:".repeat(20), b"mX"].concat(),
        b"\x1b[1?2mX".to_vec(),
        b"\x1b[1  $mX".to_vec(),
        "界é🙂".as_bytes().to_vec(),
        vec![0xf0, 0x9f, 0x58, 0x1b, 0xe2, 0x82, 0xac],
        b"\x1b]2;unfinished".to_vec(),
        "\x1b]2;tïtle 🙂\x07\x1bP+q544e\x1b\\\x1b_Gé\x1b\\".as_bytes().to_vec(),
    ]
    .into();
    suite.test("chunking/every-split-point", move || {
        for bytes in &sequences {
            let whole = Trace::of(bytes);
            for cut in 0..=bytes.len() {
                assert_eq!(Trace::split(bytes, &[cut]), whole, "{bytes:?} split at {cut}");
            }
            let single: Vec<usize> = (1..bytes.len()).collect();
            assert_eq!(Trace::split(bytes, &single), whole, "{bytes:?} byte by byte");
        }
    });

    let input = || (vec(any::<u8>(), 0..512), vec(any::<usize>(), 0..16));
    suite.property("chunking/arbitrary-splits", 2048, input, |(bytes, mut cuts)| {
        cuts.iter_mut().for_each(|cut| *cut %= bytes.len() + 1);
        cuts.sort_unstable();
        prop_assert_eq!(Trace::split(&bytes, &cuts), Trace::of(&bytes));
        Ok(())
    });

    let escapes = || {
        let parts = prop_oneof![
            Just(b"\x1b".to_vec()),
            Just(b"\x1b[".to_vec()),
            Just(b"\x1b]".to_vec()),
            Just(b"\x1bP".to_vec()),
            Just(b"\x1b_".to_vec()),
            Just(b"\x1b\\".to_vec()),
            Just(b"\x07".to_vec()),
            Just(b"\x18".to_vec()),
            Just("é🙂".as_bytes().to_vec()),
            vec(0x20u8..0x80, 0..8),
            vec(any::<u8>(), 0..4),
        ];
        (vec(parts, 0..64).prop_map(|parts| parts.concat()), vec(any::<usize>(), 0..16))
    };
    suite.property("chunking/escape-heavy-splits", 2048, escapes, |(bytes, mut cuts)| {
        cuts.iter_mut().for_each(|cut| *cut %= bytes.len() + 1);
        cuts.sort_unstable();
        prop_assert_eq!(Trace::split(&bytes, &cuts), Trace::of(&bytes));
        Ok(())
    });
}

fn csi_sequences(suite: &mut Suite) {
    suite.test("csi/every-final-and-prefix", || {
        for final_byte in 0x40u8..=0x7e {
            for prefix in [None, Some(b'?'), Some(b'>'), Some(b'<'), Some(b'=')] {
                let mut seq = prefix.map(|p| vec![p]).unwrap_or_default();
                seq.extend_from_slice(b"12;34");
                seq.push(final_byte);
                let Event::Csi { prefix: got, params, final_byte: got_final, .. } = csi(&seq) else {
                    panic!("expected CSI for {seq:?}");
                };
                assert_eq!((got, got_final, params), (prefix, final_byte, vec![vec![12], vec![34]]));
            }
        }
    });

    suite.test("csi/defaults", || {
        let Event::Csi { params, given, .. } = csi(b"H") else { panic!() };
        assert_eq!((params, given), (vec![vec![0]], false));
        let Event::Csi { params, given, .. } = csi(b";5H") else { panic!() };
        assert_eq!((params, given), (vec![vec![0], vec![5]], true));
        let Event::Csi { params, .. } = csi(b"1;;3H") else { panic!() };
        assert_eq!(params, vec![vec![1], vec![0], vec![3]]);
    });

    suite.test("csi/subparameters", || {
        let Event::Csi { params, .. } = csi(b"38:2::10:20:30;4:3m") else { panic!() };
        assert_eq!(params, vec![vec![38, 2, 0, 10, 20, 30], vec![4, 3]]);
    });

    suite.test("csi/intermediate", || {
        let Event::Csi { intermediate, final_byte, .. } = csi(b"2 q") else { panic!() };
        assert_eq!((intermediate, final_byte), (Some(b' '), b'q'));
        let Event::Csi { prefix, intermediate, .. } = csi(b"?25$p") else { panic!() };
        assert_eq!((prefix, intermediate), (Some(b'?'), Some(b'$')));
    });

    for (name, input) in [
        ("prefix-after-param", b"\x1b[1?2mX".as_slice()),
        ("param-after-intermediate", b"\x1b[ 1mX"),
        ("two-intermediates", b"\x1b[1  $mX"),
        ("two-esc-intermediates", b"\x1b((BX"),
    ] {
        suite.test(format!("csi/ignored/{name}"), move || {
            assert_eq!(Trace::of(input), vec![print("X")]);
        });
    }

    for count in [1usize, 2, 15, 16, 17, 31, 32, 33, 64, 256] {
        for sub in [false, true] {
            let kind = if sub { "sub" } else { "param" };
            suite.test(format!("csi/limits/{kind}-{count}"), move || {
                let separator = if sub { ":1" } else { ";1" };
                let input = format!("\x1b[1{}mX", separator.repeat(count - 1));
                let events = Trace::of(input);
                let limit = if sub { MAX_SUBPARAMS } else { MAX_PARAMS };
                if count > limit {
                    assert_eq!(events, vec![print("X")]);
                } else {
                    let Event::Csi { params, .. } = &events[0] else { panic!("{events:?}") };
                    let len = if sub { params[0].len() } else { params.len() };
                    assert_eq!(len, count);
                }
            });
        }
    }

    suite.test("csi/saturation", || {
        let Event::Csi { params, first_wide, .. } = csi(b"999999999999999999999:999999999999999999999m") else {
            panic!()
        };
        assert_eq!(params, vec![vec![MAX_VALUE, MAX_VALUE]]);
        assert_eq!(first_wide, 1 << 32);
        let Event::Csi { first_wide, .. } = csi(b"4294967295S") else { panic!() };
        assert_eq!(first_wide, 4_294_967_295);
    });

    suite.test("csi/controls-execute-inside", || {
        assert_eq!(
            Trace::of("\x1b[1\r;2\x08H"),
            vec![
                Event::Execute(b'\r'),
                Event::Execute(8),
                Event::Csi {
                    prefix: None,
                    intermediate: None,
                    params: vec![vec![1], vec![2]],
                    given: true,
                    first_wide: 1,
                    final_byte: b'H',
                },
            ]
        );
    });

    suite.test("csi/cancelled-by-can-and-sub", || {
        assert_eq!(Trace::of("\x1b[12\x18X"), vec![Event::Execute(0x18), print("X")]);
        assert_eq!(Trace::of("\x1b[12\x1aX"), vec![Event::Execute(0x1a), print("X")]);
    });

    suite.test("esc/dispatch", || {
        assert_eq!(Trace::of("\x1b7"), vec![Event::Esc { intermediate: None, final_byte: b'7' }]);
        assert_eq!(Trace::of("\x1b(0"), vec![Event::Esc { intermediate: Some(b'('), final_byte: b'0' }]);
        assert_eq!(Trace::of("\x1b#8"), vec![Event::Esc { intermediate: Some(b'#'), final_byte: b'8' }]);
    });

    suite.test("dcs/hook-put-unhook", || {
        assert_eq!(
            Trace::of("\x1bP1;2$qpayload\x1b\\X"),
            vec![
                Event::DcsHook {
                    prefix: None,
                    intermediate: Some(b'$'),
                    params: vec![vec![1], vec![2]],
                    final_byte: b'q'
                },
                Event::DcsPut("payload".into()),
                Event::DcsUnhook,
                Event::Esc { intermediate: None, final_byte: b'\\' },
                print("X"),
            ]
        );
    });

    suite.test("dcs/ignored-sequences-are-not-hooked", || {
        assert_eq!(
            Trace::of("\x1bP1?2qdata\x1b\\X"),
            vec![Event::Esc { intermediate: None, final_byte: b'\\' }, print("X")]
        );
        let overflow = format!("\x1bP{}qdata\x1b\\X", "1;".repeat(40));
        assert_eq!(Trace::of(overflow), vec![Event::Esc { intermediate: None, final_byte: b'\\' }, print("X")]);
    });
}

fn strings(suite: &mut Suite) {
    for (name, ending, terminator) in [("bel", "\x07", Terminator::Bel), ("st", "\x1b\\", Terminator::St)] {
        suite.test(format!("osc/terminated-by-{name}"), move || {
            let events = Trace::of(format!("\x1b]2;hi{ending}"));
            assert_eq!(events[..3], [Event::OscStart, Event::OscPut("2;hi".into()), Event::OscEnd(terminator)]);
        });
    }

    suite.test("osc/utf8-payload", || {
        assert_eq!(
            Trace::of("\x1b]2;tïtle 🙂\x07"),
            vec![Event::OscStart, Event::OscPut("2;tïtle 🙂".into()), Event::OscEnd(Terminator::Bel)]
        );
    });

    suite.test("osc/controls-dropped-del-kept", || {
        assert_eq!(
            Trace::of("\x1b]2;a\x01b\x7fc\x07"),
            vec![Event::OscStart, Event::OscPut("2;ab\x7fc".into()), Event::OscEnd(Terminator::Bel)]
        );
    });

    suite.test("osc/escape-without-backslash-abandons-it", || {
        assert_eq!(
            Trace::of("\x1b]2;title\x1b[AX"),
            vec![
                Event::OscStart,
                Event::OscPut("2;title".into()),
                Event::Csi {
                    prefix: None,
                    intermediate: None,
                    params: vec![vec![0]],
                    given: false,
                    first_wide: 0,
                    final_byte: b'A'
                },
                print("X"),
            ]
        );
    });

    for (start, cancel) in [("\x1b]2;abc", 0x18u8), ("\x1bPqabc", 0x1a), ("\x1b_Gabc", 0x18)] {
        suite.test(format!("strings/cancel-{:02x}-{}", cancel, start.as_bytes()[1] as char), move || {
            let mut input = start.as_bytes().to_vec();
            input.extend([cancel, b'X']);
            let events = Trace::of(input);
            assert!(events.contains(&Event::Cancel), "{events:?}");
            assert_eq!(events.last(), Some(&print("X")));
        });
    }

    suite.test("strings/apc-pm-sos", || {
        for (introducer, kind) in [('_', StringKind::Apc), ('^', StringKind::Pm), ('X', StringKind::Sos)] {
            assert_eq!(
                Trace::of(format!("\x1b{introducer}Ga=q\x07é\x1b\\")),
                vec![
                    Event::StringStart(kind),
                    Event::StringPut("Ga=q\x07é".into()),
                    Event::StringEnd,
                    Event::Esc { intermediate: None, final_byte: b'\\' },
                ]
            );
        }
    });

    suite.test("dcs/passthrough-keeps-controls", || {
        assert_eq!(
            Trace::of("\x1bPq#0;2;0;0;0\r-é\x7f\x1b\\"),
            vec![
                Event::DcsHook { prefix: None, intermediate: None, params: vec![vec![0]], final_byte: b'q' },
                Event::DcsPut("#0;2;0;0;0\r-é".into()),
                Event::DcsUnhook,
                Event::Esc { intermediate: None, final_byte: b'\\' },
            ]
        );
    });
}

fn controls(suite: &mut Suite) {
    suite.test("ground/c0-execute", || {
        for byte in (0u8..0x20).filter(|b| *b != 0x1b) {
            assert_eq!(Trace::of([byte]), vec![Event::Execute(byte)], "{byte:#04x}");
        }
    });

    suite.test("ground/del-and-c1-ignored", || {
        assert_eq!(Trace::of("a\x7fb\u{85}c\u{9b}d"), vec![print("abcd")]);
    });

    suite.test("ground/c1-ignored-inside-sequences", || {
        assert_eq!(
            Trace::of("\x1b[1\u{9b};2H"),
            vec![Event::Csi {
                prefix: None,
                intermediate: None,
                params: vec![vec![1], vec![2]],
                given: true,
                first_wide: 1,
                final_byte: b'H'
            }]
        );
    });
    suite.test("simd-print-invalid-utf-8", || {
        let mut t = T::new(10, 3);
        t.feed(b"\xff");
        assert_eq!(t.codepoint(0, 0), 0xFFFD);
    });
    suite.test("simd-complete-incomplete-utf-8", || {
        let mut t = T::new(10, 3);
        t.feed(b"\xe0");
        assert!(t.blank(0, 0));
        assert_eq!(t.x(), 0);
        t.feed(b"\xa0");
        assert!(t.blank(0, 0));
        assert_eq!(t.x(), 0);
        t.feed(b"\x80");
        assert_eq!(t.codepoint(0, 0), 0x800);
    });
    suite.test("ground-state-c0-controls-are-executed-not-printed", || {
        let run = "A".repeat(32);
        for c in (0..0x20u8).filter(|&c| c != 0x1b) {
            let control = (c as char).to_string();
            for (input, allowed) in [
                (format!("A{control}B"), "AB"),
                (format!("AB{control}CD"), "ABCD"),
                (format!("{run}{control}{run}"), "A"),
            ] {
                let mut t = T::new(80, 5);
                t.feed(&input);
                let text = visible_text(&t);
                let printed = text.chars().any(|ch| !ch.is_whitespace() && ch != '\0' && !allowed.contains(ch));
                let last = allowed.chars().next_back().expect("not empty");
                assert!(!printed && text.contains(last), "control {c:x} in {input:?}: {}", text.trim());
            }
        }
    });
    suite.test("ground-state-utf-8-decoded-c1-controls-are-ignored", || {
        let run = "A".repeat(32);
        for c in 0x80..0xa0u8 {
            let control = [0xc2, c];
            for (input, expected) in [
                ([b"A".as_slice(), &control, b"B"].concat(), "AB".to_owned()),
                ([b"AB".as_slice(), &control, b"CD"].concat(), "ABCD".to_owned()),
                ([run.as_bytes(), &control, run.as_bytes()].concat(), "A".repeat(64)),
            ] {
                let mut t = T::new(80, 5);
                t.feed(&input);
                assert_eq!(t.plain_string(), expected, "{input:x?}");
            }
        }
        for (input, point) in [(b"\xc2\xa0".as_slice(), 0xa0), (b"\xc3\x9c", 0xdc), (b"\x9b", 0xfffd)] {
            let mut t = T::new(80, 5);
            t.feed(input);
            assert_eq!((t.codepoint(0, 0), t.x()), (point, 1));
        }
    });
    suite.test("osc-bulk-path-matches-per-byte-path", || {
        let long_clipboard = format!("\x1b]52;c;{}\x1b\\", "y".repeat(3000));
        let long_title = format!("\x1b]0;{}\x07", "x".repeat(3000));
        let cases: [&[u8]; 13] = [
            b"\x1b]52;c;aGVsbG8=\x1b\\",
            b"\x1b]52;c;aGVsbG8=\x07",
            b"\x1b]52;;aGVsbG8=\x07",
            b"\x1b]52;c;aGVs\x01bG8=\x07",
            b"\x1b]52;c;aGVsbG8=\x18",
            b"\x1b]52;c;aGVsbG8=\x1a",
            b"\x1b]0;ab\x9ccd\x07",
            b"\x1b]0;a title\x07x",
            b"\x1b]2;another title\x1b\\\x1b]0;t2\x07",
            b"\x1b]5522;type=write;aGVsbG8=\x1b\\",
            b"\x1b]999;junk\x07",
            long_clipboard.as_bytes(),
            long_title.as_bytes(),
        ];
        for input in cases {
            expect_chunking_independent(input, &every_split(input), 20, 4);
        }
    });
    suite.test("printable-ascii-with-c0-controls-matches-per-byte-path", || {
        let mut input: Vec<u8> = (0..4096 * 2 + 64).map(|i| 0x20 + (i % 0x60) as u8).collect();
        let len = input.len();
        let controls: [(usize, &[u8]); 15] = [
            (0, b"\x07"),
            (1, b"\x08"),
            (15, b"\t"),
            (16, b"\r\n"),
            (31, b"\n"),
            (33, b"\r"),
            (63, b"\x07"),
            (64, b"\x08"),
            (100, b"\r\x1b[m"),
            (200, b"\n\xc3\xa9"),
            (4094, b"\r\n"),
            (4096, b"\t"),
            (4097, b"\n"),
            (4096 * 2 - 1, b"\r"),
            (len - 1, b"\n"),
        ];
        for (offset, bytes) in controls {
            input.splice(offset..offset + bytes.len(), bytes.iter().copied());
        }
        let mut splits = vec![len];
        for (offset, _) in controls {
            splits.extend((0..3).map(|d| (offset + d).saturating_sub(1).min(len)));
        }
        expect_chunking_independent(&input, &splits, 80, 24);
    });
    suite.test("too-many-csi-params", || {
        let mut t = T::new(20, 2);
        t.csi("1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1;1C");
        assert_eq!(t.x(), 0);
    });
    suite.test("csi-param-too-long", || {
        let mut t = T::new(20, 2);
        t.csi(format!("{}C", "1".repeat(255)));
        t.print(&['x' as u32]);
        assert_eq!(t.y(), 0);
    });
    suite.test("sgr-with-17-parameters-for-underline-color", || {
        let mut t = T::new(10, 2);
        t.csi("4:3;38;2;51;51;51;48;2;170;170;170;58;2;255;97;136;0m");
        assert_eq!(t.query("\x1bP$qm\x1b\\"), "\x1bP1$r0m\x1b\\");
    });
    suite.test("csi-w-with-intermediate-but-no-params", || {
        let mut t = T::new(80, 24);
        t.set_history(1);
        t.feed("\x1b[?W");
    });
    suite.test("esc-codes", || {
        let mut s = K::new();
        s.feed("12\x1bDa");
        s.expect_line(0, "12");
        s.expect_line(1, "  a");
        s.feed("\x1bc123");
        s.expect_line(0, "123");
    });
    suite.test("csi-codes", || {
        let mut s = K::new();
        s.feed("abcde");
        s.cursor_back(5);
        s.feed("x\x1b[2@y");
        s.expect_line(0, "xy bc");
        s.feed("\x1b[H");
        s.expect_pos(0, 0);
        s.feed("\x1b[00000000003;0000000000000002H");
        s.expect_pos(1, 2);
        s.reset();
        let styled = Flags::BOLD | Flags::ITALIC | Flags::INVERSE | Flags::STRIKE | Flags::FAINT;
        s.feed("\x1b[1;2;3;4;7;9;34;44mX");
        let cell = s.at(0, 0);
        assert!(cell.flags.contains(styled));
        assert_eq!(cell.flags.underline(), Underline::Single);
        assert_eq!((cell.fg, cell.bg), (Color::Named(4), Color::Named(4)));
        s.feed("\x1b[38;5;1;48;5;7mX");
        let cell = s.at(1, 0);
        assert_eq!((cell.fg, cell.bg), (Color::Indexed(1), Color::Indexed(7)));
        s.feed("\x1b[38;2;1;2;3;48;2;7;8;9mX");
        let cell = s.at(2, 0);
        assert_eq!((cell.fg, cell.bg), (Color::Rgb(1, 2, 3), Color::Rgb(7, 8, 9)));
        s.reset();
        s.feed("\x1b[1;2;3;4:5;7;9;34;44mX");
        let cell = s.at(0, 0);
        assert!(cell.flags.contains(styled));
        assert_eq!(cell.flags.underline(), Underline::Dashed);
        s.reset();
        assert_eq!(s.query("\x1b[5n"), "\x1b[0n");
        assert_eq!(s.query("\x1b[6n"), "\x1b[1;1R");
        s.feed("12345");
        assert_eq!(s.query("\x1b[6n"), "\x1b[1;5R");
        s.feed("\x1b[?1h");
        assert_eq!(s.query("\x1b[?1$p"), "\x1b[?1;1$y");
        s.feed("\x1b[?1l");
        assert_eq!(s.query("\x1b[?1$p"), "\x1b[?1;2$y");
        s.feed("\x1b[2;4r");
        assert_eq!(s.query("\x1b[14t\x1b[14;2t"), "\x1b[4;100;50t\x1b[4;100;50t");
        assert_eq!(decrqss(&mut s, "r"), "2;4r");
        s.feed("\x1b[r");
        assert_eq!(decrqss(&mut s, "r"), "1;5r");
        s.feed("\x1b[1 q");
        assert_eq!(decrqss(&mut s, " q"), "1 q");
        s.reset();
        assert_eq!(s.query("\x1b[?2026$p"), "\x1b[?2026;2$y");
        s.feed("\x1b[?2026h");
        assert_eq!(s.query("\x1b[?2026$p"), "\x1b[?2026;1$y");
        s.feed("\x1b[?2026l");
        assert_eq!(s.query("\x1b[?2026$p"), "\x1b[?2026;2$y");
        assert_eq!(s.query("\x1b[?998n"), "\x1b[?999;1n");
        assert_eq!(s.query("\x1b[?2033h"), "\x1b[?999;1n");
        assert_eq!(s.query("\x1b[?2033$p"), "\x1b[?2033;1$y");
    });
    suite.test("malformed-csi-subparam-does-not-corrupt-sgr", || {
        let mut s = K::new();
        s.feed("\x1b[?:m\x1b[31mX");
        assert_eq!(s.at(0, 0).fg, Color::Named(1));
    });
    suite.test("csi-separator-after-max-params", || {
        let mut s = K::new();
        s.feed(format!("\x1b[{}1:2m\x1b[31mX", "1;".repeat(255)));
        assert_eq!(s.at(0, 0).fg, Color::Named(1));
        s.feed(format!("\x1b[{}m\x1b[31mX", "1;".repeat(256)));
        assert_eq!(s.at(1, 0).fg, Color::Named(1));
    });
    suite.test("csi-code-rep", || {
        let mut s = K::sized(8, 5, 5);
        s.feed("\x1b[1b");
        s.expect_line(0, "");
        s.feed("x\x1b[7b");
        s.expect_line(0, "xxxxxxxx");
        s.feed("\x1b[1;3H\x1b[byz\x1b[b");
        s.expect_line(0, "xxxyzzxx");
        s.reset();
        s.feed(" \x1b[3b");
        s.expect_line(0, "    ");
        s.reset();
        s.feed("\t\x1b[b");
        s.expect_line(0, "");
    });
    suite.test("cht-large-count", || {
        let mut s = K::sized(80, 5, 5);
        s.feed("\x1b[3I");
        assert_eq!(s.x(), 24);
        s.feed("\x1b[2147483647I");
        assert_eq!(s.x(), 79);
    });
}

fn vt52(suite: &mut Suite) {
    suite.test("vt52/cursor-address", || {
        let mut trace = Trace::vt52();
        trace.feed("\x1bY!\"X");
        assert_eq!(trace.events, vec![Event::Vt52Cursor('!', '"'), print("X")]);
    });

    suite.test("vt52/dispatch-and-controls", || {
        let mut trace = Trace::vt52();
        trace.feed("\x1bA\r\x1b<\x1b[");
        assert_eq!(trace.events, vec![Event::Vt52('A'), Event::Execute(b'\r'), Event::Vt52('<'), Event::Vt52('[')]);
    });

    suite.test("vt52/cursor-split-across-reads", || {
        let mut trace = Trace::vt52();
        trace.feed("\x1b").feed("Y").feed(" ").feed("é");
        assert_eq!(trace.events, vec![Event::Vt52Cursor(' ', 'é')]);
    });
}

fn recovery(suite: &mut Suite) {
    let max = retty_vt::MAX_PARAMS;
    let cases: [(&str, String, &str, bool); 15] = [
        ("private-colon-sgr", "\x1b[?:m\x1b[31mR".into(), "R", true),
        ("colon-after-max-params", format!("\x1b[{}1:2m\x1b[31mR", "1;".repeat(max)), "R", true),
        ("colon-far-after-max-params", format!("\x1b[{}1:2m\x1b[31mR", "1;".repeat(255)), "R", true),
        ("too-many-params", format!("\x1b[{}m\x1b[31mR", "1;".repeat(40)), "R", true),
        ("apc-unknown", "a\x1b_+\\+\x1b\\bcde".into(), "abcde", false),
        ("pm", "a\x1b^+\\+\x1b\\bcde".into(), "abcde", false),
        ("sos", "a\x1bX+\\+\x1b\\bcde".into(), "abcde", false),
        ("dcs-unknown", "a\x1bPzz\x1b\\b".into(), "ab", false),
        ("esc-unknown", "\x1bxa".into(), "a", false),
        ("control-inside-csi", "ab\x1b[3\x08Dc".into(), "cb", false),
        ("delete-inside-csi", "abc\x1b[2\x7fDd".into(), "adc", false),
        ("escape-restarts-csi", "abc\x1b[12\x1b[2Dd".into(), "adc", false),
        ("private-after-param", "\x1b[1?hX".into(), "X", false),
        ("param-after-intermediate", "\x1b[ 1qX".into(), "X", false),
        ("colon-outside-sgr", "abc\x1b[1:2Dd".into(), "abcd", false),
    ];
    for (name, sequence, text, red) in cases {
        suite.test(format!("malformed-sequences-recover/{name}"), move || {
            let mut t = fixture();
            t.feed(&sequence);
            assert_eq!(t.row_text(0).trim(), text);
            let last = t.at(text.chars().count() - 1, 0);
            assert_eq!(last.fg == Color::Named(1), red);
            assert!(!last.flags.contains(Flags::BOLD));
        });
    }

    suite.test("vt52-commands", || {
        let mut t = T::new(20, 6);
        t.feed("one\r\ntwo\r\nthree\x1b[?2l");
        t.feed("\x1bY\"#X");
        assert_eq!(t.cursor(), (4, 2));
        assert_eq!(t.row_text(2).trim(), "thrXe");
        t.feed("\x1bA\x1bA\x1bA\x1bD\x1bD\x1bC");
        assert_eq!(t.cursor(), (3, 0));
        t.feed("\x1bB");
        assert_eq!(t.y(), 1);
        t.feed("\x1bY~~");
        assert_eq!(t.cursor(), (19, 5));
        t.feed("\x1bH");
        assert_eq!(t.cursor(), (0, 0));
        t.feed("\x1bI");
        assert_eq!(t.row_text(0).trim(), "");
        assert_eq!(t.row_text(1).trim(), "one");
        t.feed("\x1bY#!\x1bK");
        assert_eq!(t.row_text(3).trim(), "t");
        t.feed("\x1bY\"!\x1bJ");
        assert_eq!(t.row_text(1).trim(), "one");
        assert_eq!(t.row_text(2).trim(), "t");
        assert_eq!(t.row_text(3).trim(), "");
        t.feed("\x1b[2;2H");
        assert_eq!(t.y(), 2);
        t.feed("\x1b<\x1b[2;2H");
        assert_eq!(t.cursor(), (1, 1));
    });
}
