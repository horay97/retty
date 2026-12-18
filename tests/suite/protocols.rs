use retty_terminal::{
    Clipboard, ClipboardData, ClipboardPolicy, ColorSlot, CursorShape, Event, KittyClipboard, Modes, NotifyWhen, Point,
    Rgb, Terminator,
};
use retty_tests::encode::base64;
use retty_tests::term::T;

use crate::fixtures::*;
use crate::support::Suite;
use retty_tests::term::trim_lines;

pub fn register(suite: &mut Suite) {
    suite.area("protocols", |suite| {
        colors(suite);
        clipboard(suite);
        kitty_clipboard(suite);
        working_directory(suite);
        notifications(suite);
        prompts(suite);
        prompt_navigation(suite);
        prompt_click(suite);
        pointer_shapes(suite);
        cursor(suite);
        titles(suite);
        checksums(suite);
        progress(suite);
        modes(suite);
        reports(suite);
        host_state(suite);
        status_strings(suite);
        resets(suite);
        text(suite);
    });
}

fn standard() -> T {
    T::new(20, 6)
}

fn events(t: &mut T) -> Vec<Event> {
    t.term.take_events()
}

fn rgb(hex: u32) -> Rgb {
    Rgb::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn colors(suite: &mut Suite) {
    for index in 0..=255u8 {
        for ending in ["\x07", "\x1b\\"] {
            let name = if ending == "\x07" { "bel" } else { "st" };
            suite.test(format!("palette-round-trip/{index}-{name}"), move || {
                let mut t = standard();
                let slot = ColorSlot::Indexed(index);
                let original = t.term.colors().get(slot);
                t.feed(format!("\x1b]4;{index};#123456{ending}"));
                assert_eq!(t.term.colors().get(slot), Some(rgb(0x12_3456)));
                assert_eq!(
                    t.query(format!("\x1b]4;{index};?{ending}")),
                    format!("\x1b]4;{index};rgb:1212/3434/5656{ending}")
                );
                t.feed(format!("\x1b]104;{index}{ending}"));
                assert_eq!(t.term.colors().get(slot), original);
            });
        }
    }

    for (code, slot) in [(10, ColorSlot::Foreground), (11, ColorSlot::Background), (12, ColorSlot::Cursor)] {
        suite.test(format!("dynamic-colors/osc-{code}"), move || {
            let mut t = standard();
            let original = t.term.colors().get(slot);
            t.feed(format!("\x1b]{code};rgb:ff/00/80\x07"));
            assert_eq!(t.term.colors().get(slot), Some(rgb(0xff_0080)));
            assert_eq!(t.query(format!("\x1b]{code};?\x07")), format!("\x1b]{code};rgb:ffff/0000/8080\x07"));
            t.feed(format!("\x1b]{}\x07", code + 100));
            assert_eq!(t.term.colors().get(slot), original);
        });
    }

    suite.test("invalid-colors-change-nothing", || {
        let mut t = standard();
        let original = t.term.colors().get(ColorSlot::Indexed(1));
        assert_eq!(t.query("\x1b]4;1;not-a-color\x07\x1b]4;999;#ff0000\x07"), "");
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(1)), original);
    });

    suite.test("reset-palette", || {
        let mut t = standard();
        let first = t.term.colors().get(ColorSlot::Indexed(1));
        let second = t.term.colors().get(ColorSlot::Indexed(200));
        t.feed("\x1b]4;1;#ff0000;200;#00ff00\x07\x1b]104\x07");
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(1)), first);
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(200)), second);
    });

    suite.test("kitty-colors", || {
        let mut t = standard();
        let foreground = t.term.colors().get(ColorSlot::Foreground);
        let color5 = t.term.colors().get(ColorSlot::Indexed(5));
        t.feed("\x1b]21;foreground=#102030;background=rgb:40/50/60;cursor=#708090;5=#aabbcc\x1b\\");
        assert_eq!(t.term.colors().get(ColorSlot::Foreground), Some(rgb(0x10_2030)));
        assert_eq!(t.term.colors().get(ColorSlot::Background), Some(rgb(0x40_5060)));
        assert_eq!(t.term.colors().get(ColorSlot::Cursor), Some(rgb(0x70_8090)));
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(5)), Some(rgb(0xaa_bbcc)));
        assert_eq!(
            t.query("\x1b]21;foreground=?;5=?;cursor=?;bogus=?\x1b\\"),
            "\x1b]21;foreground=rgb:10/20/30;5=rgb:aa/bb/cc;cursor=rgb:70/80/90;unknown=Ym9ndXM\x1b\\"
        );
        t.feed("\x1b]21;foreground;5;cursor=\x1b\\");
        assert_eq!(t.term.colors().get(ColorSlot::Foreground), foreground);
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(5)), color5);
        assert_eq!(t.term.colors().get(ColorSlot::Cursor), None);
        assert_eq!(t.query("\x1b]21;5=notacolor;256=#010203\x1b\\"), "\x1b]21;unknown=MjU2\x1b\\");
        assert_eq!(t.term.colors().get(ColorSlot::Indexed(5)), color5);
    });
    suite.test("osc-4-empty-param", || {
        let mut t = T::new(20, 6);
        let before = color_reply(&mut t, "4;0;");
        assert_eq!(osc(&mut t, "4;;"), "");
        assert_eq!(color_reply(&mut t, "4;0;"), before);
    });
    suite.test("osc-color-indexes-reject-digit-separators", || {
        for op in ["4", "5"] {
            let mut t = T::new(20, 6);
            let two = color_reply(&mut t, format!("{op};2;"));
            osc(&mut t, format!("{op};1;red;0_3;blue;2;green"));
            assert_eq!(color_reply(&mut t, format!("{op};1;")), RED_SPEC, "{op}");
            assert_eq!(color_reply(&mut t, format!("{op};2;")), two, "{op}");
        }
        for (set, reset) in [("4", "104"), ("5", "105")] {
            let mut t = T::new(20, 6);
            let one = color_reply(&mut t, format!("{set};1;"));
            let two = color_reply(&mut t, format!("{set};2;"));
            osc(&mut t, format!("{set};1;red;2;red"));
            osc(&mut t, format!("{reset};1;0_3;2"));
            assert_eq!(color_reply(&mut t, format!("{set};1;")), one, "{reset}");
            assert_eq!(color_reply(&mut t, format!("{set};2;")), two, "{reset}");
        }
    });
    suite.test("osc-4", || {
        for index in 0..255 {
            for suffix in ["", ";", " "] {
                let mut t = T::new(20, 6);
                osc(&mut t, format!("4;{index};red{suffix}"));
                assert_eq!(color_reply(&mut t, format!("4;{index};")), RED_SPEC, "4;{index};red{suffix}");
            }
        }
        for index in 256..261 {
            let mut t = T::new(20, 6);
            osc(&mut t, format!("4;{index};red"));
            assert_eq!(color_reply(&mut t, format!("4;{index};")), RED_SPEC, "4;{index};red");
        }
    });
    suite.test("osc-5", || {
        for special in 0..5 {
            let mut t = T::new(20, 6);
            osc(&mut t, format!("5;{special};red"));
            assert_eq!(color_reply(&mut t, format!("5;{special};")), RED_SPEC, "5;{special};red");
        }
    });
    suite.test("unset-special-colors-report-the-foreground", || {
        let mut t = standard();
        t.feed("\x1b]10;rgb:12/34/56\x07");
        for special in 0..5 {
            let index = 256 + special;
            assert_eq!(t.query(format!("\x1b]4;{index};?\x07")), format!("\x1b]4;{index};rgb:1212/3434/5656\x07"));
            assert_eq!(t.query(format!("\x1b]5;{special};?\x07")), format!("\x1b]5;{special};rgb:1212/3434/5656\x07"));
            t.feed(format!("\x1b]5;{special};red\x07\x1b]105;{special}\x07"));
            assert_eq!(t.query(format!("\x1b]5;{special};?\x07")), format!("\x1b]5;{special};rgb:1212/3434/5656\x07"));
        }
        t.feed("\x1b]4;256;red;257;blue\x07\x1b]104;256;257\x07");
        assert_eq!(
            t.query("\x1b]4;256;?;257;?\x07"),
            "\x1b]4;256;rgb:1212/3434/5656\x07\x1b]4;257;rgb:1212/3434/5656\x07"
        );
    });
    suite.test("osc-4-multiple-requests", || {
        {
            let mut t = T::new(20, 6);
            osc(&mut t, "4;0;red;1;blue");
            assert_eq!(color_reply(&mut t, "4;0;"), RED_SPEC);
            assert_eq!(color_reply(&mut t, "4;1;"), BLUE_SPEC);
        }
        {
            let mut t = T::new(20, 6);
            osc(&mut t, "4;0;red;0;blue");
            assert_eq!(color_reply(&mut t, "4;0;"), BLUE_SPEC);
        }
    });
    suite.test("osc-104", || {
        for index in 0..255 {
            let mut t = T::new(20, 6);
            let n = index;
            let original = color_reply(&mut t, format!("4;{};", n));
            osc(&mut t, format!("4;{};red", n));
            osc(&mut t, format!("104;{}", n));
            assert_eq!(color_reply(&mut t, format!("4;{};", n)), original);
        }
        for special in 0..5 {
            let mut t = T::new(20, 6);
            let n = 256 + special;
            let original = color_reply(&mut t, format!("4;{};", n));
            osc(&mut t, format!("4;{};red", n));
            osc(&mut t, format!("104;{}", n));
            assert_eq!(color_reply(&mut t, format!("4;{};", n)), original);
        }
    });
    suite.test("osc-104-empty-index", || {
        let mut t = T::new(20, 6);
        let zero = color_reply(&mut t, "4;0;");
        let one = color_reply(&mut t, "4;1;");
        osc(&mut t, "4;0;red;1;red");
        osc(&mut t, "104;0;;1");
        assert_eq!(color_reply(&mut t, "4;0;"), zero);
        assert_eq!(color_reply(&mut t, "4;1;"), one);
    });
    suite.test("osc-104-invalid-index", || {
        let mut t = T::new(20, 6);
        let one = color_reply(&mut t, "4;1;");
        osc(&mut t, "4;1;red");
        osc(&mut t, "104;ffff;1");
        assert_eq!(color_reply(&mut t, "4;1;"), one);
    });
    suite.test("osc-104-reset-all", || {
        let mut t = T::new(20, 6);
        let zero = color_reply(&mut t, "4;0;");
        let last = color_reply(&mut t, "4;255;");
        osc(&mut t, "4;0;red;255;red");
        osc(&mut t, "104");
        assert_eq!(color_reply(&mut t, "4;0;"), zero);
        assert_eq!(color_reply(&mut t, "4;255;"), last);
    });
    suite.test("osc-105-reset-all", || {
        let mut t = T::new(20, 6);
        let bold = color_reply(&mut t, "5;0;");
        let italic = color_reply(&mut t, "5;4;");
        osc(&mut t, "5;0;red;4;red");
        osc(&mut t, "105");
        assert_eq!(color_reply(&mut t, "5;0;"), bold);
        assert_eq!(color_reply(&mut t, "5;4;"), italic);
    });
    suite.test("osc-10-osc-11-osc-12-osc-13-osc-14-osc-15-osc-16-osc-17-osc-18-osc-19-dynamic", || {
        for op in 10..=19 {
            let mut t = T::new(20, 6);
            osc(&mut t, format!("{op};red"));
            assert_eq!(color_reply(&mut t, format!("{op};")), RED_SPEC, "{op};red");
        }
    });
    suite.test("osc-10-osc-11-osc-12-osc-13-osc-14-osc-15-osc-16-osc-17-osc-18-osc-19-dynamic-multiple", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "11;red;blue");
        assert_eq!(color_reply(&mut t, "11;"), RED_SPEC);
        assert_eq!(color_reply(&mut t, "12;"), BLUE_SPEC);
    });
    suite.test("osc-110-osc-111-osc-112-osc-113-osc-114-osc-115-osc-116-osc-117-osc-118-osc-119-reset-dynamic", || {
        for op in 10..=19 {
            for argument in ["", ";", " "] {
                let mut t = T::new(20, 6);
                let original = color_reply(&mut t, format!("{op};"));
                osc(&mut t, format!("{op};red"));
                osc(&mut t, format!("{}{argument}", op + 100));
                let expected = if argument == " " { RED_SPEC.to_owned() } else { original };
                assert_eq!(color_reply(&mut t, format!("{op};")), expected, "{}{argument}", op + 100);
            }
        }
    });
    suite.test("osc-21-kitty-color-protocol", || {
        let mut t = T::new(20, 6);
        let reply = osc(
            &mut t,
            "21;foreground=?;background=rgb:f0/f8/ff;cursor=aliceblue;cursor_text;visual_bell=;\
             selection_foreground=#xxxyyzz;selection_background=?;selection_background=#aabbcc;2=?;3=rgbi:1.0/1.0/1.0",
        );
        for key in ["foreground=", "selection_background=", "2="] {
            assert!(reply.contains(key), "{key} in {reply:?}");
        }
        assert_eq!(color_reply(&mut t, "11;"), "rgb:f0f0/f8f8/ffff");
        assert_eq!(color_reply(&mut t, "12;"), "rgb:f0f0/f8f8/ffff");
        assert_eq!(color_reply(&mut t, "17;"), "rgb:aaaa/bbbb/cccc");
        assert_eq!(color_reply(&mut t, "4;3;"), "rgb:ffff/ffff/ffff");
    });
    suite.test("osc-21-kitty-color-protocol-no-key", || {
        let mut t = T::new(20, 6);
        assert_eq!(osc(&mut t, "21;"), "");
    });
    suite.test("osc-4-set-and-reset-palette", || {
        let mut t = T::new(20, 6);
        let original = color_reply(&mut t, "4;0;");
        osc(&mut t, "4;0;rgb:ff/00/00");
        assert_eq!(color_reply(&mut t, "4;0;"), RED_SPEC);
        osc(&mut t, "104;0");
        assert_eq!(color_reply(&mut t, "4;0;"), original);
    });
    suite.test("osc-104-reset-all-palette-colors", || {
        let mut t = T::new(20, 6);
        let original: Vec<String> = (0..3).map(|i| color_reply(&mut t, format!("4;{i};"))).collect();
        osc(&mut t, "4;0;rgb:ff/00/00");
        osc(&mut t, "4;1;rgb:00/ff/00");
        osc(&mut t, "4;2;rgb:00/00/ff");
        osc(&mut t, "104");
        for (i, original) in original.iter().enumerate() {
            assert_eq!(&color_reply(&mut t, format!("4;{i};")), original);
        }
    });
    suite.test("osc-10-set-and-reset-foreground-color", || {
        let mut t = T::new(20, 6);
        let original = color_reply(&mut t, "10;");
        osc(&mut t, "10;rgb:ff/00/00");
        assert_eq!(color_reply(&mut t, "10;"), RED_SPEC);
        osc(&mut t, "110");
        assert_eq!(color_reply(&mut t, "10;"), original);
    });
    suite.test("osc-11-set-and-reset-background-color", || {
        let mut t = T::new(20, 6);
        let original = color_reply(&mut t, "11;");
        osc(&mut t, "11;rgb:00/ff/00");
        assert_eq!(color_reply(&mut t, "11;"), "rgb:0000/ffff/0000");
        osc(&mut t, "111");
        assert_eq!(color_reply(&mut t, "11;"), original);
    });
    suite.test("osc-12-set-and-reset-cursor-color", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "12;rgb:00/00/ff");
        assert_eq!(color_reply(&mut t, "12;"), BLUE_SPEC);
        osc(&mut t, "112");
    });
    suite.test("osc-color-query-responses", || {
        let mut t = T::new(20, 6);
        assert_eq!(osc(&mut t, "4;2;rgb:12/34/56;2;?"), "\x1b]4;2;rgb:1212/3434/5656\x1b\\");
        osc(&mut t, "10;rgb:01/02/03");
        osc(&mut t, "11;rgb:04/05/06");
        osc(&mut t, "12;rgb:07/08/09");
        assert_eq!(
            osc(&mut t, "10;?;?;?"),
            "\x1b]10;rgb:0101/0202/0303\x1b\\\x1b]11;rgb:0404/0505/0606\x1b\\\x1b]12;rgb:0707/0808/0909\x1b\\"
        );
        osc(&mut t, "112");
        assert_eq!(t.query("\x1b]12;?\x07"), "\x1b]12;rgb:0101/0202/0303\x07");
    });
    suite.test("kitty-color-protocol-set-palette", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "21;5=rgb:ff/00/ff");
        assert_eq!(osc(&mut t, "21;5=?"), "\x1b]21;5=rgb:ff/00/ff\x1b\\");
    });
    suite.test("kitty-color-protocol-reset-palette", || {
        let mut t = T::new(20, 6);
        let original = osc(&mut t, "21;7=?");
        osc(&mut t, "21;7=rgb:aa/bb/cc");
        assert_eq!(osc(&mut t, "21;7=?"), "\x1b]21;7=rgb:aa/bb/cc\x1b\\");
        osc(&mut t, "21;7=");
        assert_eq!(osc(&mut t, "21;7=?"), original);
    });
    suite.test("kitty-color-protocol-set-foreground", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "21;foreground=rgb:12/34/56");
        assert_eq!(osc(&mut t, "21;foreground=?"), "\x1b]21;foreground=rgb:12/34/56\x1b\\");
    });
    suite.test("kitty-color-protocol-set-background", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "21;background=rgb:78/9a/bc");
        assert_eq!(osc(&mut t, "21;background=?"), "\x1b]21;background=rgb:78/9a/bc\x1b\\");
    });
    suite.test("kitty-color-protocol-set-cursor", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "21;cursor=rgb:de/f0/12");
        assert_eq!(osc(&mut t, "21;cursor=?"), "\x1b]21;cursor=rgb:de/f0/12\x1b\\");
    });
    suite.test("kitty-color-protocol-reset-foreground", || {
        let mut t = T::new(20, 6);
        let original = osc(&mut t, "21;foreground=?");
        osc(&mut t, "21;foreground=rgb:11/22/33");
        assert!(osc(&mut t, "21;foreground=?") != original);
        osc(&mut t, "21;foreground=");
        assert_eq!(osc(&mut t, "21;foreground=?"), original);
    });
    suite.test("kitty-color-protocol-query-responses", || {
        let mut t = T::new(20, 6);
        osc(&mut t, "21;foreground=rgb:12/34/56;2=rgb:aa/bb/cc");
        assert_eq!(osc(&mut t, "21;foreground=?;2=?"), "\x1b]21;foreground=rgb:12/34/56;2=rgb:aa/bb/cc\x1b\\");
    });
    suite.test("color-stack", || {
        let mut s = K::new();
        assert_eq!(s.query("\x1b[#R"), "\x1b[?0;0#Q");
        s.feed("\x1b]4;1;rgb:11/22/33\x1b\\\x1b[#P\x1b]4;1;rgb:44/55/66\x1b\\");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?1;1#Q");
        s.feed("\x1b[#Q");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?0;1#Q");
        assert_eq!(s.query("\x1b]4;1;?\x1b\\"), "\x1b]4;1;rgb:1111/2222/3333\x1b\\");
        s.feed("\x1b[#Q");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?0;1#Q");
        s.feed("\x1b[#P\x1b[10#P");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?10;10#Q");
        s.feed("\x1b[#P");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?10;10#Q");
        s.feed("\x1b[#Q");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?9;10#Q");
        s.feed("\x1b[11#P\x1b[3#Q");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?9;10#Q");
        s.feed("\x1bc");
        assert_eq!(s.query("\x1b[#R"), "\x1b[?0;0#Q");
    });
}

fn clipboard_events(t: &mut T) -> Vec<(String, Option<Vec<u8>>, Terminator)> {
    events(t)
        .into_iter()
        .filter_map(|event| match event {
            Event::Clipboard { selection, data, terminator } => Some((selection, data, terminator)),
            _ => None,
        })
        .collect()
}

fn kitty_requests(t: &mut T) -> Vec<(String, Terminator)> {
    events(t)
        .into_iter()
        .filter_map(|event| match event {
            Event::KittyClipboard { request, terminator } => Some((request, terminator)),
            _ => None,
        })
        .collect()
}

fn clipboard(suite: &mut Suite) {
    let payloads: [&[u8]; 4] = [b"", b"plain", "\u{754c}\u{1f642}".as_bytes(), b"a\0b"];
    for payload in payloads {
        for selection in ["c", "p", "cp"] {
            let name =
                format!("osc52-write/{selection}-{}", payload.iter().map(|b| format!("{b:02x}")).collect::<String>());
            suite.test(name, move || {
                let mut t = standard();
                t.feed(format!("\x1b]52;{selection};{}\x07", base64(payload)));
                assert_eq!(clipboard_events(&mut t), [(selection.to_owned(), Some(payload.to_vec()), Terminator::Bel)]);
            });
        }
    }

    suite.test("osc52-query", || {
        let mut t = standard();
        t.feed("\x1b]52;c;?\x1b\\");
        assert_eq!(clipboard_events(&mut t), [("c".to_owned(), None, Terminator::St)]);
    });

    for (name, size, accepted) in
        [("150k", 150_000, true), ("16mib-encoded", 12 << 20, true), ("over-limit", (12 << 20) + 3, false)]
    {
        suite.test(format!("osc52-large-write/{name}"), move || {
            let mut t = standard();
            let payload: Vec<u8> = (0..size).map(|i| (i * 7) as u8).collect();
            t.feed(format!("\x1b]52;c;{}\x1b\\X", base64(&payload)));
            let events = clipboard_events(&mut t);
            assert_eq!(events.len(), usize::from(accepted));
            if accepted {
                assert_eq!(events[0].1.as_deref(), Some(&payload[..]));
            }
            assert_eq!(t.row_text(0).trim(), "X");
        });
    }

    suite.test("osc52-rejects-bad-base64", || {
        let mut t = standard();
        t.feed("\x1b]52;c;!!not-base64!!\x07");
        assert!(clipboard_events(&mut t).is_empty());
    });

    for (name, payload, accepted) in
        [("text", "aGVsbG8=", true), ("empty", "", false), ("query", "?", false), ("invalid", "***", false)]
    {
        suite.test(format!("iterm-copy/{name}"), move || {
            let mut t = standard();
            assert_eq!(t.query(format!("\x1b]1337;Copy=:{payload}\x1b\\")), "");
            let expected =
                if accepted { vec![("c".to_owned(), Some(b"hello".to_vec()), Terminator::St)] } else { vec![] };
            assert_eq!(clipboard_events(&mut t), expected);
        });
    }

    for code in [52, 5522] {
        for length in [65535usize, 65536, 65537] {
            for ending in ["\x07", "\x1b\\"] {
                let name = format!(
                    "large-osc-boundary/osc-{code}-length-{length}-{}",
                    if ending == "\x07" { "bel" } else { "st" }
                );
                suite.test(name, move || {
                    let mut t = standard();
                    let terminator = if ending == "\x07" { Terminator::Bel } else { Terminator::St };
                    let (body, payload) = if code == 52 {
                        let selectors = if length % 4 == 0 { 4 } else { length % 4 };
                        let prefix = format!("52;{};", "c".repeat(selectors));
                        let payload = vec![b'x'; (length - prefix.len()) / 4 * 3];
                        (format!("{prefix}{}", base64(&payload)), payload)
                    } else {
                        (format!("5522;{}", "x".repeat(length - 5)), Vec::new())
                    };
                    assert_eq!(body.len(), length);
                    let bytes = format!("\x1b]{body}");
                    for chunk in bytes.as_bytes().chunks(4093) {
                        t.feed(chunk);
                    }
                    assert!(events(&mut t).is_empty());
                    assert_eq!(t.contents(), "");
                    for byte in ending.bytes() {
                        t.feed([byte]);
                    }
                    let accepted = code == 52 || length <= 65536;
                    let all = events(&mut t);
                    match all.as_slice() {
                        [Event::Clipboard { data, terminator: got, .. }] if code == 52 => {
                            assert_eq!(data.as_deref(), Some(&payload[..]));
                            assert_eq!(*got, terminator);
                        }
                        [Event::KittyClipboard { request, terminator: got }] if code == 5522 && accepted => {
                            assert_eq!(request, &body[5..]);
                            assert_eq!(*got, terminator);
                        }
                        [] if !accepted => {}
                        other => panic!("unexpected events {:?}", other.len()),
                    }
                    t.feed("\x1b]52;c;b2s=\x1b\\X");
                    assert_eq!(clipboard_events(&mut t), [("c".to_owned(), Some(b"ok".to_vec()), Terminator::St)]);
                    assert_eq!(t.contents(), "X");
                });
            }
        }
    }

    suite.test("paste-events-mode-lifecycle", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[?5522$p\x1b[?5522h\x1b[?5522$p"), "\x1b[?5522;2$y\x1b[?5522;1$y");
        assert!(t.term.modes().contains(Modes::PASTE_EVENTS));
        assert_eq!(t.query("\x1b[?5522l\x1b[?5522$p"), "\x1b[?5522;2$y");
        assert_eq!(t.query("\x1b[?5522h\x1bc\x1b[?5522$p"), "\x1b[?5522;2$y");
        assert!(!t.term.modes().contains(Modes::PASTE_EVENTS));
    });
    suite.test("osc-52-large-payload-in-chunks", || {
        let mut t = T::new(10, 3);
        let payload: String = (0..150_000).map(|i| (b'A' + (i % 26) as u8) as char).collect();
        let input = format!("\x1b]52;c;{payload}\x1b\\");
        for chunk in input.as_bytes().chunks(4093) {
            t.feed(chunk);
        }
        let clipboard: Vec<Event> =
            t.term.take_events().into_iter().filter(|event| matches!(event, Event::Clipboard { .. })).collect();
        let [Event::Clipboard { selection, data: Some(data), terminator }] = clipboard.as_slice() else {
            panic!("one clipboard write, got {clipboard:?}");
        };
        assert_eq!((selection.as_str(), *terminator), ("c", Terminator::St));
        assert_eq!(data, &base64_bytes(&payload));
    });
}

#[derive(Default)]
struct Board {
    clipboard: ClipboardData,
    primary: ClipboardData,
}

impl Clipboard for Board {
    fn read(&mut self, primary: bool) -> ClipboardData {
        if primary { self.primary.clone() } else { self.clipboard.clone() }
    }

    fn write(&mut self, primary: bool, data: ClipboardData) {
        *if primary { &mut self.primary } else { &mut self.clipboard } = data;
    }
}

/// A terminal whose OSC 5522 requests go through a kitty clipboard to an
/// in-memory system clipboard holding "original".
struct Kitty {
    t: T,
    kitty: KittyClipboard,
    board: Board,
    policy: ClipboardPolicy,
    replies: Vec<u8>,
}

impl Kitty {
    fn new() -> Self {
        let mut board = Board::default();
        board.clipboard.insert("text/plain".into(), b"original".to_vec());
        Self {
            t: standard(),
            kitty: KittyClipboard::default(),
            board,
            policy: ClipboardPolicy { enabled: true, allow_read: false },
            replies: Vec::new(),
        }
    }

    fn reading() -> Self {
        let mut kitty = Self::new();
        kitty.policy.allow_read = true;
        kitty
    }

    fn feed(&mut self, request: &str) {
        self.feed_with(request, "\x1b\\");
    }

    fn feed_with(&mut self, request: &str, ending: &str) {
        let bytes = format!("\x1b]5522;{request}{ending}");
        for chunk in bytes.as_bytes().chunks(7) {
            self.t.feed(chunk);
        }
        for (request, terminator) in kitty_requests(&mut self.t) {
            let replies = self.kitty.handle(&request, terminator, self.policy, &mut self.board);
            self.replies.extend(replies);
        }
    }

    fn paste_event(&mut self) -> Vec<u8> {
        self.kitty.paste_event(false, &mut self.board)
    }

    fn take(&mut self) -> String {
        String::from_utf8(std::mem::take(&mut self.replies)).unwrap()
    }

    fn text(&self) -> &[u8] {
        self.board.clipboard.get("text/plain").map_or(&[], Vec::as_slice)
    }
}

fn packet(metadata: &str, payload: &[u8], ending: &str) -> String {
    let payload = if payload.is_empty() { String::new() } else { format!(";{}", base64(payload)) };
    format!("\x1b]5522;{metadata}{payload}{ending}")
}

fn st(metadata: &str) -> String {
    packet(metadata, b"", "\x1b\\")
}

const PLAIN: &str = "dGV4dC9wbGFpbg==";

fn kitty_clipboard(suite: &mut Suite) {
    for chunk in [1, 3, 4096] {
        for ending in ["\x07", "\x1b\\"] {
            let name = format!(
                "kitty-clipboard/multipart-write/chunk-{chunk}-{}",
                if ending == "\x07" { "bel" } else { "st" }
            );
            suite.test(name, move || {
                let mut k = Kitty::new();
                let binary = b"\0\xff\x80PNG";
                let text = "\u{754c}\u{1f642} plain".as_bytes();
                k.feed_with("type=write:id=multi", ending);
                for (mime, data) in [("application/octet-stream", &binary[..]), ("text/plain", text)] {
                    let encoded = base64(data);
                    for part in encoded.as_bytes().chunks(chunk) {
                        let part = std::str::from_utf8(part).unwrap();
                        k.feed_with(&format!("type=wdata:mime={};{part}", base64(mime.as_bytes())), ending);
                    }
                }
                k.feed_with(&format!("type=walias:mime={PLAIN};{}", base64(b"text/x-retty")), ending);
                assert_eq!(k.take(), "");
                assert_eq!(k.text(), b"original");
                k.feed_with("type=wdata", ending);
                assert_eq!(k.take(), packet("type=write:status=DONE:id=multi", b"", ending));
                let data = &k.board.clipboard;
                assert_eq!(data["application/octet-stream"], binary);
                assert_eq!(data["text/plain"], text);
                assert_eq!(data["text/x-retty"], text);
            });
        }
    }

    for size in [0usize, 1, 4096, 4097, 9000] {
        for ending in ["\x07", "\x1b\\"] {
            let name =
                format!("kitty-clipboard/chunked-read/size-{size}-{}", if ending == "\x07" { "bel" } else { "st" });
            suite.test(name, move || {
                let mut k = Kitty::reading();
                let bytes: Vec<u8> = (0..size).map(|i| i as u8).collect();
                k.board.clipboard =
                    [("application/octet-stream".into(), bytes.clone()), ("text/x-retty".into(), b"tail".to_vec())]
                        .into();
                k.feed_with(&format!("type=read:id=read;{}", base64(b"application/octet-stream text/x-retty")), ending);
                let mut expected = packet("type=read:status=OK:id=read", b"", ending);
                let binary = format!("type=read:status=DATA:id=read:mime={}", base64(b"application/octet-stream"));
                for chunk in bytes.chunks(4096) {
                    expected += &packet(&binary, chunk, ending);
                }
                expected += &packet(
                    &format!("type=read:status=DATA:id=read:mime={}", base64(b"text/x-retty")),
                    b"tail",
                    ending,
                );
                expected += &packet("type=read:status=DONE:id=read", b"", ending);
                assert_eq!(k.take(), expected);
            });
        }
    }

    suite.test("kitty-clipboard/read-permission", || {
        let mut k = Kitty::new();
        k.board.clipboard = [("text/plain".into(), b"secret".to_vec())].into();
        k.feed("type=read:id=list;Lg==");
        let listing = st("type=read:status=OK:id=list")
            + &packet("type=read:status=DATA:id=list:mime=Lg==", b"text/plain\n", "\x1b\\")
            + &st("type=read:status=DONE:id=list");
        assert_eq!(k.take(), listing);
        k.feed(&format!("type=read:id=denied;{}", base64(b". text/plain")));
        assert_eq!(k.take(), st("type=read:status=EPERM:id=denied"));
        k.feed("type=read:id=empty");
        assert_eq!(k.take(), st("type=read:status=OK:id=empty") + &st("type=read:status=DONE:id=empty"));
    });

    suite.test("kitty-clipboard/disabled", || {
        let mut k = Kitty::reading();
        k.policy.enabled = false;
        k.feed(&format!("type=read:id=r;{}", base64(b". text/plain")));
        k.feed("type=write:id=w");
        k.feed(&format!("type=wdata:mime={PLAIN};{}", base64(b"blocked")));
        k.feed("type=wdata");
        assert_eq!(k.take(), st("type=read:status=EPERM:id=r") + &st("type=write:status=EPERM:id=w"));
        k.policy.enabled = true;
        k.feed("type=write:id=mid");
        k.feed(&format!("type=wdata:mime={PLAIN};{}", base64(b"half")));
        k.policy.enabled = false;
        k.feed(&format!("type=wdata:mime={PLAIN};{}", base64(b"rest")));
        assert_eq!(k.take(), st("type=write:status=EPERM:id=mid"));
        k.policy.enabled = true;
        k.feed("type=wdata");
        assert_eq!(k.take(), "");
        assert_eq!(k.text(), b"original");
    });

    let invalid_writes = [
        ("alphabet", "type=wdata:mime=dGV4dC9wbGFpbg==;!!!!"),
        ("incomplete-padding", "type=wdata:mime=dGV4dC9wbGFpbg==;YQ="),
        ("interior-padding", "type=wdata:mime=dGV4dC9wbGFpbg==;YQ==Yg=="),
        ("invalid-mime", "type=wdata:mime=!!!!;YQ=="),
        ("interior-padding-mime", "type=wdata:mime=dGV4dA==L3BsYWlu;YQ=="),
        ("non-utf8-mime", "type=wdata:mime=/w==;YQ=="),
        ("invalid-alias", "type=walias:mime=dGV4dC9wbGFpbg==;!!!!"),
    ];
    for (name, request) in invalid_writes {
        suite.test(format!("kitty-clipboard/invalid-write/{name}"), move || {
            let mut k = Kitty::new();
            k.feed("type=write:id=bad");
            k.feed(request);
            k.feed("type=wdata");
            assert_eq!(k.take(), st("type=write:status=EINVAL:id=bad"));
            assert_eq!(k.text(), b"original");
            k.feed("type=write:id=recover");
            k.feed(&format!("type=wdata:mime={PLAIN};b2s="));
            k.feed("type=wdata");
            assert_eq!(k.take(), st("type=write:status=DONE:id=recover"));
            assert_eq!(k.text(), b"ok");
        });
    }

    let paddings: [(&str, &[&str], &str); 5] = [
        ("independent-chunks", &["YQ==", "Yg=="], "ab"),
        ("split-group", &["YW", "Jj"], "abc"),
        ("padding-completed-later", &["YQ=", "="], "a"),
        ("data-after-carried-padding", &["YQ=", "=Yg=="], ""),
        ("partial-after-padding", &["YQ==Yg", "=="], ""),
    ];
    for (name, payloads, text) in paddings {
        suite.test(format!("kitty-clipboard/packet-padding/{name}"), move || {
            let mut k = Kitty::new();
            k.feed("type=write:id=padding");
            for payload in payloads {
                k.feed(&format!("type=wdata:mime={PLAIN};{payload}"));
            }
            k.feed("type=wdata");
            let status = if text.is_empty() { "EINVAL" } else { "DONE" };
            assert_eq!(k.take(), st(&format!("type=write:status={status}:id=padding")));
            assert_eq!(k.text(), if text.is_empty() { &b"original"[..] } else { text.as_bytes() });
        });
    }

    let invalid_reads = [
        ("alphabet", "type=read;!!!!"),
        ("missing-padding", "type=read;Lg"),
        ("non-utf8-payload", "type=read;/w=="),
        ("invalid-password", "type=read:pw=!!!!;Lg=="),
        ("invalid-name", "type=read:name=/w==;Lg=="),
    ];
    for (name, request) in invalid_reads {
        suite.test(format!("kitty-clipboard/invalid-read/{name}"), move || {
            let mut k = Kitty::reading();
            k.feed(request);
            assert_eq!(k.take(), "");
            k.feed("type=read:id=recovered");
            assert_eq!(k.take(), st("type=read:status=OK:id=recovered") + &st("type=read:status=DONE:id=recovered"));
        });
    }

    suite.test("kitty-clipboard/write-without-start-is-ignored", || {
        let mut k = Kitty::new();
        k.feed("type=wdata");
        k.feed(&format!("type=wdata:mime={PLAIN};b2s="));
        assert_eq!(k.take(), "");
        assert_eq!(k.text(), b"original");
    });

    suite.test("kitty-clipboard/interrupted-write", || {
        let mut k = Kitty::new();
        k.feed("type=write:id=old");
        k.feed(&format!("type=wdata:mime={PLAIN};Y"));
        k.feed("type=write:id=new");
        k.feed(&format!("type=wdata:mime={PLAIN};bmV3"));
        k.feed("type=wdata");
        assert_eq!(k.take(), st("type=write:status=DONE:id=new"));
        assert_eq!(k.text(), b"new");
        k.feed("type=write:id=switch");
        k.feed(&format!("type=wdata:mime={PLAIN};Y"));
        k.feed(&format!("type=wdata:mime={};YQ==", base64(b"text/html")));
        k.feed("type=wdata");
        assert_eq!(k.take(), st("type=write:status=EINVAL:id=switch"));
        assert_eq!(k.text(), b"new");
    });

    suite.test("kitty-clipboard/paste-grant", || {
        let mut k = Kitty::new();
        let event = String::from_utf8(k.paste_event()).unwrap();
        let first_end = event.find("\x1b\\").unwrap() + 2;
        let first = &event[..first_end];
        let pw =
            first.strip_prefix("\x1b]5522;type=read:status=OK:pw=").unwrap().strip_suffix("\x1b\\").unwrap().to_owned();
        assert!(!pw.is_empty());
        assert_eq!(
            &event[first_end..],
            packet(&format!("type=read:status=DATA:mime=Lg==:pw={pw}"), b"text/plain\n", "\x1b\\")
                + &st(&format!("type=read:status=DONE:pw={pw}"))
        );
        let request = format!("type=read:id=grant:name={}:pw={pw};{PLAIN}", base64(b"test client"));
        let mut other = Kitty::new();
        other.feed(&request);
        assert_eq!(other.take(), st("type=read:status=EPERM:id=grant"));
        k.feed(&format!("type=read:id=grant:pw={pw};{PLAIN}"));
        assert_eq!(k.take(), st("type=read:status=EPERM:id=grant"));
        k.feed(&request);
        assert_eq!(
            k.take(),
            st("type=read:status=OK:id=grant")
                + &packet(&format!("type=read:status=DATA:id=grant:mime={PLAIN}"), b"original", "\x1b\\")
                + &st("type=read:status=DONE:id=grant")
        );
        k.feed(&request);
        assert_eq!(k.take(), st("type=read:status=EPERM:id=grant"));
    });

    suite.test("kitty-clipboard/paste-grants-evict-oldest", || {
        let mut k = Kitty::new();
        let grants: Vec<String> = (0..33)
            .map(|_| {
                let event = String::from_utf8(k.paste_event()).unwrap();
                let start = event.find(":pw=").unwrap() + 4;
                event[start..event.find("\x1b\\").unwrap()].to_owned()
            })
            .collect();
        for i in [0, 1, 32] {
            k.feed(&format!("type=read:id=grant:name=dGVzdA==:pw={};{PLAIN}", grants[i]));
            let replies = k.take();
            if i == 0 {
                assert_eq!(replies, st("type=read:status=EPERM:id=grant"));
            } else {
                assert!(replies.starts_with(&st("type=read:status=OK:id=grant")), "grant {i}");
                assert!(replies.ends_with(&st("type=read:status=DONE:id=grant")), "grant {i}");
            }
        }
    });

    suite.test("kitty-clipboard/primary-selection", || {
        let mut k = Kitty::reading();
        k.feed("type=write:loc=primary:id=w");
        k.feed(&format!("type=wdata:mime={PLAIN};{}", base64(b"selected")));
        k.feed("type=wdata");
        assert_eq!(k.take(), st("type=write:status=DONE:id=w"));
        assert_eq!(k.board.primary["text/plain"], b"selected");
        assert_eq!(k.text(), b"original");
        k.feed(&format!("type=read:loc=primary:id=r;{PLAIN}"));
        assert_eq!(
            k.take(),
            st("type=read:status=OK:loc=primary:id=r")
                + &packet(&format!("type=read:status=DATA:id=r:mime={PLAIN}"), b"selected", "\x1b\\")
                + &st("type=read:status=DONE:id=r")
        );
    });

    for overflow in [false, true] {
        for (name, mimes) in [
            ("text", &["text/plain"][..]),
            ("binary", &["application/octet-stream"][..]),
            ("multiple", &["text/plain", "application/octet-stream"][..]),
        ] {
            suite.test(format!("kitty-clipboard/write-limit/{name}-overflow-{overflow}"), move || {
                const LIMIT: usize = 64 << 20;
                const BLOCK: usize = 3 << 20;
                let mut kitty = KittyClipboard::default();
                let mut board = Board::default();
                let policy = ClipboardPolicy { enabled: true, allow_read: false };
                let mut send = |request: &str| kitty.handle(request, Terminator::St, policy, &mut board);
                let mut replies = send("type=write:id=limit");
                let full = base64(&vec![b'x'; BLOCK]);
                for (part, mime) in mimes.iter().enumerate() {
                    let mut remaining = LIMIT / mimes.len() + usize::from(overflow && part == mimes.len() - 1);
                    let prefix = format!("type=wdata:mime={};", base64(mime.as_bytes()));
                    while remaining >= BLOCK {
                        replies.extend(send(&format!("{prefix}{full}")));
                        remaining -= BLOCK;
                    }
                    if remaining > 0 {
                        replies.extend(send(&format!("{prefix}{}", base64(&vec![b'x'; remaining]))));
                    }
                }
                if overflow {
                    replies.extend(send(&format!("type=wdata:mime={PLAIN};b3JwaGFu")));
                    replies.extend(send("type=wdata"));
                    assert_eq!(String::from_utf8(replies).unwrap(), st("type=write:status=EFBIG:id=limit"));
                    assert!(board.clipboard.is_empty());
                } else {
                    assert!(replies.is_empty());
                    replies.extend(send("type=wdata"));
                    assert_eq!(String::from_utf8(replies).unwrap(), st("type=write:status=DONE:id=limit"));
                    for mime in mimes {
                        let bytes = &board.clipboard[*mime];
                        assert_eq!(bytes.len(), LIMIT / mimes.len());
                        assert!(bytes.iter().all(|&b| b == b'x'));
                    }
                }
            });
        }
    }

    for (name, target, expected) in [
        ("original-target", "text/plain", "plain"),
        ("rebound-target", "text/html", "<b>html</b>"),
        ("missing-target", "image/png", ""),
    ] {
        suite.test(format!("kitty-clipboard/alias-resolution/{name}"), move || {
            let mut k = Kitty::new();
            k.feed("type=write:id=aliases");
            let aliases = base64(b"text/x-one text/x-two");
            k.feed(&format!("type=walias:mime={PLAIN};{aliases}"));
            k.feed(&format!("type=wdata:mime={PLAIN};{}", base64(b"plain")));
            k.feed(&format!("type=wdata:mime={};{}", base64(b"text/html"), base64(b"<b>html</b>")));
            for _ in 0..100 {
                k.feed(&format!("type=walias:mime={};{aliases}", base64(target.as_bytes())));
            }
            assert_eq!(k.take(), "");
            k.feed("type=wdata");
            assert_eq!(k.take(), st("type=write:status=DONE:id=aliases"));
            let data = &k.board.clipboard;
            assert_eq!(data["text/plain"], b"plain");
            assert_eq!(data["text/html"], b"<b>html</b>");
            for alias in ["text/x-one", "text/x-two"] {
                assert_eq!(data.get(alias).map(Vec::as_slice), (!expected.is_empty()).then_some(expected.as_bytes()));
            }
            assert_eq!(data.len(), if expected.is_empty() { 2 } else { 4 });
        });
    }

    let long_id = format!("type=read:id={}", "a".repeat(600));
    let metadata = [
        ("valid-id", "type=read:id=abc-123_x.Y+z".to_owned(), Some("abc-123_x.Y+z".to_owned())),
        ("sanitize-id", "type=read:id=*4 2*".to_owned(), Some("42".to_owned())),
        ("empty-id", "type=read:id=* *".to_owned(), Some(String::new())),
        ("id-limit", long_id, Some("a".repeat(512))),
        ("duplicate-id", "type=read:id=first:id=last".to_owned(), Some("last".to_owned())),
        ("duplicate-type", "type=unknown:type=read:ignored=value".to_owned(), Some(String::new())),
        ("unknown-last-type", "type=read:type=unknown".to_owned(), None),
        ("malformed-record", "type=read:missing-equals".to_owned(), None),
    ];
    for (name, request, id) in metadata {
        suite.test(format!("kitty-clipboard/metadata/{name}"), move || {
            let mut k = Kitty::new();
            k.feed(&request);
            let expected = id.map_or_else(String::new, |id| {
                let suffix = if id.is_empty() { String::new() } else { format!(":id={id}") };
                st(&format!("type=read:status=OK{suffix}")) + &st(&format!("type=read:status=DONE{suffix}"))
            });
            assert_eq!(k.take(), expected);
            assert_eq!(k.text(), b"original");
        });
    }

    for length in [65535usize, 65536, 65537] {
        for ending in ["\x07", "\x1b\\"] {
            let name = format!(
                "kitty-clipboard/osc-write-boundary/length-{length}-{}",
                if ending == "\x07" { "bel" } else { "st" }
            );
            suite.test(name, move || {
                let mut k = Kitty::new();
                let prefix = "type=write:id=boundary:padding=";
                k.feed_with(&format!("{prefix}{}", "x".repeat(length - 5 - prefix.len())), ending);
                k.feed_with(&format!("type=wdata:mime={PLAIN};b2s="), ending);
                k.feed_with("type=wdata", ending);
                if length <= 65536 {
                    assert_eq!(k.take(), packet("type=write:status=DONE:id=boundary", b"", ending));
                    assert_eq!(k.text(), b"ok");
                } else {
                    assert_eq!(k.take(), "");
                    assert_eq!(k.text(), b"original");
                }
                k.feed("type=write:id=recovered");
                k.feed(&format!("type=wdata:mime={PLAIN};bmV4dA=="));
                k.feed("type=wdata");
                assert_eq!(k.take(), st("type=write:status=DONE:id=recovered"));
                assert_eq!(k.text(), b"next");
            });
        }
    }

    for length in [1024usize, 65537] {
        for cancel in ["\x18", "\x1a", "\x1b[31m"] {
            let hex: String = cancel.bytes().map(|b| format!("{b:02x}")).collect();
            suite.test(format!("kitty-clipboard/cancelled-osc/length-{length}-cancel-{hex}"), move || {
                let mut k = Kitty::new();
                let prefix = "\x1b]5522;type=write:id=cancelled:padding=";
                let bytes = format!("{prefix}{}", "x".repeat(length - prefix.len() + 2));
                for chunk in bytes.as_bytes().chunks(4093) {
                    k.t.feed(chunk);
                }
                k.t.feed(format!("{cancel}X"));
                assert!(kitty_requests(&mut k.t).is_empty());
                assert_eq!(k.t.x(), 1);
                k.feed(&format!("type=wdata:mime={PLAIN};YmFk"));
                k.feed("type=wdata");
                assert_eq!(k.take(), "");
                assert_eq!(k.text(), b"original");
                k.feed("type=write:id=recovered");
                k.feed(&format!("type=wdata:mime={PLAIN};b2s="));
                k.feed("type=wdata");
                assert_eq!(k.take(), st("type=write:status=DONE:id=recovered"));
                assert_eq!(k.text(), b"ok");
            });
        }
    }
}

fn working_directory(suite: &mut Suite) {
    let cases = [
        ("file-url", "\x1b]7;file:///tmp/project\x07", Some("file:///tmp/project")),
        ("iterm-path", "\x1b]1337;CurrentDir=/tmp/a/../b\x07", Some("file:///tmp/b")),
        ("conemu-path", "\x1b]9;9;/tmp/project\x07", Some("file:///tmp/project")),
        ("reject-http", "\x1b]7;https://example.com\x07", None),
        ("reject-relative", "\x1b]7;../tmp\x07", None),
    ];
    for (name, sequence, expected) in cases {
        suite.test(format!("working-directory/{name}"), move || {
            let mut t = standard();
            t.feed(sequence);
            let reported: Vec<String> = events(&mut t)
                .into_iter()
                .filter_map(|event| if let Event::WorkingDirectory(url) = event { Some(url) } else { None })
                .collect();
            assert_eq!(reported, expected.into_iter().map(str::to_owned).collect::<Vec<_>>());
        });
    }
    suite.test("cwd-change-notification", || {
        let mut s = K::new();
        let mut changes = Vec::new();
        let mut notifications = Vec::new();
        let mut take = |s: &mut K| {
            for event in s.term.take_events() {
                match event {
                    Event::WorkingDirectory(url) => changes.push(url),
                    Event::Notification(n) => notifications.push(n.body),
                    _ => {}
                }
            }
        };
        s.feed(
            "\x1b]7;file://host/a/b\x1b\\\x1b]7;file://host/a/b\x07\x1b]7;file://host/a/c\x07\x1b]6;file://host/x\x07",
        );
        take(&mut s);
        s.reset();
        s.feed("\x1b]7;file://host/a/c\x07");
        s.feed("\x1b]9;9;/x/y z\x1b\\\x1b]9;9;\"/q/r\"\x07\x1b]9;9;C:\\x\x07\x1b]9;9;\x07");
        take(&mut s);
        s.feed("\x1b]9;hello\x07");
        take(&mut s);
        assert_eq!(changes[..3], ["file://host/a/b", "file://host/a/c", "file://host/a/c"]);
        assert_eq!(changes.len(), 5);
        assert!(changes[3].ends_with("/x/y%20z"));
        assert!(changes[4].ends_with("/q/r"));
        assert_eq!(notifications, ["hello"]);
    });
}

fn notification_list(t: &mut T) -> Vec<String> {
    events(t)
        .into_iter()
        .filter_map(|event| match event {
            Event::Notification(n) => {
                let occasion = match n.occasion {
                    NotifyWhen::Always => 0,
                    NotifyWhen::Unfocused => 1,
                    NotifyWhen::Invisible => 2,
                };
                Some(format!("{}|{}|{}|{occasion}|{}", n.title, n.body, n.urgency, u8::from(n.focus)))
            }
            _ => None,
        })
        .collect()
}

fn notifications(suite: &mut Suite) {
    suite.test("osc777-notification", || {
        let mut t = standard();
        t.feed("\x1b]777;notify;Build;Finished\x07");
        assert_eq!(notification_list(&mut t), ["Build|Finished|1|0|1"]);
    });

    let long_id = format!("i={};X", "a".repeat(129));
    let max_id = format!("i={};X", "a".repeat(128));
    let title_limit = [format!("i=a:d=0;{}", "x".repeat(1000)), format!("i=a;{}", "y".repeat(100))];
    let mut eviction: Vec<String> = (0..=10).map(|id| format!("i=id{id}:d=0;T{id}")).collect();
    eviction.extend(["i=id1;".to_owned(), "i=id0;".to_owned()]);
    let owned = |packets: &[&str]| packets.iter().map(|&p| p.to_owned()).collect::<Vec<_>>();
    let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
        ("simple", owned(&[";Hello"]), owned(&["Hello||1|0|1"])),
        ("title-body", owned(&["i=a:d=0;Title", "i=a:p=body;Body"]), owned(&["Title|Body|1|0|1"])),
        ("chunked-title", owned(&["i=a:d=0;Hel", "i=a;lo"]), owned(&["Hello||1|0|1"])),
        ("body-only", owned(&["p=body;Only"]), owned(&["Only||1|0|1"])),
        ("base64", owned(&["e=1;SGVsbG8="]), owned(&["Hello||1|0|1"])),
        ("invalid-base64", owned(&["e=1;***", ";After"]), owned(&["After||1|0|1"])),
        ("options", owned(&["u=2:o=invisible:a=-focus;X"]), owned(&["X||2|2|0"])),
        ("options-across-chunks", owned(&["i=a:d=0:u=0;T", "i=a:o=unfocused;!"]), owned(&["T!||0|1|1"])),
        ("application", owned(&["f=QXBw;X"]), owned(&["App: X||1|0|1"])),
        ("invalid-id", vec!["i=bad id;X".to_owned(), long_id, "i=ok.id_-+;Y".to_owned()], owned(&["Y||1|0|1"])),
        ("maximum-id", vec![max_id], owned(&["X||1|0|1"])),
        ("unsupported-type", owned(&["p=buttons;X", ";Y"]), owned(&["Y||1|0|1"])),
        ("empty", owned(&[";", "i=a:d=0;", "i=a;"]), vec![]),
        ("no-separator", owned(&["Hello"]), vec![]),
        ("interleaved-ids", owned(&["i=a:d=0;A", "i=b:d=0;B", "i=a;1", "i=b;2"]), owned(&["A1||1|0|1", "B2||1|0|1"])),
        ("title-limit", title_limit.to_vec(), vec![format!("{}{}||1|0|1", "x".repeat(1000), "y".repeat(24))]),
        ("pending-eviction", eviction, owned(&["T1||1|0|1"])),
        (
            "multibyte-metadata-keys",
            owned(&["\u{20ac}:i=1;body", "\u{e9};body"]),
            owned(&["body||1|0|1", "body||1|0|1"]),
        ),
    ];
    for (name, packets, expected) in cases {
        suite.test(format!("kitty-notifications/{name}"), move || {
            let mut t = standard();
            let mut replies = String::new();
            for packet in &packets {
                replies += &t.query(format!("\x1b]99;{packet}\x1b\\"));
            }
            assert_eq!(notification_list(&mut t), expected);
            assert_eq!(replies, "");
        });
    }

    suite.test("kitty-notification-query", || {
        let mut t = standard();
        assert_eq!(
            t.query("\x1b]99;i=q:p=?;\x1b\\\x1b]99;p=?;\x07"),
            "\x1b]99;i=q:p=?;p=title,body:a=focus:o=always,unfocused,invisible\x1b\\\x1b]99;i=0:p=?;p=title,body:a=focus:o=always,unfocused,invisible\x1b\\"
        );
        assert!(notification_list(&mut t).is_empty());
    });

    let mut cases: Vec<(String, String, Vec<String>)> = vec![
        ("osc9".into(), "\x1b]9;Build done\x07".into(), vec!["retty|Build done|1|0|1".into()]),
        ("osc9-semicolons".into(), "\x1b]9;a;b\x1b\\".into(), vec!["retty|a;b|1|0|1".into()]),
        ("osc9-empty".into(), "\x1b]9;\x07".into(), vec![]),
        ("osc9-progress".into(), "\x1b]9;4;1;5\x07".into(), vec![]),
        ("osc9-cwd".into(), "\x1b]9;9;/tmp\x07".into(), vec![]),
        ("osc777-title-only".into(), "\x1b]777;notify;Only\x07".into(), vec!["Only||1|0|1".into()]),
        ("osc777-other".into(), "\x1b]777;other;x\x07".into(), vec![]),
    ];
    for value in ["1", "2", "3", "5", "6", "7", "8", "9", "10", "11", "2;hello", "1;500", "11;comment"] {
        cases.push((format!("osc9-conemu-{value}"), format!("\x1b]9;{value}\x07"), vec![]));
    }
    for value in ["1a", "13", "0", "2 files copied"] {
        cases.push((
            format!("osc9-not-conemu-{value}"),
            format!("\x1b]9;{value}\x07"),
            vec![format!("retty|{value}|1|0|1")],
        ));
    }
    for (name, sequence, expected) in cases {
        suite.test(format!("other-notifications/{name}"), move || {
            let mut t = standard();
            t.feed(&sequence);
            assert_eq!(notification_list(&mut t), expected);
        });
    }
}

#[derive(Debug, PartialEq)]
enum Shell {
    Prompt,
    Started(String),
    Finished(Option<u8>),
}

fn shell_events(t: &mut T) -> Vec<Shell> {
    events(t)
        .into_iter()
        .filter_map(|event| match event {
            Event::CommandPrompt => Some(Shell::Prompt),
            Event::CommandStarted { command } => Some(Shell::Started(command)),
            Event::CommandFinished { exit_code } => Some(Shell::Finished(exit_code)),
            _ => None,
        })
        .collect()
}

fn shell_command(command: &str, output: &[&str]) -> String {
    let mut bytes = format!("\x1b]133;A\x07$ \x1b]133;B\x07{command}\r\n\x1b]133;C\x07");
    for line in output {
        bytes += line;
        bytes += "\r\n";
    }
    bytes + "\x1b]133;D;0\x07"
}

fn copied(t: &T) -> String {
    t.term.selected_text(false)
}

fn prompts(suite: &mut Suite) {
    suite.test("prompt-lifecycle", || {
        let mut t = standard();
        t.feed(
            "\x1b]133;A\x07$ \x1b]133;B\x07echo\r\n\x1b]133;C;cmdline_url=echo%20hello\x07output\r\n\x1b]133;D;7\x07",
        );
        assert_eq!(
            shell_events(&mut t),
            [Shell::Prompt, Shell::Prompt, Shell::Started("echo hello".into()), Shell::Finished(Some(7))]
        );
        assert!(t.row_flags(0).contains(retty_terminal::RowFlags::PROMPT_START));
    });

    type Case = (&'static str, &'static str, (usize, usize), Vec<Shell>);
    let cases: [Case; 17] = [
        ("A", "\x1b]133;A\x07", (0, 1), vec![Shell::Prompt]),
        ("N", "\x1b]133;N\x07", (0, 1), vec![Shell::Prompt]),
        ("L", "\x1b]133;L\x07", (0, 1), vec![]),
        ("P", "\x1b]133;P\x07", (5, 0), vec![Shell::Prompt]),
        ("B", "\x1b]133;B\x07", (5, 0), vec![Shell::Prompt]),
        ("I", "\x1b]133;I\x07", (5, 0), vec![Shell::Prompt]),
        ("C", "\x1b]133;C\x07", (5, 0), vec![Shell::Started(String::new())]),
        ("D", "\x1b]133;D\x07", (5, 0), vec![Shell::Finished(None)]),
        ("D-status", "\x1b]133;D;0\x07", (5, 0), vec![Shell::Finished(Some(0))]),
        ("osc9-12", "\x1b]9;12\x07", (0, 1), vec![Shell::Prompt]),
        ("unknown", "\x1b]133;Z\x07", (5, 0), vec![]),
        ("A-options", "\x1b]133;A;aid=42;cl=m;click_events=1;special_key=1;k=i\x07", (0, 1), vec![Shell::Prompt]),
        ("A-unknown-options", "\x1b]133;A;foo=bar;=;;x\x1b\\", (0, 1), vec![Shell::Prompt]),
        ("B-options", "\x1b]133;B;aid=42\x07", (5, 0), vec![Shell::Prompt]),
        ("C-options", "\x1b]133;C;aid=42\x07", (5, 0), vec![Shell::Started(String::new())]),
        ("D-status-options", "\x1b]133;D;7;aid=42\x07", (5, 0), vec![Shell::Finished(Some(7))]),
        ("P-kind", "\x1b]133;P;k=r\x07", (5, 0), vec![Shell::Prompt]),
    ];
    for (name, marker, cursor, expected) in cases {
        suite.test(format!("prompt-markers/{name}"), move || {
            let mut t = standard();
            t.feed(format!("Hello{marker}"));
            assert_eq!(t.cursor(), cursor);
            assert_eq!(shell_events(&mut t), expected);
            t.feed(format!("\x1b[1;1H{marker}"));
            assert_eq!(t.cursor(), (0, 0));
        });
    }

    let seq = "\x1b]133;A\x07$ \x1b]133;B\x07seq\r\n\x1b]133;C\x071\r\n2\r\n3\r\n4\r\n5\r\n6\r\n";
    let prompt = "\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07";
    let all = "1\n2\n3\n4\n5\n6";
    let cases = [
        ("fits", 10, 100, format!("{seq}{prompt}"), all),
        ("running-output-scrolled", 4, 100, seq.to_owned(), all),
        ("finished-output-scrolled", 4, 100, format!("{seq}{prompt}"), all),
        (
            "finished-output-scrolled-further",
            4,
            100,
            format!("{seq}{prompt}\r\n\r\n\r\n\x1b]133;A\x07$ \x1b]133;B\x07"),
            all,
        ),
        ("output-start-trimmed-from-history", 4, 2, format!("{seq}{prompt}"), "2\n3\n4\n5\n6"),
        (
            "output-trimmed-from-history",
            4,
            0,
            format!("{seq}{prompt}\r\n\r\n\r\n\r\n\x1b]133;A\x07$ \x1b]133;B\x07"),
            "",
        ),
        ("full-reset-during-input", 4, 100, format!("{prompt}abc\x1bcNEW"), ""),
        (
            "full-reset-during-input-to-line-end",
            4,
            100,
            "\x1b]133;A\x07$ \x1b]133;I\x07abc\x1bcNEW\r\nx".to_owned(),
            "",
        ),
        ("full-reset-after-output", 4, 100, format!("{seq}{prompt}\x1bcNEW"), ""),
        ("soft-reset-keeps-input", 4, 100, format!("{prompt}abc\x1b[!p"), "abc"),
        ("input-erased-to-line-end", 4, 100, format!("{prompt}abc\x08\x1b[K"), "ab"),
        ("input-ech-inside", 4, 100, format!("{prompt}abc\x1b[2D\x1b[X"), "a c"),
        (
            "input-scrolled",
            4,
            100,
            format!("{prompt}one two three four five six seven eight nine ten eleven"),
            "one two three four five six seven eight nine ten eleven",
        ),
    ];
    for (name, rows, history, bytes, expected) in cases {
        suite.test(format!("prompt-copy-without-selection/{name}"), move || {
            let mut t = T::new(20, rows);
            t.feed(&bytes);
            t.set_history(history);
            assert_eq!(copied(&t), expected);
        });
    }

    let cases = [
        ("dl-below", "\x1b[5;1H\x1b[M", "OUT"),
        ("dl-below-many", "\x1b[4;1H\x1b[3M", "OUT"),
        ("dl-above", "\x1b[1;1H\x1b[M", "OUT"),
        ("dl-output", "\x1b[2;1H\x1b[M", ""),
        ("il-below", "\x1b[5;1H\x1b[L", "OUT"),
        ("il-above", "\x1b[1;1H\x1b[L", "OUT"),
        ("il-above-many", "\x1b[1;1H\x1b[3L", "OUT"),
        ("il-pushes-output-off", "\x1b[1;1H\x1b[8L", ""),
        ("region-lf-below", "\x1b[4;8r\x1b[8;1H\n", "OUT"),
        ("region-su-below", "\x1b[4;8r\x1b[2S", "OUT"),
        ("region-sd-below", "\x1b[4;8r\x1b[2T", "OUT"),
        ("region-su-above-output", "\x1b[1;3r\x1b[S", "OUT"),
        ("sd-screen", "\x1b[2T", "OUT"),
        ("ri-top", "\x1b[1;1H\x1bM", "OUT"),
        ("su-screen", "\x1b[S", "OUT"),
    ];
    for (name, edit, expected) in cases {
        suite.test(format!("prompt-copy-after-line-editing/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed("\x1b]133;A\x07$ \x1b]133;B\x07cmd\r\n\x1b]133;C\x07OUT\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
            assert_eq!(copied(&t), "OUT");
            t.feed(edit);
            assert_eq!(copied(&t), expected);
        });
    }

    let cases = [
        ("dl-below", "\x1b7\x1b[6;1H\x1b[M\x1b8", "ONE\nTWO"),
        ("il-below", "\x1b7\x1b[6;1H\x1b[L\x1b8", "ONE\nTWO"),
        ("il-above", "\x1b7\x1b[1;1H\x1b[L\x1b8", "ONE\nTWO"),
        ("dl-above", "\x1b7\x1b[1;1H\x1b[M\x1b8", "ONE\nTWO"),
        ("ech-first-cell", "\x1b7\x1b[2;1H\x1b[X\x1b8", " NE\nTWO"),
        ("ech-first-cell-cursor-left-there", "\x1b[2;1H\x1b[X", " NE\nTWO"),
        ("el-inside-output", "\x1b7\x1b[2;2H\x1b[K\x1b8", "O\nTWO"),
        ("el-last-row-tail", "\x1b[3;2H\x1b[K", "ONE\nT"),
        ("ed-below", "\x1b[2;3H\x1b[J", "ON"),
    ];
    for (name, edit, expected) in cases {
        suite.test(format!("running-output-copy-after-line-editing/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed("\x1b]133;A\x07$ \x1b]133;B\x07cmd\r\n\x1b]133;C\x07ONE\r\nTWO");
            assert_eq!(copied(&t), "ONE\nTWO");
            t.feed(edit);
            assert_eq!(copied(&t), expected);
        });
    }

    let cases = [
        ("su-inside", "\x1b[?69h\x1b[3;8s\x1b[1;6r\x1b[S", "OUT"),
        ("sd-inside", "\x1b[?69h\x1b[3;8s\x1b[1;6r\x1b[T", "OUT"),
        ("dl-inside", "\x1b[?69h\x1b[3;8s\x1b[1;6r\x1b[1;3H\x1b[M", "OUT"),
        ("su-scrolled-out", "\x1b[?69h\x1b[3;8s\x1b[2;6r\x1b[S", ""),
        ("su-other-columns", "\x1b[?69h\x1b[10;15s\x1b[1;6r\x1b[S", "OUT"),
    ];
    for (name, edit, expected) in cases {
        suite.test(format!("prompt-copy-after-rectangle-scroll/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed("\x1b[2;5H\x1b]133;C\x07OUT\x1b]133;D;0\x07\x1b[8;1H\x1b]133;A\x07$ \x1b]133;B\x07");
            assert_eq!(copied(&t), "OUT");
            t.feed(edit);
            assert_eq!(copied(&t), expected);
        });
    }
    suite.test("semantic-prompt-fresh-line", || {
        let mut t = T::new(10, 10);
        t.feed("Hello\x1b]133;L\x07");
        assert_eq!((t.x(), t.y()), (0, 1));
    });
    suite.test("semantic-prompt-fresh-line-new-prompt", || {
        let mut t = T::new(10, 10);
        t.feed("Hello\x1b]133;A\x07");
        assert_eq!((t.x(), t.y()), (0, 1));
        assert!(prompt_row(&t, 1));
    });
    suite.test("semantic-prompt-prompt-start", || {
        let mut t = T::new(10, 10);
        t.feed("Hello\x1b]133;P\x07");
        assert_eq!((t.x(), t.y()), (5, 0));
    });
    suite.test("semantic-prompt-new-command", || {
        let mut t = T::new(10, 10);
        t.feed("Hello\x1b]133;N\x07");
        assert_eq!((t.x(), t.y()), (0, 1));
        assert!(prompt_row(&t, 1));
    });
    suite.test("semantic-prompt-new-command-at-column-zero", || {
        let mut t = T::new(10, 10);
        t.feed("\x1b]133;N\x07");
        assert_eq!((t.x(), t.y()), (0, 0));
        assert!(prompt_row(&t, 0));
    });
}

fn prompt_rows(t: &T) -> Vec<u64> {
    let mut rows = Vec::new();
    let mut before = u64::MAX;
    while let Some(row) = t.term.previous_prompt(before) {
        rows.insert(0, row);
        before = row;
    }
    rows
}

fn prompt_navigation(suite: &mut Suite) {
    suite.test("prompt-navigation", || {
        let mut t = T::new(20, 4);
        assert_eq!(t.term.previous_prompt(100), None);
        assert_eq!(t.term.next_prompt(0), None);
        assert_eq!(t.term.last_output_rows(), None);
        t.feed(
            shell_command("one", &["out1", "out1b"])
                + &shell_command("two", &["out2"])
                + "\x1b]133;A\x07$ \x1b]133;B\x07",
        );
        assert_eq!(t.history() + t.lines(), 6);
        assert_eq!(prompt_rows(&t), [0, 3, 5]);
        assert_eq!(t.term.previous_prompt(6), Some(5));
        assert_eq!(t.term.previous_prompt(5), Some(3));
        assert_eq!(t.term.previous_prompt(0), None);
        assert_eq!(t.term.next_prompt(0), Some(0));
        assert_eq!(t.term.next_prompt(1), Some(3));
        assert_eq!(t.term.next_prompt(4), Some(5));
        assert_eq!(t.term.next_prompt(6), None);
        assert_eq!(t.term.last_output_rows(), Some((4, 4)));
        t.feed("three\r\n\x1b]133;C\x07partial\r\nmore");
        assert_eq!(t.term.last_output_rows(), Some((6, 7)));
        t.feed("\x1b[?1049h\x1b[2J\x1b]133;A\x07alt");
        assert!(t.term.is_alternate());
        assert_eq!(prompt_rows(&t), [0, 3, 5]);
        assert_eq!(t.term.last_output_rows(), Some((6, 7)));
    });

    let done = "\x1b]133;D;0;aid=7\x07";
    let printf = shell_command("ls", &["a", "b"]) + "\x1b]133;A\x07$ \x1b]133;B\x07printf foo\r\n\x1b]133;C\x07";
    let secondary = "\x1b]133;D;0\x07\x1b]133;P;k=i\x07$ \x1b]133;B\x07";
    type Case = (&'static str, String, Vec<u64>, Option<(u64, u64)>);
    let cases: Vec<Case> = vec![
        (
            "options-on-every-marker",
            format!(
                "\x1b]133;A;aid=7;cl=m;click_events=1;redraw=1\x07$ \x1b]133;B;aid=7\x07one\r\n\x1b]133;C;aid=7\x07out\r\n{done}\x1b]133;A;aid=8;k=i\x07$ \x1b]133;B\x07"
            ),
            vec![0, 2],
            Some((1, 1)),
        ),
        (
            "secondary-prompt-is-not-a-prompt-start",
            format!(
                "\x1b]133;A\x07$ \x1b]133;B\x07for x in a\r\n\x1b]133;A;k=s\x07> \x1b]133;B\x07done\r\n\x1b]133;C\x07out\r\n{done}\x1b]133;A\x07$ \x1b]133;B\x07"
            ),
            vec![0, 3],
            Some((2, 2)),
        ),
        (
            "secondary-P-is-not-a-prompt-start",
            format!(
                "\x1b]133;A\x07\x1b]133;P;k=i\x07$ \x1b]133;B\x07for x in a\r\n\x1b]133;P;k=s\x07> \x1b]133;B\x07done\r\n\x1b]133;C\x07out\r\n{done}\x1b]133;A\x07\x1b]133;P;k=i\x07host\r\n\x1b]133;P;k=s\x07$ \x1b]133;B\x07"
            ),
            vec![0, 3],
            Some((2, 2)),
        ),
        (
            "continuation-prompt-is-not-a-prompt-start",
            format!(
                "\x1b]133;A\x07$ \x1b]133;B\x07echo \\\r\n\x1b]133;A;k=c\x07> \x1b]133;B\x07x\r\n\x1b]133;C\x07x\r\n{done}\x1b]133;A\x07$ \x1b]133;B\x07"
            ),
            vec![0, 3],
            Some((2, 2)),
        ),
        (
            "silent-command-after-output",
            shell_command("ls", &["a", "b"])
                + "\x1b]133;A\x07$ \x1b]133;B\x07true\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07",
            vec![0, 3, 4],
            Some((1, 2)),
        ),
        (
            "only-silent-command",
            "\x1b]133;A\x07$ \x1b]133;B\x07true\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07"
                .to_owned(),
            vec![0, 1],
            None,
        ),
        (
            "output-marked-on-prompt-row",
            "\x1b]133;A\x07$ \x1b]133;B\x07ls\x1b]133;C\x07\r\nout\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07"
                .to_owned(),
            vec![0, 2],
            Some((0, 1)),
        ),
        ("output-without-newline-before-prompt", format!("{printf}foo{secondary}"), vec![0, 3, 4], Some((4, 4))),
        ("silent-command-before-prompt-on-its-row", format!("{printf}{secondary}"), vec![0, 3, 4], Some((1, 2))),
        (
            "silent-command-with-prompt-sp",
            shell_command("ls", &["a", "b"])
                + "\x1b]133;A\x07$ \x1b]133;B\x07true\r\n\x1b]133;C\x07%"
                + &" ".repeat(19)
                + "\r \r\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07",
            vec![0, 3, 4],
            Some((1, 2)),
        ),
        (
            "erased-output-before-prompt-on-its-row",
            format!("{printf}foo\r\x1b[K{secondary}"),
            vec![0, 3, 4],
            Some((1, 2)),
        ),
    ];
    for (name, bytes, prompts, output) in cases {
        suite.test(format!("prompt-navigation-with-options/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed(&bytes);
            assert_eq!(prompt_rows(&t), prompts);
            assert_eq!(t.term.last_output_rows(), output);
        });
    }

    let cases: [(&str, &[usize], usize, Option<usize>); 5] = [
        ("unchanged", &[], 100, Some(6)),
        ("narrow", &[4], 100, Some(6)),
        ("narrow-then-wide", &[4, 20], 100, Some(6)),
        ("wider", &[31], 100, Some(6)),
        ("history-trim", &[], 3, None),
    ];
    for (name, widths, history, prompts) in cases {
        suite.test(format!("prompt-navigation-follows-content/{name}"), move || {
            let mut t = T::new(20, 4);
            t.set_history(history);
            let mut bytes = String::new();
            for i in 1..=5 {
                bytes += &shell_command(&format!("cmd{i}"), &[&format!("out{i}-a"), &format!("out{i}-b")]);
            }
            t.feed(bytes + "\x1b]133;A\x07$ \x1b]133;B\x07");
            for &width in widths {
                t.resize(width, 4);
            }
            let screen = t.term.primary();
            let live = screen.top() + screen.cursor.y as u64;
            let found = prompt_rows(&t);
            let line_text = |row: u64| {
                let trimmed = t.term.primary().grid.trimmed();
                t.row_text((row - trimmed) as usize)
            };
            for &row in &found {
                if row != live {
                    assert!(line_text(row).starts_with("$ c"), "row {row}: {}", line_text(row));
                }
            }
            match prompts {
                Some(count) => assert_eq!(found.len(), count),
                None => assert!(found.len() > 1 && found.len() < 6, "{found:?}"),
            }
            assert_eq!(found.last(), Some(&live));
            for pair in found.windows(2) {
                assert_eq!(t.term.next_prompt(pair[0] + 1), Some(pair[1]));
            }
            let (start, end) = t.term.last_output_rows().unwrap();
            assert!(line_text(start).starts_with("out5"));
            assert_eq!(end, live - 1);
        });
    }
}

fn prompt_click(suite: &mut Suite) {
    let line = "\x1b]133;A;cl=line\x07$ \x1b]133;B\x07";
    let events = "\x1b]133;A;click_events=1\x07$ \x1b]133;B\x07";
    let left = |n: usize| "\x1b[D".repeat(n);
    let right = |n: usize| "\x1b[C".repeat(n);
    let cases: Vec<(&str, String, usize, usize, String)> = vec![
        ("line-left", format!("{line}abcdef"), 0, 4, left(4)),
        ("line-right", format!("{line}abcdef\x1b[5D"), 0, 6, right(3)),
        ("line-past-end", format!("{line}abcdef\x1b[5D"), 0, 15, right(5)),
        ("line-on-prompt", format!("{line}abcdef"), 0, 0, left(6)),
        ("line-same-cell", format!("{line}abcdef\x1b[2D"), 0, 6, String::new()),
        ("line-application-cursor", format!("\x1b[?1h{line}abc"), 0, 2, "\x1bOD".repeat(3)),
        ("line-wide-left", format!("{line}\u{754c}\u{754c}x"), 0, 3, left(3)),
        ("line-wide-right", format!("{line}\u{754c}\u{754c}x\x1b[5D"), 0, 5, right(1)),
        ("line-soft-wrap", format!("{line}{}", "a".repeat(25)), 0, 10, left(17)),
        ("line-below", format!("{line}{}", "a".repeat(25)), 3, 0, String::new()),
        (
            "line-multiline-prompt",
            "\x1b]133;A;cl=line\x07user@host\r\n\x1b]133;P;k=s\x07> \x1b]133;B\x07abc".to_owned(),
            0,
            3,
            left(3),
        ),
        ("line-m", "\x1b]133;A;cl=m\x07$ \x1b]133;B\x07abcdef".to_owned(), 0, 4, left(4)),
        ("line-without-input", "\x1b]133;A;cl=line\x07$ ".to_owned(), 0, 0, String::new()),
        ("events-absolute", format!("out\r\n{events}abc"), 1, 5, "\x1b[<0;6;2M".to_owned()),
        (
            "events-relative",
            "out\r\n\x1b]133;A;click_events=2\x07$ \x1b]133;B\x07abc".to_owned(),
            1,
            5,
            "\x1b[<0;6;1M".to_owned(),
        ),
        (
            "events-relative-cursor-on-earlier-prompt",
            "\x1b]133;A;click_events=2\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07abc\x1b[1;1H".to_owned(),
            2,
            5,
            "\x1b[<0;6;1M".to_owned(),
        ),
        ("events-below-prompt", format!("{events}abc"), 3, 0, "\x1b[<0;1;4M".to_owned()),
        ("events-before-input", "\x1b]133;A;click_events=1\x07$ ".to_owned(), 0, 1, "\x1b[<0;2;1M".to_owned()),
        (
            "events-over-cl",
            "\x1b]133;A;cl=line;click_events=1\x07$ \x1b]133;B\x07ab".to_owned(),
            0,
            0,
            "\x1b[<0;1;1M".to_owned(),
        ),
        ("cl-over-invalid-events", "\x1b]133;A;click_events=3;cl=line\x07$ \x1b]133;B\x07ab".to_owned(), 0, 0, left(2)),
        ("events-history", format!("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n{events}"), 5, 2, "\x1b[<0;3;6M".to_owned()),
        ("no-option", "\x1b]133;A\x07$ \x1b]133;B\x07abc".to_owned(), 0, 0, String::new()),
        ("before-prompt", format!("out\r\n{events}"), 0, 1, String::new()),
        ("during-output", format!("{line}ls\r\n\x1b]133;C\x07out"), 0, 3, String::new()),
        ("after-finish", format!("{line}ls\r\n\x1b]133;C\x07\x1b]133;D;0\x07"), 0, 3, String::new()),
        ("alternate-screen", format!("{line}abc\x1b[?1049h"), 0, 0, String::new()),
        (
            "option-persists",
            format!("{line}ls\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07abc"),
            1,
            2,
            left(3),
        ),
        ("hard-reset", format!("{line}x\x1bc\x1b]133;A\x07$ \x1b]133;B\x07abc"), 0, 2, String::new()),
    ];
    for (name, bytes, row, column, expected) in cases {
        suite.test(format!("prompt-click/{name}"), move || {
            let mut t = standard();
            t.feed(&bytes);
            let point = Point::new(t.term.screen().top() + row as u64, column);
            assert_eq!(String::from_utf8(t.term.prompt_click_input(point)).unwrap(), expected);
        });
    }
}

fn pointer_shapes(suite: &mut Suite) {
    suite.test("pointer-shapes", || {
        let mut t = standard();
        assert_eq!(t.term.pointer_shape(), None);
        t.feed("\x1b]22;pointer\x1b\\");
        assert_eq!(t.term.pointer_shape(), Some("pointer"));
        t.feed("\x1b]22;>wait\x1b\\\x1b]22;>bogus\x1b\\");
        assert_eq!(t.term.pointer_shape(), Some("wait"));
        assert_eq!(t.query("\x1b]22;?pointer,bogus,__current__,__default__\x1b\\"), "\x1b]22;1,0,wait,text\x1b\\");
        t.feed("\x1b]22;<\x1b\\");
        assert_eq!(t.term.pointer_shape(), Some("pointer"));
        t.feed("\x1b]22;=bogus\x1b\\");
        assert_eq!(t.term.pointer_shape(), Some("pointer"));
        t.feed("\x1b[?1049h");
        assert_eq!(t.term.pointer_shape(), None);
        t.feed("\x1b]22;text\x1b\\");
        assert_eq!(t.term.pointer_shape(), Some("text"));
        t.feed("\x1b[?1049l");
        assert_eq!(t.term.pointer_shape(), Some("pointer"));
        t.feed("\x1b]22;<\x1b\\\x1b]22;<\x1b\\");
        assert_eq!(t.term.pointer_shape(), None);
    });
    suite.test("pointer-shape-queries", || {
        let mut s = K::new();
        let send = |s: &mut K, payload: &str| {
            let reply = s.query(format!("\x1b]22;{payload}\x1b\\"));
            reply.strip_prefix("\x1b]22;").and_then(|r| r.strip_suffix("\x1b\\")).map_or(reply.clone(), str::to_owned)
        };
        assert_eq!(send(&mut s, "?__current__"), "0");
        assert_eq!(send(&mut s, "?__default__,__grabbed__,default,ne-resize,crosshair,XXX"), "text,default,1,1,1,0");
        let steps = |s: &mut K, steps: &[(&str, &str)]| {
            for &(payload, expected) in steps {
                assert_eq!(send(s, payload), "", "{payload}");
                assert_eq!(send(s, "?__current__"), expected, "{payload}");
            }
        };
        steps(&mut s, &[("default", "default")]);
        s.reset();
        assert_eq!(send(&mut s, "?__current__"), "0");
        steps(
            &mut s,
            &[
                ("=crosshair", "crosshair"),
                ("<", "0"),
                ("=crosshair", "crosshair"),
                ("", "0"),
                (">help", "help"),
                (">wait", "wait"),
                ("<", "help"),
                ("<", "0"),
                ("default,help", "help"),
                ("<", "0"),
                (">default,help", "help"),
                ("<", "default"),
                ("<", "0"),
                ("=left_ptr", "default"),
                ("=fleur", "all-scroll"),
            ],
        );
    });
}

fn cursor(suite: &mut Suite) {
    for code in 1..=6 {
        suite.test(format!("cursor-styles/{code}"), move || {
            let mut t = standard();
            t.feed(format!("\x1b[{code} q"));
            let shape = match code {
                1 | 2 => CursorShape::Block,
                3 | 4 => CursorShape::Underline,
                _ => CursorShape::Bar,
            };
            assert_eq!(t.term.cursor_style().shape, Some(shape));
            assert_eq!(t.term.cursor_style().blink, Some(code % 2 == 1));
        });
    }

    suite.test("profile-sequence", || {
        let mut t = standard();
        t.feed("\x1b]50;CursorShape=1;BlinkingCursorEnabled=true\x07");
        assert_eq!(t.term.cursor_style().shape, Some(CursorShape::Bar));
        assert_eq!(t.term.cursor_style().blink, Some(true));
        t.feed("\x1b]50;CursorShape=2\x07");
        assert_eq!(t.term.cursor_style().shape, Some(CursorShape::Underline));
        assert_eq!(t.term.cursor_style().blink, Some(true));
        t.feed("\x1b]50;BlinkingCursorEnabled=0;CustomCursorColor=#112233\x07");
        assert_eq!(t.term.cursor_style().shape, Some(CursorShape::Underline));
        assert_eq!(t.term.cursor_style().blink, Some(false));
        assert_eq!(t.term.colors().get(ColorSlot::Cursor), Some(rgb(0x11_2233)));
        t.feed("\x1b]50;CursorShape=9;BlinkingCursorEnabled=maybe;CustomCursorColor=nope\x07");
        assert_eq!(t.term.cursor_style().shape, Some(CursorShape::Underline));
        assert_eq!(t.term.cursor_style().blink, Some(false));
        assert_eq!(t.term.colors().get(ColorSlot::Cursor), Some(rgb(0x11_2233)));
    });

    suite.test("save-cursor-mode", || {
        let mut t = standard();
        t.feed("\x1b[2;3H\x1b[?1048h\x1b[5;6H");
        assert_eq!(t.cursor(), (5, 4));
        t.feed("\x1b[?1048l");
        assert_eq!(t.cursor(), (2, 1));
    });
    suite.test("decscusr", || {
        let mut fresh = T::new(5, 2);
        let initial = cursor_style(&mut fresh);
        let mut t = T::new(5, 2);
        t.csi("3 q");
        t.csi(" q");
        assert_eq!(cursor_style(&mut t), initial);
        t.csi("1 q");
        assert_eq!(cursor_style(&mut t), "\x1bP1$r1 q\x1b\\");
        t.csi("?0 q");
        assert_eq!(cursor_style(&mut t), "\x1bP1$r1 q\x1b\\");
    });
    suite.test("decscusr-with-several-parameters-is-ignored", || {
        let mut t = T::new(5, 2);
        t.csi("4 q");
        t.csi("2;6 q");
        assert_eq!(cursor_style(&mut t), "\x1bP1$r4 q\x1b\\");
    });
    suite.test("decscusr-without-space", || {
        let mut fresh = T::new(5, 2);
        let initial = cursor_style(&mut fresh);
        let mut t = T::new(5, 2);
        t.csi("q");
        assert_eq!(cursor_style(&mut t), initial);
        t.csi("1q");
        assert_eq!(cursor_style(&mut t), initial);
    });
}

fn titles(suite: &mut Suite) {
    suite.test("osc-with-an-empty-command-number-is-ignored", || {
        let mut t = standard();
        t.feed("\x1b]2;kept\x07\x1b];changed\x07");
        assert_eq!(t.term.title(), "kept");
    });
    suite.test("osc-4-stops-at-the-first-invalid-pair", || {
        let mut t = standard();
        t.feed("\x1b]4;2;red;x;blue;1;rgb:f/0/8\x1b\\");
        assert!(t.term.colors().is_overridden(ColorSlot::Indexed(2)));
        assert!(!t.term.colors().is_overridden(ColorSlot::Indexed(1)));
    });
    suite.test("osc-color-with-invalid-utf-8-is-ignored", || {
        let mut t = standard();
        t.feed(b"\x1b]11;red\xff\x1b\\");
        assert!(!t.term.colors().is_overridden(ColorSlot::Background));
        t.feed("\x1b]11;red\x1b\\");
        assert!(t.term.colors().is_overridden(ColorSlot::Background));
    });
    suite.test("osc-8-keeps-a-link-without-a-scheme", || {
        let mut t = T::new(10, 2);
        t.feed("\x1b]8;;notes.txt\x1b\\a\x1b]8;;\x1b\\b");
        assert_eq!(t.link(0, 0), "notes.txt");
        assert_eq!(t.link(1, 0), "");
    });
    suite.test("title-stack", || {
        let mut t = standard();
        t.feed("\x1b]2;one\x07\x1b[22;0t\x1b]2;two\x07\x1b[22;2t\x1b]2;three\x07");
        assert_eq!(t.term.title(), "three");
        t.feed("\x1b[23;0t");
        assert_eq!(t.term.title(), "two");
        t.feed("\x1b[23;2t");
        assert_eq!(t.term.title(), "one");
        events(&mut t);
        t.feed("\x1b[23;0t");
        assert!(!events(&mut t).iter().any(|event| matches!(event, Event::TitleChanged(_))));
        t.feed("\x1b[22;1t\x1b]2;four\x07\x1b[23;1t");
        assert_eq!(t.term.title(), "four");
        events(&mut t);
        t.feed("\x1b[23;0t");
        assert!(!events(&mut t).iter().any(|event| matches!(event, Event::TitleChanged(_))));
        for i in 0..11 {
            t.feed(format!("\x1b]2;t{i}\x07\x1b[22t"));
        }
        for _ in 0..10 {
            t.feed("\x1b[23t");
        }
        assert_eq!(t.term.title(), "t1");
    });
    suite.test("change-window-title-with-invalid-utf-8", || {
        assert_eq!(titles_after(&[b"\x1b]2;abc\x1b\\"]), ["abc"]);
        assert_eq!(titles_after(&[b"\x1b]2;abc\xc0\x1b\\"]), ["abc\u{fffd}"]);
    });
    suite.test("window-title-effect-is-called", || {
        assert_eq!(titles_after(&[b"\x1b]2;Hello World\x1b\\"]), ["Hello World"]);
    });
    suite.test("window-title-effect-not-called-without-callback", || {
        let mut t = T::new(80, 24);
        t.feed("\x1b]2;Hello World\x1b\\Test");
        assert_eq!(t.plain_string(), trim_lines("Test"));
    });
    suite.test("window-title-effect-with-empty-title", || {
        assert_eq!(titles_after(&[b"\x1b]2;\x1b\\"]), [""]);
    });
    suite.test("window-title-not-changed-by-cancelled-osc", || {
        assert_eq!(titles_after(&[b"\x1b]2;before\x07", b"\x1b]2;can\x18", b"\x1b]2;sub\x1a"]), ["before"]);
        let cancelled = b"\x1b]2;can\x18\x1b]2;sub\x1a";
        let mut steps: Vec<&[u8]> = vec![b"\x1b]2;before\x07"];
        steps.extend(cancelled.chunks(1));
        steps.push(b"\x1b]2;after\x1b\\");
        assert_eq!(titles_after(&steps), ["before", "after"]);
    });
}

fn checksums(suite: &mut Suite) {
    let cases = [
        ("cells", "AB", "7;1;1;1;1;2", "\x1bP7!~FF7D\x1b\\"),
        ("whole-screen", "AB", "1;1", "\x1bP1!~FF7D\x1b\\"),
        ("omitted-bottom-right", "AB", "1;1;1;1", "\x1bP1!~FF7D\x1b\\"),
        ("clamped", "AB", "1;1;1;1;99;99", "\x1bP1!~FF7D\x1b\\"),
        ("bold", "\x1b[1mA\x1b[0mB", "1;1;1;1;1;1", "\x1bP1!~FF3F\x1b\\"),
        ("underline-reverse", "\x1b[4;7mA", "1;1;1;1;1;1", "\x1bP1!~FF8F\x1b\\"),
        ("origin", "AB\x1b[2;2r\x1b[?6hC", "1;1;1;1;1;1", "\x1bP1!~FFBD\x1b\\"),
        ("inverted", "AB", "1;1;2;1;1;1", "\x1bP1!~0000\x1b\\"),
    ];
    for (name, setup, request, expected) in cases {
        suite.test(format!("checksum-requests/{name}"), move || {
            let mut t = T::new(3, 2);
            t.query(setup);
            assert_eq!(t.query(format!("\x1b[{request}*y")), expected);
        });
    }
    suite.test("decrqcra-dispatch", || {
        for (body, reply) in [
            ("7;1;2;3;4;5*y", "\x1bP7!~"),
            ("7*y", "\x1bP7!~"),
            ("*y", "\x1bP0!~"),
            ("1;1;2;3*y", "\x1bP1!~"),
            ("1;1;1;1;1;1;1*y", ""),
            ("1;1;1;1;1;1y", ""),
            ("1;1;1;1;1;1\"y", ""),
        ] {
            let mut t = T::new(10, 5);
            let replies = t.query(format!("\x1b[{body}"));
            assert!(
                if reply.is_empty() { replies.is_empty() } else { replies.starts_with(reply) },
                "{body} -> {replies:?}"
            );
        }
    });
    suite.test("decrqcra-enabled", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("hello\x1b[3;1;1;1;1;5*y"), "\x1bP3!~FDEC\x1b\\");
        assert_eq!(t.query("\x1b[1#y\x1b[4;1;1;1;1;5*y"), "\x1bP4!~0214\x1b\\");
        assert_eq!(t.query("\x1bchello\x1b[5;1;1;1;1;5*y"), "\x1bP5!~FDEC\x1b\\");
    });
}

fn progress(suite: &mut Suite) {
    let cases = [
        ("normal", ";1;42", 1, Some(42)),
        ("error", ";2;100", 2, Some(100)),
        ("indeterminate", ";3", 3, None),
        ("clear", ";0", 0, None),
        ("bare-clears", "", 0, None),
    ];
    for (name, value, state, percent) in cases {
        suite.test(format!("progress/{name}"), move || {
            let mut t = standard();
            t.feed(format!("\x1b]9;4{value}\x07"));
            assert_eq!(events(&mut t), [Event::Progress { state, percent }]);
        });
    }

    suite.test("invalid-progress", || {
        let mut t = standard();
        t.feed("\x1b]9;4;1;101\x07\x1b]9;4;5;1\x07\x1b]9;4;1;-1\x07\x1b]9;4;\x07\x1b]9;4;5\x07\x1b]9;4;1;x\x07");
        assert!(events(&mut t).is_empty());
    });
}

fn modes(suite: &mut Suite) {
    let modes =
        [1, 6, 7, 25, 1000, 1002, 1003, 1004, 1006, 2004, 2027, 1005, 1007, 1015, 1016, 1047, 1049, 2026, 2031, 5522];
    for mode in modes.into_iter().chain([5, 12, 45, 1045, 47, 66, 69, 80]) {
        suite.test(format!("mode-reports/{mode}"), move || {
            let mut t = standard();
            assert_eq!(t.query(format!("\x1b[?{mode}h\x1b[?{mode}$p")), format!("\x1b[?{mode};1$y"));
            assert_eq!(t.query(format!("\x1b[?{mode}l\x1b[?{mode}$p")), format!("\x1b[?{mode};2$y"));
        });
    }

    suite.test("decnkm-reports-the-keypad-mode", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b=\x1b[?66$p"), "\x1b[?66;1$y");
        assert_eq!(t.query("\x1b>\x1b[?66$p"), "\x1b[?66;2$y");
        t.feed("\x1b[?66h");
        assert!(t.term.modes().contains(Modes::APP_KEYPAD));
        t.feed("\x1b[?66l");
        assert!(!t.term.modes().contains(Modes::APP_KEYPAD));
    });

    for mode in [4, 20] {
        suite.test(format!("ansi-mode-reports/{mode}"), move || {
            let mut t = standard();
            assert_eq!(t.query(format!("\x1b[{mode}h\x1b[{mode}$p")), format!("\x1b[{mode};1$y"));
            assert_eq!(t.query(format!("\x1b[{mode}l\x1b[{mode}$p")), format!("\x1b[{mode};2$y"));
        });
    }

    suite.test("column-mode-report", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[?3h\x1b[?3$p"), "\x1b[?3;2$y");
        assert_eq!(t.query("\x1b[?40h\x1b[?3h\x1b[?3$p"), "\x1b[?3;1$y");
        assert_eq!(t.query("\x1b[?3l\x1b[?3$p"), "\x1b[?3;2$y");
    });

    suite.test("default-mode-reports", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[?12$p\x1b[?1048$p\x1b[?1001$p"), "\x1b[?12;2$y\x1b[?1048;1$y\x1b[?1001;4$y");
        assert_eq!(t.query("\x1b[?1048l\x1b[?1048$p\x1b[?1001h\x1b[?1001$p"), "\x1b[?1048;1$y\x1b[?1001;4$y");
        assert_eq!(
            t.query("\x1b[1 q\x1b[?12$p\x1b[2 q\x1b[?12$p\x1b[0 q\x1b[?12$p"),
            "\x1b[?12;1$y\x1b[?12;2$y\x1b[?12;2$y"
        );
    });

    suite.test("highlight-mouse-reset-disables-tracking", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[?1000h\x1b[?1001l\x1b[?1000$p"), "\x1b[?1000;2$y");
    });

    suite.test("unknown-mode", || {
        assert_eq!(standard().query("\x1b[?99999$p"), "\x1b[?99999;0$y");
    });

    for mode in [1, 6, 7, 25, 1000, 1004, 2004, 2027] {
        for enabled in [false, true] {
            suite.test(format!("saved-private-modes/{mode}-enabled-{enabled}"), move || {
                let mut t = standard();
                let (set, flip) = if enabled { ('h', 'l') } else { ('l', 'h') };
                let reply =
                    t.query(format!("\x1b[?{mode}{set}\x1b[?{mode}s\x1b[?{mode}{flip}\x1b[?{mode}r\x1b[?{mode}$p"));
                assert_eq!(reply, format!("\x1b[?{mode};{}$y", if enabled { 1 } else { 2 }));
            });
        }
    }

    suite.test("saved-private-modes-reset", || {
        let mut t = standard();
        assert_eq!(
            t.query("\x1b[?1;2004h\x1b[?1;2004s\x1bc\x1b[?1;2004r\x1b[?1$p\x1b[?2004$p"),
            "\x1b[?1;2$y\x1b[?2004;2$y"
        );
    });

    suite.test("shift-escape", || {
        let mut t = standard();
        assert!(!t.term.modes().contains(Modes::MOUSE_SHIFT_CAPTURE));
        t.feed("\x1b[>1s");
        assert!(t.term.modes().contains(Modes::MOUSE_SHIFT_CAPTURE));
        t.feed("\x1b[>2s\x1b[>3s");
        assert!(t.term.modes().contains(Modes::MOUSE_SHIFT_CAPTURE));
        t.feed("\x1b[>0s");
        assert!(!t.term.modes().contains(Modes::MOUSE_SHIFT_CAPTURE));
    });

    suite.test("synchronized-output", || {
        let mut t = standard();
        t.feed("\x1b[?2026h");
        assert!(t.mode(2026));
        t.feed("buffered");
        assert_eq!(t.contents(), "buffered");
        assert_eq!(t.query("\x1b[6n"), "\x1b[1;9R");
        t.feed("\x1b[?2026l");
        assert!(!t.mode(2026));
        let switched: Vec<_> =
            events(&mut t).into_iter().filter(|e| matches!(e, Event::SynchronizedOutput(_))).collect();
        assert_eq!(switched, [Event::SynchronizedOutput(true), Event::SynchronizedOutput(false)]);
    });

    for (name, command) in [("soft-reset", "\x1b[!p"), ("hard-reset", "\x1bc"), ("resize", "")] {
        suite.test(format!("synchronized-output-interrupted/{name}"), move || {
            let mut t = standard();
            t.feed("\x1b[?2026hbuffered");
            if command.is_empty() {
                t.resize(16, 5);
            } else {
                t.feed(command);
            }
            assert!(!t.mode(2026));
            assert!(events(&mut t).contains(&Event::SynchronizedOutput(false)));
        });
    }
    suite.test("dec-set-mode-sm-and-reset-mode-rm", || {
        let mut t = T::new(10, 3);
        t.csi("?6h");
        assert!(t.mode(6));
        t.csi("?6l");
        assert!(!t.mode(6));
        t.csi("6 h");
        assert!(!t.mode(6));
    });
    suite.test("ansi-set-mode-sm-and-reset-mode-rm-with-unknown-value", || {
        let mut t = T::new(10, 3);
        t.csi("6h");
        assert_eq!(t.query("\x1b[6$p"), "\x1b[6;0$y");
        t.csi("6l");
        assert_eq!(t.query("\x1b[6$p"), "\x1b[6;0$y");
    });
    suite.test("decrqm-dispatch", || {
        for (body, reply) in [
            ("4$p", "\x1b[4;"),
            ("?4$p", "\x1b[?4;"),
            ("9999$p", "\x1b[9999;0$y"),
            ("?9999$p", "\x1b[?9999;0$y"),
            ("4p", ""),
            ("?4p", ""),
            ("4!p", ""),
            ("4 p", ""),
            (">4$p", ""),
            ("?4!p", ""),
            ("$p", ""),
            ("?$p", ""),
            ("4;20$p", ""),
            ("?4;7$p", ""),
            ("4:20$p", ""),
        ] {
            let input = format!("\x1b[{body}");
            for split in 0..=input.len() {
                let mut t = T::new(10, 3);
                t.feed(&input[..split]);
                let early = t.replies();
                assert!(split == input.len() || early.is_empty(), "{body} split {split} -> {early:?}");
                t.feed(&input[split..]);
                let replies = early + &t.replies();
                assert!(
                    if reply.is_empty() { replies.is_empty() } else { replies.starts_with(reply) },
                    "{body} -> {replies:?}"
                );
            }
        }
    });
    suite.test("xtshiftescape", || {
        let mut t = T::new(5, 2);
        let captures = |t: &T| t.term.modes().contains(Modes::MOUSE_SHIFT_CAPTURE);
        for (sequences, expected) in [
            (vec![">2s"], false),
            (vec![">1s", ">2s"], true),
            (vec![">s"], false),
            (vec![">1s", ">0s"], false),
            (vec![">1s"], true),
            (vec![">0s", "1 s"], false),
        ] {
            for sequence in &sequences {
                t.csi(sequence);
            }
            assert_eq!(captures(&t), expected, "{sequences:?}");
        }
    });
    suite.test("modes", || {
        let mut t = T::new(80, 24);
        assert!(t.mode(7));
        t.csi("?7l");
        assert!(!t.mode(7));
        t.csi("?7h");
        assert!(t.mode(7));
    });
    suite.test("request-mode-decrqm-with-write-pty-callback", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[?7$p"), "\x1b[?7;1$y");
        t.csi("?7l");
        assert_eq!(t.query("\x1b[?7$p"), "\x1b[?7;2$y");
        assert_eq!(t.query("\x1b[?32775$p"), "\x1b[?32775;0$y");
        assert!(!t.mode(7));
        assert_eq!(t.query("\x1b[?9999$p"), "\x1b[?9999;0$y");
        assert_eq!(t.query("\x1b[?117$p"), "\x1b[?117;4$y");
    });
    suite.test("request-mode-decrqm-ansi-responses", || {
        let mut t = T::new(80, 24);
        for mode in ["2", "4", "12", "20"] {
            for enabled in [false, true, false] {
                t.csi(format!("{mode}{}", if enabled { 'h' } else { 'l' }));
                let query = format!("\x1b[{mode}$p");
                let expected = format!("\x1b[{mode};{}$y", if enabled { 1 } else { 2 });
                for split in 0..=query.len() {
                    t.replies();
                    t.feed(&query[..split]);
                    let early = t.replies();
                    assert!(split == query.len() || early.is_empty(), "{query:?} split {split}");
                    t.feed(&query[split..]);
                    assert_eq!(early + &t.replies(), expected, "{query:?} split {split} enabled {enabled}");
                }
            }
        }
        t.csi("2l");
        t.feed("\x1b[4h\x1b[?4l");
        assert_eq!(t.query("\x1b[4$p"), "\x1b[4;1$y");
        assert_eq!(t.query("\x1b[?4$p"), "\x1b[?4;2$y");
        assert_eq!(t.query("\x1b[9999$p"), "\x1b[9999;0$y");
        assert_eq!(t.query("\x1b[1$p"), "\x1b[1;4$y");
        assert_eq!(t.query("\x1b[19$p"), "\x1b[19;4$y");
    });
}

fn reports(suite: &mut Suite) {
    let primary = "\x1b[?62;1;4c";
    let cases = [
        ("primary", "\x1b[c", primary.to_owned()),
        ("primary-zero", "\x1b[0c", primary.to_owned()),
        ("decid", "\x1bZ", primary.to_owned()),
        ("vt52-identify", "\x1b[?2l\x1bZ", "\x1b/Z".to_owned()),
        ("secondary", "\x1b[>c", "\x1b[>1;115;0c".to_owned()),
        ("secondary-zero", "\x1b[>0c", "\x1b[>1;115;0c".to_owned()),
        ("tertiary", "\x1b[=c", "\x1bP!|7E4B4445\x1b\\".to_owned()),
        ("extended-cursor", "\x1b[3;4H\x1b[?6n", "\x1b[?3;4;1R".to_owned()),
        ("text-area-pixels", "\x1b[14t", "\x1b[4;96;160t".to_owned()),
        ("cell-pixels", "\x1b[16t", "\x1b[6;16;8t".to_owned()),
        ("text-area-cells", "\x1b[18t", "\x1b[8;6;20t".to_owned()),
        ("screen-cells", "\x1b[19t", "\x1b[9;6;20t".to_owned()),
        ("modify-other-keys-default", "\x1b[?4m", "\x1b[>4;0m".to_owned()),
        ("modify-other-keys-set", "\x1b[>4;2m\x1b[?4m", "\x1b[>4;2m".to_owned()),
        ("modify-other-keys-reset", "\x1b[>4;2m\x1b[>4;0m\x1b[?4m", "\x1b[>4;0m".to_owned()),
        ("sixel-colors", "\x1b[?1;1S", "\x1b[?1;0;256S".to_owned()),
        ("sixel-colors-max", "\x1b[?1;4S", "\x1b[?1;0;256S".to_owned()),
        ("sixel-geometry-max", "\x1b[?2;4S", "\x1b[?2;0;16384;16384S".to_owned()),
        ("visibility", "\x1b[?998n", "\x1b[?999;1n".to_owned()),
    ];
    for (name, query, reply) in cases {
        suite.test(format!("device-reports/{name}"), move || {
            let mut t = standard();
            t.term.set_cell_pixels(8, 16);
            assert_eq!(t.query(query), reply);
            assert_eq!(t.contents(), "");
        });
    }

    suite.test("primary-device-attributes-with-a-nonzero-parameter", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[6c\x1b[1c"), "");
    });
    suite.test("dcs-with-two-intermediates-is-ignored", || {
        let mut t = standard();
        assert_eq!(t.query("\x1bP$$qm\x1b\\"), "");
        assert_eq!(t.query("\x1bP$qm\x1b\\"), "\x1bP1$r0m\x1b\\");
    });
    suite.test("terminal-version", || {
        let mut t = standard();
        t.term.set_version("1.2.3");
        assert_eq!(t.query("\x1b[>q"), "\x1bP>|retty 1.2.3\x1b\\");
        t.term.set_version("unknown");
        assert_eq!(t.query("\x1b[>0q"), "\x1bP>|retty unknown\x1b\\");
    });

    type Case = (&'static str, &'static str, Option<(u16, u16)>);
    let cases: [Case; 6] = [
        ("both", "\x1b[8;12;30t", Some((12, 30))),
        ("rows-only", "\x1b[8;12t", Some((12, 0))),
        ("columns-only", "\x1b[8;;30t", Some((0, 30))),
        ("no-size", "\x1b[8t", Some((0, 0))),
        ("rows-after-three-params", "\x1b[8;12;30t\x1b[8;14t", Some((14, 0))),
        ("extra-params", "\x1b[8;12;30;1t", None),
    ];
    for (name, sequence, request) in cases {
        suite.test(format!("window-resize-request/{name}"), move || {
            let mut t = T::new(20, 8);
            t.feed(format!("{sequence}x"));
            assert_eq!((t.columns(), t.lines()), (20, 8));
            assert_eq!(t.row_text(0).trim(), "x");
            let last = events(&mut t)
                .into_iter()
                .filter_map(|event| match event {
                    Event::ResizeRequest { rows, columns } => Some((rows, columns)),
                    _ => None,
                })
                .next_back();
            assert_eq!(last, request);
            assert_eq!(t.query("\x1b[18t"), "\x1b[8;8;20t");
        });
    }

    suite.test("in-band-resize-reports", || {
        let mut t = standard();
        t.term.set_cell_pixels(8, 16);
        t.resize(21, 7);
        assert_eq!(t.replies(), "");
        assert_eq!(t.query("\x1b[?2048h"), "\x1b[48;7;21;112;168t");
        assert_eq!(t.query("\x1b[?2048$p"), "\x1b[?2048;1$y");
        t.resize(30, 5);
        assert_eq!(t.replies(), "\x1b[48;5;30;80;240t");
        t.resize(30, 5);
        assert_eq!(t.replies(), "");
        t.term.set_cell_pixels(10, 20);
        assert_eq!(t.replies(), "\x1b[48;5;30;100;300t");
        t.query("\x1b[?1049h");
        t.resize(30, 6);
        assert_eq!(t.replies(), "\x1b[48;6;30;120;300t");
        assert_eq!(t.query("\x1b[?2048l\x1b[?2048$p"), "\x1b[?2048;2$y");
        t.resize(30, 7);
        assert_eq!(t.replies(), "");
        t.query("\x1b[?2048h\x1bc");
        t.resize(30, 8);
        assert_eq!(t.replies(), "");
    });
    suite.test("send-report-with-csi-t", || {
        for (request, prefix) in [("14t", "\x1b[4;"), ("16t", "\x1b[6;"), ("18t", "\x1b[8;"), ("19t", "\x1b[9;")] {
            let mut t = T::new(10, 5);
            assert!(t.query(format!("\x1b[{request}")).starts_with(prefix), "{request}");
        }
    });
    suite.test("csi-8-t-resize-window", || {
        let mut t = T::new(10, 5);
        for request in ["8;40;120t", "8;;100t", "8;30t", "8t", "8;30;100;1t"] {
            t.csi(request);
        }
        assert_eq!(resize_requests(&mut t), [(40, 120), (0, 100), (30, 0), (0, 0)]);
    });
    suite.test("ignores-query-actions", || {
        let mut t = T::new(80, 24);
        t.feed("\x1b[c\x1b[5n\x1b[6n\x1b]4;0;?\x1b\\\x1b]21;foreground=?\x1b\\\x1b]52;c;%%%invalid-base64%%%\x1b\\\x1b_Ga=p,i=999\x1b\\");
        t.feed("Test");
        assert_eq!(t.plain_string(), trim_lines("Test"));
    });
    suite.test("resize-window-effect-callback", || {
        let mut t = T::new(80, 24);
        t.csi("8;30;100t");
        assert_eq!(resize_requests(&mut t), [(30, 100)]);
        t.csi("8;;120t");
        assert_eq!(resize_requests(&mut t), [(0, 120)]);
        assert_eq!((t.columns(), t.lines()), (80, 24));
    });
    suite.test("kitty-keyboard-query", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[?u"), "\x1b[?0u");
        t.csi(">1u");
        assert_eq!(t.query("\x1b[?u"), "\x1b[?1u");
    });
    suite.test("xtversion-default", || {
        let mut t = T::new(80, 24);
        let reply = t.query("\x1b[>0q");
        assert!(reply.starts_with("\x1bP>|") && reply.ends_with("\x1b\\") && reply.len() > 6, "{reply:?}");
    });
    suite.test("size-report-csi-14-t-with-effect", || {
        let mut t = T::new(80, 24);
        assert_eq!(sized(&mut t, 9, 18).query("\x1b[14t"), "\x1b[4;432;720t");
    });
    suite.test("size-report-csi-16-t-with-effect", || {
        let mut t = T::new(80, 24);
        assert_eq!(sized(&mut t, 9, 18).query("\x1b[16t"), "\x1b[6;18;9t");
    });
    suite.test("size-report-csi-18-t-with-effect", || {
        let mut t = T::new(80, 24);
        assert_eq!(sized(&mut t, 9, 18).query("\x1b[18t"), "\x1b[8;24;80t");
    });
    suite.test("size-report-csi-19-t-with-effect", || {
        let mut t = T::new(80, 24);
        assert_eq!(sized(&mut t, 9, 18).query("\x1b[19t"), "\x1b[9;24;80t");
    });
    suite.test("size-report-csi-21-t-title-disabled-by-default", || {
        let mut t = T::new(80, 24);
        t.feed("\x1b]2;My Title\x1b\\");
        assert_eq!(t.query("\x1b[21t"), "");
    });
    suite.test("mode-2048-enable-reports-current-geometry-and-disable-is-silent", || {
        let mut t = T::new(80, 24);
        sized(&mut t, 8, 16);
        let report = "\x1b[48;24;80;384;640t";
        assert_eq!(t.query("\x1b[?2048h\x1b[?2048h"), report.repeat(2));
        assert_eq!(t.query("\x1b[?2048l"), "");
        assert!(!t.mode(2048));
    });
    suite.test("resize-reports-mode-2048-geometry", || {
        let mut t = T::new(80, 24);
        sized(&mut t, 9, 18);
        t.set(2048, true);
        t.replies();
        t.resize(100, 40);
        assert_eq!(t.replies(), "\x1b[48;40;100;720;900t");
    });
    suite.test("resize-suppresses-mode-2048-reports", || {
        let mut t = T::new(80, 24);
        sized(&mut t, 9, 18);
        t.resize(80, 24);
        assert_eq!(t.replies(), "");
        t.set(2048, true);
        t.replies();
        t.resize(80, 24);
        assert_eq!(t.replies(), "");
    });
    suite.test("enquiry-no-effect", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x05"), "");
    });
    suite.test("device-status-operating-status", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[5n"), "\x1b[0n");
    });
    suite.test("device-status-cursor-position", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[6n"), "\x1b[1;1R");
        assert_eq!(t.query("\x1b[5;10H\x1b[6n"), "\x1b[5;10R");
    });
    suite.test("device-status-cursor-position-with-origin-mode", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[5;20r\x1b[?6h\x1b[3;5H\x1b[6n"), "\x1b[3;5R");
    });
    suite.test("device-status-extended-cursor-position", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[5;3H\x1b[?6n"), "\x1b[?5;3;1R");
    });
    suite.test("device-status-extended-cursor-position-with-origin-mode", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[5;20r\x1b[?6h\x1b[3;5H\x1b[?6n"), "\x1b[?3;5;1R");
    });
    suite.test("cursor-position-report-origin-mode", || {
        let mut s = K::sized(10, 10, 5);
        for top in [1, 3] {
            for origin in [false, true] {
                s.feed(format!("\x1b[{top};8r\x1b[?6{}", if origin { 'h' } else { 'l' }));
                for row in [1, 4] {
                    s.feed(format!("\x1b[{row};5H"));
                    for marker in ["", "?"] {
                        let page = if marker.is_empty() { "" } else { ";1" };
                        assert_eq!(s.query(format!("\x1b[{marker}6n")), format!("\x1b[{marker}{row};5{page}R"));
                    }
                }
            }
        }
        s.feed("\x1b[3;8r\x1b[?6h\x1b[99;5H");
        assert_eq!(s.query("\x1b[6n"), "\x1b[6;5R");
        s.feed("\x1b[6;10Hx");
        assert_eq!(s.query("\x1b[6n"), "\x1b[6;10R");
        s.feed("\x1b[2;10Hx");
        assert_eq!(s.query("\x1b[6n"), "\x1b[2;10R");
        s.feed("\x1b[?6l\x1b[10;10Hx");
        assert_eq!(s.query("\x1b[6n"), "\x1b[10;10R");
    });
}

fn host_state(suite: &mut Suite) {
    suite.test("color-scheme-reports", || {
        let mut t = standard();
        t.term.set_dark_theme(true);
        assert_eq!(t.query("\x1b[?996n"), "\x1b[?997;1n");
        t.term.set_dark_theme(false);
        assert_eq!(t.replies(), "");
        assert_eq!(t.query("\x1b[?996n"), "\x1b[?997;2n");
        assert_eq!(t.query("\x1b[?2031h"), "");
        t.term.set_dark_theme(true);
        assert_eq!(t.replies(), "\x1b[?997;1n");
        t.term.set_dark_theme(true);
        assert_eq!(t.replies(), "");
        t.term.set_dark_theme(false);
        assert_eq!(t.replies(), "\x1b[?997;2n");
        t.feed("\x1b[?2031l");
        t.term.set_dark_theme(true);
        assert_eq!(t.replies(), "");
        assert_eq!(t.query("\x1b[?996n"), "\x1b[?997;1n");
        t.query("\x1b[?2031h\x1bc");
        t.term.set_dark_theme(false);
        assert_eq!(t.replies(), "");
    });

    suite.test("visibility-reports", || {
        let mut t = standard();
        assert_eq!(t.query("\x1b[?2033$p"), "\x1b[?2033;2$y");
        t.term.set_visible(false);
        assert_eq!(t.replies(), "");
        assert_eq!(t.query("\x1b[?998n"), "\x1b[?999;2n");
        assert_eq!(t.query("\x1b[?2033h\x1b[?2033$p"), "\x1b[?999;2n\x1b[?2033;1$y");
        t.term.set_visible(false);
        assert_eq!(t.replies(), "");
        t.term.set_visible(true);
        assert_eq!(t.replies(), "\x1b[?999;1n");
        assert_eq!(t.query("\x1b[?2033h"), "\x1b[?999;1n");
        assert_eq!(t.query("\x1b[?2033l\x1b[?2033$p"), "\x1b[?2033;2$y");
        t.term.set_visible(false);
        assert_eq!(t.replies(), "");
        t.query("\x1b[?2033h\x1bc");
        t.term.set_visible(true);
        assert_eq!(t.replies(), "");
    });
    suite.test("render-hold-effect-fires-on-synchronized-output-transitions-only", || {
        let mut t = T::new(80, 24);
        let held = |t: &mut T| -> Vec<bool> {
            t.term
                .take_events()
                .into_iter()
                .filter_map(|event| match event {
                    Event::SynchronizedOutput(on) => Some(on),
                    _ => None,
                })
                .collect()
        };
        t.feed("\x1b[?2026l");
        assert!(held(&mut t).is_empty());
        t.feed("\x1b[?2026hA\x1b[?2026hB\x1b[?2026l\x1b[?2026l");
        assert_eq!(held(&mut t), [true, false]);
        t.feed("\x1b[?2026s\x1b[?2026h\x1b[?2026r\x1b[?2026r");
        assert_eq!(held(&mut t), [true, false]);
        assert!(!t.mode(2026));
        t.feed("\x1b[?2026h\x1bc\x1bc");
        assert_eq!(held(&mut t), [true, false]);
        t.feed("\x1b[?2026h");
        t.resize(80, 24);
        t.resize(80, 24);
        assert_eq!(held(&mut t), [true, false]);
    });
    suite.test("bell-effect-callback", || {
        let mut t = T::new(80, 24);
        let bells = |t: &mut T| t.term.take_events().into_iter().filter(|event| *event == Event::Bell).count();
        t.feed("\x07AfterBell");
        assert_eq!(t.plain_string(), "AfterBell");
        assert_eq!(bells(&mut t), 1);
        t.feed("\x07\x07");
        assert_eq!(bells(&mut t), 2);
    });
}

fn status_strings(suite: &mut Suite) {
    let cases = [
        ("default-sgr", "", "m", "1$r0m"),
        ("styled-sgr", "\x1b[1;3;4:3m", "m", "1$r0;1;3;4:3m"),
        ("steady-underline-cursor", "\x1b[4 q", " q", "1$r4 q"),
        ("blinking-bar-cursor", "\x1b[5 q", " q", "1$r5 q"),
        ("vertical-margins", "\x1b[2;5r", "r", "1$r2;5r"),
        ("horizontal-margins", "\x1b[?69h\x1b[3;8s", "s", "1$r3;8s"),
        ("disabled-horizontal-margins", "", "s", "0$r"),
        ("dec-protection", "\x1b[1\"q", "\"q", "1$r1\"q"),
        ("dec-protection-off", "\x1b[1\"q\x1b[0\"q", "\"q", "1$r0\"q"),
        ("no-protection", "", "\"q", "1$r0\"q"),
        ("iso-protection", "\x1bV", "\"q", "1$r0\"q"),
        ("unknown-setting", "", "unknown", "0$r"),
    ];
    for (name, setup, query, response) in cases {
        suite.test(format!("decrqss/{name}"), move || {
            for chunk in [1, 7, 64] {
                let mut t = standard();
                t.query(format!("keep{setup}\x1b[3;4H"));
                let contents = t.contents();
                let request = format!("\x1bP$q{query}\x1b\\");
                for part in request.as_bytes().chunks(chunk) {
                    t.feed(part);
                }
                assert_eq!(t.replies(), format!("\x1bP{response}\x1b\\"));
                assert_eq!(t.contents(), contents);
                assert_eq!(t.cursor(), (3, 2));
            }
        });
    }

    let styles = [
        ("ansi", "1;3;4;31;44"),
        ("bright", "2;7;9;53;91;104"),
        ("indexed", "4:2;38:5:123;48:5:45;58:5:210"),
        ("rgb", "4:3;38:2::12:34:56;48:2::78:90:123;58:2::45:67:89"),
        ("reset", "1;3;4;31;44;0"),
    ];
    for (name, style) in styles {
        suite.test(format!("decrqss-sgr-round-trip/{name}"), move || {
            let mut source = standard();
            let reply = source.query(format!("\x1b[{style}mX\x1bP$qm\x1b\\"));
            let sgr = reply.strip_prefix("\x1bP1$r").and_then(|r| r.strip_suffix("m\x1b\\")).unwrap();
            let mut restored = standard();
            restored.feed(format!("\x1b[{sgr}mX"));
            let (a, b) = (source.at(0, 0), restored.at(0, 0));
            assert_eq!(restored.text(b), "X");
            assert_eq!((b.fg, b.bg, b.flags), (a.fg, a.bg, a.flags));
            assert_eq!(
                restored.term.extra(&b).map(|e| e.underline_color),
                source.term.extra(&a).map(|e| e.underline_color)
            );
        });
    }

    let cases = [
        ("terminal-name", "544e", "\x1bP1+r544E=787465726D2D323536636F6C6F72\x1b\\"),
        ("color-count", "436f", "\x1bP1+r436F=323536\x1b\\"),
        ("rgb", "524742", "\x1bP1+r524742=38\x1b\\"),
        ("boolean", "5463", "\x1bP1+r5463\x1b\\"),
        ("uppercase-hex", "436F", "\x1bP1+r436F=323536\x1b\\"),
        ("unknown", "6e6f7065", "\x1bP0+r6E6F7065\x1b\\"),
        ("odd-hex", "436f0", ""),
        ("invalid-hex", "43zz6f", ""),
        ("mixed-list", "5463;6e6f7065;436f", "\x1bP1+r5463\x1b\\\x1bP0+r6E6F7065\x1b\\\x1bP1+r436F=323536\x1b\\"),
    ];
    for (name, query, expected) in cases {
        suite.test(format!("xtgettcap/{name}"), move || {
            for chunk in [1, 3, 64] {
                let mut t = standard();
                t.feed("keep");
                let request = format!("\x1bP+q{query}\x1b\\");
                for part in request.as_bytes().chunks(chunk) {
                    t.feed(part);
                }
                assert_eq!(t.replies(), expected);
                assert_eq!(t.contents(), "keep");
                assert_eq!(t.x(), 4);
            }
        });
    }
    suite.test("decrqss-responses", || {
        let mut t = T::new(80, 24);
        assert_eq!(t.query("\x1b[1m\x1bP$qm\x1b\\"), "\x1bP1$r0;1m\x1b\\");
        assert_eq!(t.query("\x1b[0;53m\x1bP$qm\x1b\\"), "\x1bP1$r0;53m\x1b\\");
        assert_eq!(
            t.query("\x1b[0;1;3;4:3;38;5;100;48;2;1;2;3m\x1bP$qm\x1b\\"),
            "\x1bP1$r0;1;3;4:3;38:5:100;48:2::1:2:3m\x1b\\"
        );
        t.feed("\x1b[0;53m");
        assert_eq!(t.query("\x1bP$qfoo\x1b\\"), "\x1bP0$r\x1b\\");
        assert_eq!(t.query("\x1bP$qm\x1b\\"), "\x1bP1$r0;53m\x1b\\");
    });
    suite.test("xtgettcap-responses", || {
        let mut t = T::new(80, 24);
        let co = "436F";
        let am = "616D";
        let colors = "323536";
        assert_eq!(t.query(format!("\x1bP+q{}\x1b\\", co)), format!("\x1bP1+r{}={}\x1b\\", co, colors));
        assert_eq!(t.query(format!("\x1bP+q{}\x1b\\", am)), format!("\x1bP1+r{}\x1b\\", am));
        assert_eq!(t.query("\x1bP+q616d;436f\x1b\\"), format!("\x1bP1+r{}\x1b\\\x1bP1+r{}={}\x1b\\", am, co, colors));
        assert_eq!(t.query("\x1bP+qWHO;5;GG\x1b\\"), "");
    });
}

fn resets(suite: &mut Suite) {
    suite.test("reset-tab-stops", || {
        let mut t = T::new(40, 3);
        t.feed("\x1b[3g\x1b[1;6H\x1bH\x1b[1;1H\t");
        assert_eq!(t.x(), 5);
        t.feed("\x1b[?5W\x1b[1;1H\t");
        assert_eq!(t.x(), 8);
        t.feed("\t\t");
        assert_eq!(t.x(), 24);
    });

    suite.test("soft-reset-state", || {
        let mut t = T::new(10, 6);
        t.feed("keep\x1b[?69h\x1b[3;8s\x1b[2;5r\x1b[?6h\x1b[4h\x1b[?7l\x1b[?25l\x1b[31;1m\x1b[2;2H");
        let cursor = t.cursor();
        t.feed("\x1b[!p");
        assert_eq!(t.row_text(0).trim(), "keep");
        assert_eq!(t.cursor(), cursor);
        let margins = t.term.margins();
        assert_eq!((margins.top, margins.bottom, margins.left, margins.right), (0, 5, 0, 9));
        let modes = t.term.modes();
        assert!(!modes.contains(Modes::LEFT_RIGHT_MARGINS));
        assert!(!modes.contains(Modes::ORIGIN));
        assert!(!modes.contains(Modes::INSERT));
        assert!(modes.contains(Modes::WRAP));
        assert!(modes.contains(Modes::CURSOR_VISIBLE));
        t.feed("X");
        let cell = t.at(cursor.0, cursor.1);
        assert_eq!(cell.fg, retty_terminal::Color::Default);
        assert!(!cell.flags.contains(retty_terminal::Flags::BOLD));
    });

    suite.test("soft-reset-saved-cursor-and-charset", || {
        let mut t = standard();
        t.feed("\x1b[3;4H\x1b[31;1m\x1b7\x1b(0\x1b[1\"q\x1b[!p\x1b8q");
        let cell = t.at(0, 0);
        assert_eq!(t.text(cell), "q");
        assert_eq!(cell.fg, retty_terminal::Color::Default);
        assert!(!cell.flags.contains(retty_terminal::Flags::BOLD));
        assert!(!t.protected_pen());
        assert_eq!(t.y(), 0);
    });

    suite.test("soft-reset-keeps-bracketed-paste", || {
        let mut t = standard();
        t.feed("\x1b[?2004h\x1b[!p");
        assert!(t.term.modes().contains(Modes::BRACKETED_PASTE));
        t.feed("\x1bc");
        assert!(!t.term.modes().contains(Modes::BRACKETED_PASTE));
    });
}

fn text(suite: &mut Suite) {
    suite.test("bell", || {
        let mut t = standard();
        t.feed("a\x07b");
        assert_eq!(events(&mut t), [Event::Bell]);
        assert_eq!(t.contents(), "ab");
    });

    suite.test("dec-special-graphics", || {
        let mut t = standard();
        t.feed("\x1b(0lqk\x1b(Babc");
        assert_eq!(t.contents(), "\u{250c}\u{2500}\u{2510}abc");
    });

    suite.test("repeat-last-character", || {
        let mut t = standard();
        t.feed("X\x1b[4b");
        assert_eq!(t.contents(), "XXXXX");
    });

    suite.test("alignment-pattern", || {
        let mut t = T::new(5, 3);
        t.feed("\x1b#8");
        for row in 0..3 {
            assert_eq!(t.row_text(row), "EEEEE");
        }
    });

    suite.test("reverse-screen-mode", || {
        let mut t = standard();
        assert!(!t.term.modes().contains(Modes::REVERSE_VIDEO));
        t.feed("\x1b[?5h");
        assert!(t.term.modes().contains(Modes::REVERSE_VIDEO));
        t.feed("\x1b[?5l");
        assert!(!t.term.modes().contains(Modes::REVERSE_VIDEO));
    });
}
