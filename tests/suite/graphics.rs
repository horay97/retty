use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use retty_terminal::{Image, Source};
use retty_tests::encode::{base64, png, png_pixels, zlib};
use retty_tests::term::{T, pixel};

use crate::fixtures::*;
use crate::support::Suite;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const SIXEL_GREEN: [u8; 4] = [0x33, 0xcc, 0x33, 255];
const SIXEL_BLUE: [u8; 4] = [0x33, 0x33, 0xcc, 255];
const QUOTA: u64 = 320 * 1024 * 1024;

pub fn register(suite: &mut Suite) {
    suite.area("graphics", |suite| {
        sixel(suite);
        placements(suite);
        kitty(suite);
        kitty_files(suite);
        scrolling(suite);
        iterm(suite);
        quota(suite);
    });
}

fn cases<D: Send + 'static>(suite: &mut Suite, name: &str, cases: Vec<(&str, D)>, body: fn(D)) {
    for (tag, data) in cases {
        suite.test(format!("{name}/{tag}"), move || body(data));
    }
}

fn fixture(columns: usize, rows: usize) -> T {
    let mut t = T::new(columns, rows);
    t.term.set_cell_pixels(8, 16);
    t
}

fn standard() -> T {
    fixture(20, 6)
}

fn decode_with(introducer: &str, input: &[u8]) -> Option<Image> {
    let mut t = standard();
    t.feed([introducer.as_bytes(), input, b"\x1b\\"].concat());
    assert!(t.placements().len() <= 1);
    t.placements().last().map(|p| p.image.clone())
}

fn decode(input: &[u8]) -> Option<Image> {
    decode_with("\x1bPq", input)
}

fn size(image: &Image) -> (u32, u32) {
    (image.width(), image.height())
}

/// A sixel image of one colour, given in percent.
fn solid_sixel(width: u32, height: u32, (r, g, b): (u8, u8, u8)) -> String {
    let mut out = format!("\x1bPq\"1;1;{width};{height}#1;2;{r};{g};{b}#1");
    let mut left = height;
    while left > 0 {
        let rows = left.min(6);
        out.push_str(&format!("!{width}{}", char::from(0x3f + ((1u8 << rows) - 1))));
        left -= rows;
        if left > 0 {
            out.push('-');
        }
    }
    out.push_str("\x1b\\");
    out
}

fn inline(options: &str, data: &[u8]) -> String {
    format!("\x1b]1337;File=inline=1;doNotMoveCursor=1;{options}:{}\x1b\\", base64(data))
}

fn kitty_ids(t: &T) -> String {
    let ids: Vec<String> =
        (1..=3).filter(|&id| t.placement(Source::Kitty, id, None).is_some()).map(|id| id.to_string()).collect();
    ids.join(" ")
}

fn split_command(command: &str) -> (&str, &str) {
    command.split_once('|').unwrap_or(("", command))
}

fn sixel(suite: &mut Suite) {
    suite.area("sixel", |suite| {
        cases(suite, "bits", (0..64u8).map(|bits| ("bits", bits)).collect(), |bits| {
            let image = decode(&[b'?' + bits]);
            assert_eq!(image.is_some(), bits != 0, "{bits}");
            let Some(image) = image else { return };
            let height = 8 - bits.leading_zeros();
            assert_eq!(size(&image), (1, height), "{bits}");
            for y in 0..height {
                let expected = if bits & (1 << y) != 0 { SIXEL_GREEN } else { BLACK };
                assert_eq!(image.pixel(0, y), expected, "{bits} {y}");
            }
        });
        cases(suite, "palette", (0..256u32).map(|index| ("color", index)).collect(), |index| {
            let image = decode(format!("#{index};2;100;0;0~").as_bytes()).unwrap();
            assert_eq!(image.pixel(0, 0), RED, "{index}");
        });
        suite.test("repeat and bands", || {
            let image = decode(b"!3~-~").unwrap();
            for x in 0..3 {
                assert_eq!(image.pixel(x, 0), SIXEL_GREEN);
            }
            assert_eq!(image.pixel(0, 6), SIXEL_GREEN);
            assert_eq!(image.pixel(1, 6), BLACK);
        });
        suite.test("abort and reuse", || {
            let mut t = standard();
            t.feed("\x1bPq~\x18");
            assert!(t.placements().is_empty());
            t.feed("\x1bPq@\x1b\\");
            let image = &t.placements()[0].image;
            assert_eq!(image.pixel(0, 0), SIXEL_GREEN);
            assert_eq!(size(image), (1, 1));
        });
        suite.test("width limit", || {
            let image = decode(b"!16384~~~!9~-#1;2;100;0;0~").unwrap();
            assert_eq!(image.width(), 16384);
            assert_eq!(image.pixel(16383, 0), SIXEL_GREEN);
            assert_eq!(image.pixel(0, 6), RED);
        });
        suite.test("repeat past width limit", || {
            let image = decode(b"!16384~#1!~!2~").unwrap();
            assert_eq!(image.width(), 16384);
            assert_eq!(image.pixel(0, 1), SIXEL_GREEN);
        });
        let mut bands = String::from("#1!16384~");
        for _ in 0..200 {
            bands.push_str("-~");
        }
        cases(
            suite,
            "area limit",
            vec![
                ("raster", ("\"1;1;16384;16384#1!16384~".to_owned(), (16384, 1024))),
                ("growth", (bands, (16384, 1020))),
                ("aspect-tall", ("\"40960;1;1;600#1~".to_owned(), (1, 16384))),
                ("aspect-area", ("\"4;1;4096;4096#1!4096~".to_owned(), (4096, 4096))),
                ("aspect-flat", ("\"1;40960;8;6#1~".to_owned(), (8, 1))),
            ],
            |(input, expected)| {
                let image = decode(input.as_bytes()).unwrap();
                assert_eq!(size(&image), expected);
                assert_eq!(image.pixel(0, 0), SIXEL_BLUE);
            },
        );
        cases(
            suite,
            "unsized extent",
            vec![
                ("one-column", ("~", Some((1, 6)))),
                ("repeat", ("!3~", Some((3, 6)))),
                ("two-bands", ("~-~", Some((1, 12)))),
                ("aspect-only-raster", ("\"1;1~", Some((1, 6)))),
                ("colors-only", ("#1;2;100;0;0", None)),
                ("trailing-blank-columns", ("@???????", Some((1, 1)))),
                ("trailing-blank-repeat", ("@!7?", Some((1, 1)))),
                ("leading-blank-columns", ("??@", Some((3, 1)))),
                ("partial-band", ("B", Some((1, 2)))),
                ("blank-band-after", ("~-??", Some((1, 6)))),
                ("blank-only", ("?", None)),
                ("blank-repeat-only", ("!5?-?", None)),
            ],
            |(input, expected)| assert_eq!(decode(input.as_bytes()).as_ref().map(size), expected),
        );
        cases(
            suite,
            "background selector",
            vec![
                ("default", ("\x1bPq", false)),
                ("p2-0", ("\x1bP0;0q", false)),
                ("p2-1", ("\x1bP0;1q", true)),
                ("p2-1-p3", ("\x1bP0;1;0q", true)),
                ("p2-2", ("\x1bP0;2q", false)),
                ("p1-only", ("\x1bP1q", false)),
            ],
            |(introducer, transparent)| {
                let mut t = T::new(6, 3);
                t.term.set_cell_pixels(10, 20);
                t.feed(format!("HELLO\r{introducer}\"1;1;2;12#0@-#1;2;100;0;0!2~\x1b\\"));
                assert_eq!(t.row_text(t.line(0)), " ELLO ");
                assert_eq!(t.placements().len(), 1);
                let image = &t.placements()[0].image;
                assert_eq!(size(image), (2, 12));
                let alpha = if transparent { 0 } else { 255 };
                assert_eq!(image.pixel(0, 0), BLACK);
                assert_eq!(image.pixel(1, 0)[3], alpha);
                assert_eq!(image.pixel(0, 1)[3], alpha);
                assert_eq!(image.pixel(1, 6), RED);
                if !transparent {
                    assert_eq!(image.pixel(1, 0), BLACK);
                }
            },
        );
        suite.test("transparent growth", || {
            let image = decode_with("\x1bP0;1q", b"@!399~-$!3?@").unwrap();
            assert_eq!(size(&image), (400, 7));
            assert_eq!(image.pixel(0, 0), SIXEL_GREEN);
            assert_eq!(image.pixel(0, 1)[3], 0);
            assert_eq!(image.pixel(399, 5), SIXEL_GREEN);
            assert_eq!(image.pixel(0, 6)[3], 0);
            assert_eq!(image.pixel(3, 6), SIXEL_GREEN);
            assert_eq!(image.pixel(399, 6)[3], 0);
            assert_eq!(decode(b"A").unwrap().pixel(0, 0), BLACK);
        });
        cases(
            suite,
            "image over wide cell half",
            vec![
                ("left-half", ("\x1b[1;1H", false)),
                ("right-half", ("\x1b[1;2H", false)),
                ("iterm-right-half", ("\x1b[1;2H", true)),
            ],
            |(position, iterm)| {
                let mut t = T::new(6, 3);
                t.term.set_cell_pixels(10, 20);
                t.feed(format!("界界{position}"));
                if iterm {
                    t.feed(inline("width=1;height=1", &png(10, 20, RED)));
                } else {
                    t.feed("\x1bPq~\x1b\\");
                }
                assert_eq!(t.placements().len(), 1);
                assert_eq!(t.row_text(t.line(0)), "  界  ");
                for column in 0..2 {
                    assert!(t.blank(column, 0));
                }
                assert_eq!(t.wide(3, 0), retty_tests::term::Wide::SpacerTail);
            },
        );
        suite.test("unsized image erases drawn cells", || {
            let mut t = T::new(6, 3);
            t.term.set_cell_pixels(10, 20);
            t.feed("abcdef\x1b[1;1H\x1bPq~\x1b\\");
            assert_eq!(t.row_text(t.line(0)), " bcdef");
            assert_eq!(t.placements().len(), 1);
        });
        cases(
            suite,
            "parameters ended by control",
            vec![
                ("color-before-newline", ("~#1;2;100;0;0-~", (1, 12), (0, 6), RED)),
                ("color-before-cr", ("~#1;2;100;0;0$~", (1, 6), (0, 0), RED)),
                ("select-before-newline", ("#1;2;100;0;0#3~#1-~", (1, 12), (0, 6), RED)),
                ("select-before-cr", ("#1;2;100;0;0#3~#1$~", (1, 6), (0, 0), RED)),
                ("raster-before-newline", ("\"1;1;4;12-~", (4, 12), (0, 6), SIXEL_GREEN)),
                ("malformed-color-before-newline", ("#1;2-~", (1, 12), (0, 6), SIXEL_GREEN)),
                ("malformed-raster-before-newline", ("~\"1-~", (1, 12), (0, 6), SIXEL_GREEN)),
                ("unknown-color-space-before-newline", ("#1;3;1;2;3-~", (1, 12), (0, 6), SIXEL_GREEN)),
                ("malformed-color-before-data", ("#1;2~", (1, 6), (0, 0), SIXEL_GREEN)),
            ],
            |(input, expected, (x, y), color)| {
                let image = decode(input.as_bytes()).unwrap();
                assert_eq!(size(&image), expected);
                assert_eq!(image.pixel(x, y), color);
            },
        );
        suite.test("empty", || assert!(decode(b"").is_none()));
        suite.test("unknown command characters are skipped", || {
            let image = decode(b"~\x7f%~").unwrap();
            assert_eq!(size(&image), (2, 6));
        });
        suite.test("stray parameters are skipped", || {
            let image = decode(b"~0~;~").unwrap();
            assert_eq!(size(&image), (3, 6));
        });
        suite.test("repeat of a character outside the sixel range draws nothing", || {
            assert_eq!(size(&decode("~!\u{a5}~".as_bytes()).unwrap()), (2, 6));
        });
        suite.test("repeat followed by a control character", || {
            let image = decode(b"!5-~").unwrap();
            assert_eq!(size(&image), (1, 12));
            assert_eq!(image.pixel(0, 6), SIXEL_GREEN);
        });
        suite.test("pending wrap", || {
            let mut t = fixture(2, 2);
            t.feed("AB\x1bPq~\x1b\\");
            assert_eq!(t.row_text(t.line(0)), "AB");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.cursor(), (0, 1));
            t.feed("X");
            assert_eq!(t.row_text(t.line(1)), "X ");
        });
        suite.test("display mode", || {
            let mut t = fixture(4, 2);
            t.feed("AB\r\nCD\x1b[2;3H\x1b[?80h\x1bPq~-~-~-~-~-~\x1b\\");
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!((t.screen_row(p), p.column, p.rows), (0, 0, 3));
            assert_eq!(t.history(), 0);
            assert_eq!(t.cursor(), (2, 1));
            t.feed("\x1b[?80l\x1b[1;1H\x1bPq~-~-~-~-~-~\x1b\\");
            assert!(t.history() > 0);
        });
        suite.test("fuzz crash", || {
            let input: &[u8] =
                &[27, 93, 216, 116, 101, 7, 7, 128, 216, 116, 101, 7, 51, 24, 39, 27, 80, 113, 35, 49, 59, 178, 27, 95];
            for chunk in [1, 7, 64] {
                let mut t = T::new(40, 8);
                t.set_history(32);
                t.term.set_cell_pixels(8, 16);
                let feed = |t: &mut T, bytes: &[u8]| bytes.chunks(chunk).for_each(|part| t.feed(part));
                let middle = input.len() / 2;
                feed(&mut t, &input[..middle]);
                t.resize(2, 1);
                feed(&mut t, &input[middle..]);
                t.term.take_replies();
                feed(&mut t, b"\x18\x1b\\\x1b[?2026l\x1b[0mX\r\n\x1b[6n");
                assert_eq!(t.cursor(), (0, 0));
                assert!(t.replies().ends_with("\x1b[1;1R"));
            }
        });
    });
}

fn placements(suite: &mut Suite) {
    suite.area("placements", |suite| {
        cases(
            suite,
            "erasure",
            vec![
                ("single-cell", (1, 1, 1, 1)),
                ("bottom-right", (3, 2, 1, 1)),
                ("clipped-bottom-right", (2, 1, 4, 4)),
                ("past-right", (4, 1, 1, 1)),
            ],
            |(x, y, width, height): (usize, usize, usize, usize)| {
                let mut t = fixture(4, 3);
                t.feed("ABCD\r\nEFGH\r\nIJKL");
                if x == 4 {
                    t.feed(format!("\x1b[{};1H{}", y + 1, &"ABCDEFGHIJKL"[y * 4..y * 4 + 4]));
                } else {
                    t.feed(format!("\x1b[{};{}H", y + 1, x + 1));
                }
                t.feed(inline(&format!("width={width};height={height};preserveAspectRatio=0"), &png(8, 16, RED)));
                assert_eq!(t.placements().len(), 1);
                for row in 0..3 {
                    for column in 0..4 {
                        let erased = (x..x + width).contains(&column) && (y..y + height).contains(&row);
                        let letter = char::from(b'A' + (row * 4 + column) as u8).to_string();
                        let text = t.text(t.at(column, row));
                        assert_eq!(text, if erased { " ".to_owned() } else { letter }, "{column} {row}");
                    }
                }
            },
        );
        cases(
            suite,
            "sizing",
            vec![
                ("native", ("", (40.0, 20.0))),
                ("width", (",c=10", (80.0, 40.0))),
                ("height", (",r=3", (96.0, 48.0))),
                ("both", (",c=10,r=3", (80.0, 48.0))),
            ],
            |(cells, expected)| {
                let mut t = standard();
                let data = base64(&[0xff; 40 * 20 * 4]);
                t.apc(format!("a=T,i=1,f=32,s=40,v=20,C=1,q=2{cells};{data}"));
                assert_eq!(t.placements()[0].size((8, 16)), expected);
            },
        );
        suite.test("replacement", || {
            let mut t = standard();
            t.apc("a=t,i=1,f=32,s=1,v=1,q=2;/wAA/w==");
            t.apc("a=p,i=1,p=2,c=2,r=2,C=1,q=2");
            t.feed("\x1b[4;1H");
            t.apc("a=p,i=1,p=2,c=2,r=2,C=1,q=2");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.screen_row(&t.placements()[0]), 3);
            assert!(t.placement(Source::Kitty, 1, None).is_some());
            assert!(t.placement(Source::Sixel, 1, None).is_none());
            t.apc("a=d,d=i,i=1,p=3");
            assert_eq!(t.placements().len(), 1);
            t.apc("a=d,d=i,i=1,p=2");
            assert!(t.placements().is_empty());
        });
        suite.test("z order", || {
            let mut t = standard();
            t.apc("a=t,i=1,f=32,s=1,v=1,q=2;/wAA/w==");
            for z in [10, -1, 5] {
                t.apc(format!("a=p,i=1,p={},z={z},C=1,q=2", z + 2));
            }
            let order: Vec<i32> = t.placements().iter().map(|p| p.z).collect();
            assert_eq!(order, [-1, 5, 10]);
            t.apc("a=d,d=z,z=5");
            assert_eq!(t.placements().len(), 2);
        });
        #[derive(Clone, Copy)]
        enum Layer {
            Sixel,
            ITerm,
            Kitty,
        }
        fn put(t: &mut T, layer: Layer, dot: bool, transparent: bool, below: bool) {
            let (width, height) = if dot { (1, 1) } else { (8, 12) };
            t.feed("\x1b[1;1H");
            match layer {
                Layer::Sixel => t.feed(solid_sixel(width, height, (0, 0, 100))),
                Layer::ITerm => {
                    let color = if transparent { [0, 0, 0, 0] } else { BLUE };
                    t.feed(inline("", &png(width, height, color)));
                    if !below {
                        t.decode();
                    }
                }
                Layer::Kitty => {
                    let data = base64(&BLUE.repeat((width * height) as usize));
                    t.apc(format!("a=T,f=32,s={width},v={height},z=-1000,C=1,q=2;{data}"));
                }
            }
        }
        cases(
            suite,
            "coverage",
            vec![
                ("opaque-sixel", (Layer::Sixel, Layer::Sixel, false, false, false, 1)),
                ("opaque-iterm", (Layer::Sixel, Layer::ITerm, false, false, false, 1)),
                ("transparent-iterm", (Layer::Sixel, Layer::ITerm, false, false, true, 2)),
                ("opaque-kitty", (Layer::Sixel, Layer::Kitty, false, false, false, 2)),
                ("kitty-below-sixel", (Layer::Kitty, Layer::Sixel, false, false, false, 2)),
                ("kitty-below-kitty", (Layer::Kitty, Layer::Kitty, false, false, false, 2)),
                ("small-sixel-over-sixel", (Layer::Sixel, Layer::Sixel, false, true, false, 2)),
                ("small-iterm-over-sixel", (Layer::Sixel, Layer::ITerm, false, true, false, 2)),
                ("small-sixel-over-small-sixel", (Layer::Sixel, Layer::Sixel, true, true, false, 1)),
                ("small-sixel-over-pending-iterm", (Layer::ITerm, Layer::Sixel, false, true, false, 2)),
                ("sixel-over-pending-iterm", (Layer::ITerm, Layer::Sixel, false, false, false, 1)),
            ],
            |(below, above, below_dot, above_dot, transparent, remaining)| {
                let mut t = standard();
                t.term.set_cell_pixels(8, 12);
                put(&mut t, below, below_dot, false, true);
                put(&mut t, above, above_dot, transparent, false);
                assert_eq!(t.placements().len(), remaining);
            },
        );
        cases(
            suite,
            "iterm coverage after cell shrink",
            vec![("smaller-than-drawn", ((4, 8), 2)), ("covers-drawn", ((8, 16), 1))],
            |(above, remaining)| {
                let mut t = standard();
                t.feed(inline("", &png(8, 16, RED)));
                t.decode();
                t.term.set_cell_pixels(4, 8);
                t.feed(solid_sixel(above.0, above.1, (0, 0, 100)));
                assert_eq!(t.placements().len(), remaining);
            },
        );
        suite.test("iterm pending decode coverage after cell shrink", || {
            let mut t = standard();
            t.term.set_cell_pixels(16, 12);
            t.feed(inline("", &png(16, 12, RED)));
            t.term.set_cell_pixels(8, 6);
            t.feed(format!("\x1b[1;1H{}", solid_sixel(8, 6, (0, 0, 100))));
            assert_eq!(t.placements().len(), 2);
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), 2);
            assert_eq!(size(&t.placements()[0].image), (16, 12));
        });
        cases(
            suite,
            "iterm redraw replaces image",
            vec![
                ("unaligned", ((9, 9), true)),
                ("unaligned-while-decoding", ((9, 9), false)),
                ("multi-cell", ((20, 20), true)),
                ("aligned", ((8, 16), true)),
            ],
            |((width, height), wait)| {
                let mut t = standard();
                let draw = format!("\x1b[1;1H{}", inline("", &png(width, height, RED)));
                for _ in 0..3 {
                    t.feed(&draw);
                    if wait {
                        assert_eq!(t.decode(), 1);
                    }
                }
                t.decode();
                assert_eq!(t.placements().len(), 1);
                assert_eq!(size(&t.placements()[0].image), (width, height));
            },
        );
        suite.test("small sixel overlay keeps image", || {
            let mut t = standard();
            t.term.set_cell_pixels(8, 12);
            t.feed(format!("\x1b[1;1H{}", solid_sixel(8, 12, (100, 0, 0))));
            t.feed(format!("\x1b[1;1H{}", solid_sixel(1, 1, (0, 0, 100))));
            assert_eq!(t.placements().len(), 2);
            for p in t.placements() {
                assert_eq!((p.columns, p.rows), (1, 1));
            }
            t.feed(format!("\x1b[1;1H{}", solid_sixel(8, 12, (0, 0, 100))));
            assert_eq!(t.placements().len(), 1);
        });
    });
}

fn kitty(suite: &mut Suite) {
    suite.area("kitty", |suite| {
        cases(
            suite,
            "overlay deletion keeps covered image",
            vec![("transparent-rgba", "f=32;AAAAAA=="), ("opaque-rgb", "f=24;AAAA")],
            |overlay| {
                let mut t = standard();
                t.apc("a=T,i=1,s=1,v=1,C=1,c=1,r=1,q=2,f=24;/wAA");
                t.apc(format!("a=T,i=2,s=1,v=1,C=1,c=1,r=1,q=2,{overlay}"));
                assert_eq!(t.placements().len(), 2);
                t.apc("a=d,d=i,i=2,q=2");
                assert_eq!(t.placements().len(), 1);
                assert!(t.placement(Source::Kitty, 1, None).is_some());
            },
        );
        cases(
            suite,
            "delete keeps other protocols",
            vec![
                ("all", "d=a"),
                ("all-upper", "d=A"),
                ("column", "d=x,x=1"),
                ("row", "d=y,y=1"),
                ("cell", "d=p,x=1,y=1"),
                ("cell-z", "d=q,x=1,y=1,z=-1000"),
                ("z", "d=z,z=-1000"),
                ("cursor", "\x1b[1;1H|d=c"),
            ],
            |command| {
                let mut t = standard();
                t.feed("\x1b[1;1H\x1bPq~~~~~~~~\x1b\\\x1b[1;2H");
                t.feed(inline("", &png(8, 16, RED)));
                assert_eq!(t.placements().len(), 2);
                let (prefix, keys) = split_command(command);
                t.feed(prefix);
                t.apc(format!("a=d,{keys},q=2"));
                assert_eq!((t.count(Source::Sixel), t.count(Source::ITerm)), (1, 1));
            },
        );
        cases(
            suite,
            "history limit keeps visible placements",
            vec![
                ("larger", (Some(150), "1 2")),
                ("same-as-history", (Some(3), "1 2")),
                ("trims-placement", (Some(2), "2")),
                ("clear", (None, "2")),
            ],
            |(limit, remaining)| {
                let mut t = fixture(8, 3);
                t.apc("a=T,i=1,p=1,s=1,v=1,C=1,c=1,r=1,q=2,f=24;/wAA");
                t.feed("\r\n\r\n\r\n\r\n\r\n");
                t.apc("a=p,i=1,p=2,C=1,c=1,r=1,q=2");
                assert_eq!(t.history(), 3);
                assert_eq!(t.placements().len(), 2);
                match limit {
                    Some(limit) => t.set_history(limit),
                    None => t.term.clear_history(),
                }
                let ids: Vec<String> = t.placements().iter().map(|p| p.placement_id.unwrap().to_string()).collect();
                assert_eq!(ids.join(" "), remaining);
            },
        );
        cases(
            suite,
            "clear scrollback keeps image data",
            vec![
                ("ed-3", ("ed-3", "\x1b_Gi=1,p=2;OK\x1b\\")),
                ("clear-scrollback", ("clear-scrollback", "\x1b_Gi=1,p=2;OK\x1b\\")),
                ("full-reset", ("full-reset", "\x1b_Gi=1,p=2;ENOENT:No such image\x1b\\")),
            ],
            |(action, reply)| {
                let mut t = fixture(8, 3);
                t.feed("\r\n\r\n\r\n\r\n");
                t.apc("a=T,i=1,p=1,s=1,v=1,C=1,c=1,r=1,q=2,f=24;/wAA");
                assert_eq!(t.history(), 2);
                match action {
                    "ed-3" => t.feed("\x1b[3J"),
                    "clear-scrollback" => t.term.clear_history(),
                    _ => t.feed("\x1bc"),
                }
                assert_eq!(t.history(), 0);
                assert_eq!(t.placements().len(), usize::from(action != "full-reset"));
                assert_eq!(t.apc("a=p,i=1,p=2,C=1,c=1,r=1"), reply);
            },
        );
        cases(
            suite,
            "alternate screen reentry keeps images",
            vec![
                ("47-again", ("\x1b[?47h", 1)),
                ("1047-again", ("\x1b[?1047h", 1)),
                ("leave-and-enter", ("\x1b[?47l\x1b[?47h", 0)),
            ],
            |(mode, remaining)| {
                let mut t = standard();
                t.feed("\x1b[?47h");
                t.apc("a=T,i=1,s=1,v=1,C=1,c=1,r=1,q=2,f=24;/wAA");
                assert_eq!(t.placements().len(), 1);
                t.feed(mode);
                assert!(t.term.is_alternate());
                assert_eq!(t.placements().len(), remaining);
            },
        );
        suite.test("query", || {
            let mut t = T::new(20, 6);
            assert_eq!(t.apc(format!("a=q,i=7,f=32,s=1,v=1;{}", base64(&RED))), "\x1b_Gi=7;OK\x1b\\");
            assert!(t.placements().is_empty());
        });
        let error = "\x1b_Gi=5,I=9;EINVAL:Must not specify both image id and image number\x1b\\";
        cases(
            suite,
            "id and number rejected",
            vec![
                ("transmit", ("a=t,i=5,I=9,f=32,s=1,v=1;/wAA/w==", error)),
                ("transmit-display", ("a=T,i=5,I=9,f=32,s=1,v=1;/wAA/w==", error)),
                ("query", ("a=q,i=5,I=9,f=32,s=1,v=1;/wAA/w==", error)),
                ("display", ("a=p,i=5,I=9", error)),
                ("quiet-1", ("a=t,i=5,I=9,q=1,f=32,s=1,v=1;/wAA/w==", error)),
                ("quiet-2", ("a=t,i=5,I=9,q=2,f=32,s=1,v=1;/wAA/w==", "")),
            ],
            |(command, reply)| {
                let mut t = standard();
                t.apc("a=t,i=5,f=32,s=1,v=1,q=2;AAD//w==");
                assert_eq!(t.apc(command), reply);
                assert!(t.placements().is_empty());
                assert!(t.apc("a=p,I=9").ends_with(";ENOENT:No such image\x1b\\"));
                assert_eq!(t.apc("a=p,i=5"), "\x1b_Gi=5;OK\x1b\\");
                assert_eq!(pixel(&t.placements()[0]), BLUE);
            },
        );
        suite.test("missing image keeps id", || {
            let mut t = standard();
            assert_eq!(
                t.query("\x1b_Ga=p,i=1\x1b\\\x1b_Ga=p,i=2\x1b\\"),
                "\x1b_Gi=1;ENOENT:No such image\x1b\\\x1b_Gi=2;ENOENT:No such image\x1b\\"
            );
            assert_eq!(t.apc("a=t,I=9,f=32,s=1,v=1;/wAA/w=="), "\x1b_Gi=1,I=9;OK\x1b\\");
        });
        suite.test("chunked number transfer", || {
            let mut t = standard();
            assert_eq!(
                t.query("\x1b_Ga=t,I=9,f=32,s=1,v=1,m=1;/wAA\x1b\\\x1b_Gm=0;/w==\x1b\\"),
                "\x1b_Gi=1,I=9;OK\x1b\\"
            );
            assert_eq!(t.apc("a=p,I=9"), "\x1b_Gi=1,I=9;OK\x1b\\");
            assert_eq!(t.placements().len(), 1);
        });
        cases(
            suite,
            "query quiet",
            vec![
                ("ok-q0", (0, true, "\x1b_Gi=7;OK\x1b\\")),
                ("ok-q1", (1, true, "")),
                ("ok-q2", (2, true, "")),
                ("error-q1", (1, false, "\x1b_Gi=7;EINVAL:Not enough image data\x1b\\")),
                ("error-q2", (2, false, "")),
            ],
            |(quiet, valid, reply)| {
                let mut t = T::new(20, 6);
                let data: &[u8] = if valid { &RED } else { &[0xff, 0] };
                assert_eq!(t.apc(format!("a=q,i=7,f=32,s=1,v=1,q={quiet};{}", base64(data))), reply);
                assert!(t.placements().is_empty());
            },
        );
        let mut transfers = Vec::new();
        for format in [24, 32, 100] {
            for compressed in [false, true] {
                for chunk in [1, 3, 4096] {
                    transfers.push(("transfer", (format, compressed, chunk)));
                }
            }
        }
        cases(suite, "transfers", transfers, |(format, compressed, chunk)| {
            let mut pixels = match format {
                24 => vec![255, 0, 0, 0, 255, 0],
                32 => [RED, GREEN].concat(),
                _ => png_pixels(2, 1, [RED, GREEN].concat()),
            };
            if compressed {
                pixels = zlib(&pixels);
            }
            let mut t = standard();
            let parts: Vec<&[u8]> = pixels.chunks(chunk).collect();
            for (index, part) in parts.iter().enumerate() {
                let more = index + 1 < parts.len();
                let mut keys = String::new();
                if index == 0 {
                    keys = format!("a=T,i=9,p=2,C=1,f={format},s=2,v=1,");
                    if compressed {
                        keys.push_str("o=z,");
                    }
                }
                keys.push_str(if more { "m=1" } else { "m=0" });
                let reply = t.apc(format!("{keys};{}", base64(part)));
                if more {
                    assert!(t.placements().is_empty());
                    assert_eq!(reply, "");
                } else {
                    assert_eq!(reply, "\x1b_Gi=9,p=2;OK\x1b\\");
                }
            }
            assert_eq!(t.placements().len(), 1);
            let image = &t.placements()[0].image;
            assert_eq!(size(image), (2, 1));
            assert_eq!((image.pixel(0, 0), image.pixel(1, 0)), (RED, GREEN));
            assert_eq!(t.x(), 0);
        });
        cases(
            suite,
            "invalid transfer",
            vec![
                ("base64", ("f=32,s=1,v=1", "!!!")),
                ("short-rgba", ("f=32,s=1,v=1", "/wAA")),
                ("zero-width", ("f=32,s=0,v=1", "/wAA/w==")),
                ("large-width", ("f=32,s=16385,v=1", "/wAA/w==")),
                ("format", ("f=99,s=1,v=1", "/wAA/w==")),
                ("compression", ("f=32,s=1,v=1,o=z", "/wAA/w==")),
                ("png", ("f=100", "YWJj")),
            ],
            |(keys, payload)| {
                let mut t = standard();
                t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1;/wAA/w==");
                assert!(t.apc(format!("a=t,i=7,{keys};{payload}")).starts_with("\x1b_Gi=7;EINVAL:"));
                let kept = usize::from(keys.contains("16385"));
                assert_eq!(t.placements().len(), kept);
                if kept == 1 {
                    assert_eq!(pixel(&t.placements()[0]), RED);
                }
                assert_eq!(t.apc("a=p,i=7,C=1").starts_with("\x1b_Gi=7;ENOENT:"), kept == 0);
                assert_eq!(t.apc("a=T,i=8,p=2,f=32,s=1,v=1,C=1;AP8A/w=="), "\x1b_Gi=8,p=2;OK\x1b\\");
                assert_eq!(t.placements().len(), kept * 2 + 1);
                assert_eq!(pixel(t.placements().last().unwrap()), GREEN);
            },
        );
        cases(
            suite,
            "delete selectors",
            vec![
                ("none", ("", "1 2 3")),
                ("column", ("d=x,x=6", "1 3")),
                ("column-first", ("d=x,x=1", "2 3")),
                ("column-miss", ("d=x,x=7", "1 2 3")),
                ("row", ("d=y,y=4", "1")),
                ("row-first", ("d=y,y=1", "2")),
                ("row-miss", ("d=y,y=6", "1 2 3")),
                ("cell", ("d=p,x=2,y=2", "2 3")),
                ("cell-edge", ("d=p,x=6,y=4", "1 3")),
                ("cell-miss", ("d=p,x=3,y=3", "1 2 3")),
                ("cell-z", ("d=q,x=6,y=4,z=5", "1 3")),
                ("cell-wrong-z", ("d=q,x=6,y=4,z=0", "1 2 3")),
                ("z", ("d=z,z=-1", "1 2")),
                ("z-miss", ("d=z,z=7", "1 2 3")),
                ("all", ("d=a", "")),
                ("cursor", ("\x1b[4;6H|d=c", "1 3")),
                ("cursor-miss", ("\x1b[5;6H|d=c", "1 2 3")),
            ],
            |(command, remaining)| {
                let mut t = fixture(20, 10);
                let pixel = ";/wAA/w==\x1b\\";
                t.feed(format!("\x1b[1;1H\x1b_Ga=T,i=1,p=1,f=32,s=1,v=1,C=1,c=2,r=2{pixel}"));
                t.feed(format!("\x1b[4;6H\x1b_Ga=T,i=2,p=1,f=32,s=1,v=1,C=1,c=1,r=1,z=5{pixel}"));
                t.feed(format!("\x1b[1;11H\x1b_Ga=T,i=3,p=1,f=32,s=1,v=1,C=1,c=1,r=4,z=-1{pixel}"));
                t.term.take_replies();
                if !command.is_empty() {
                    let (prefix, keys) = split_command(command);
                    t.feed(prefix);
                    assert_eq!(t.apc(format!("a=d,{keys},q=2")), "");
                }
                assert_eq!(kitty_ids(&t), remaining);
            },
        );
        cases(
            suite,
            "placement order",
            vec![
                ("higher-id-placed-first", ("i=2,z=0|i=1,z=0", "1 2")),
                ("lower-id-placed-first", ("i=1,z=0|i=2,z=0", "1 2")),
                ("z-before-id", ("i=1,z=1|i=2,z=0", "2 1")),
                ("same-image-in-placement-order", ("i=2,p=2,z=0|i=1,z=0|i=2,p=1,z=0", "1 2:2 2:1")),
                ("replaced-placement-keeps-its-place", ("i=2,p=1,z=0|i=2,p=2,z=0|i=2,p=1,z=0", "2:1 2:2")),
                ("replaced-placement-new-z", ("i=2,p=1,z=0|i=2,p=2,z=1|i=2,p=1,z=1", "2:1 2:2")),
            ],
            |(placements, order)| {
                let mut t = fixture(20, 10);
                t.apc("a=t,i=1,f=32,s=1,v=1,q=2;/wAA/w==");
                t.apc("a=t,i=2,f=32,s=1,v=1,q=2;/wAA/w==");
                for keys in placements.split('|') {
                    t.feed("\x1b[1;1H");
                    t.apc(format!("a=p,C=1,c=2,r=2,q=2,{keys}"));
                }
                let ids: Vec<String> = t
                    .placements()
                    .iter()
                    .map(|p| match p.placement_id {
                        Some(pid) => format!("{}:{pid}", p.id),
                        None => p.id.to_string(),
                    })
                    .collect();
                assert_eq!(ids.join(" "), order);
            },
        );
        cases(
            suite,
            "delete selector frees data",
            vec![
                ("column", ("d=x,x=1", false)),
                ("column-upper", ("d=X,x=1", true)),
                ("cell", ("d=p,x=1,y=1", false)),
                ("cell-upper", ("d=P,x=1,y=1", true)),
                ("z", ("d=z,z=3", false)),
                ("z-upper", ("d=Z,z=3", true)),
                ("all", ("d=a", false)),
                ("all-upper", ("d=A", true)),
            ],
            |(command, freed)| {
                let mut t = standard();
                t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,c=2,r=2,z=3;/wAA/w==");
                t.apc(format!("a=d,{command},q=2"));
                assert!(t.placements().is_empty());
                let reply = if freed { "\x1b_Gi=7,p=2;ENOENT:No such image\x1b\\" } else { "\x1b_Gi=7,p=2;OK\x1b\\" };
                assert_eq!(t.apc("a=p,i=7,p=2,C=1"), reply);
            },
        );
        cases(
            suite,
            "cell size change",
            vec![
                ("narrower", ("", (4, 16), 4, 2, "d=x,x=5", "d=x,x=4")),
                ("wider", ("", (16, 16), 1, 2, "d=x,x=2", "d=x,x=1")),
                ("shorter", ("", (8, 4), 2, 5, "d=y,y=6", "d=y,y=5")),
                ("taller", ("", (8, 32), 2, 1, "d=y,y=2", "d=y,y=1")),
                ("offset-clamped", (",X=7", (4, 16), 5, 2, "d=x,x=6", "d=p,x=5,y=1")),
                ("requested-cells", (",c=3,r=2", (4, 4), 3, 2, "d=x,x=4", "d=p,x=3,y=2")),
            ],
            |(placement, (width, height), columns, rows, miss, hit)| {
                let mut t = standard();
                t.apc(format!("a=T,i=7,f=32,s=16,v=17,C=1,q=2{placement};{}", base64(&[0xff; 16 * 17 * 4])));
                assert_eq!(t.placements().len(), 1);
                t.term.set_cell_pixels(width, height);
                let p = &t.placements()[0];
                assert_eq!((p.columns, p.rows), (columns, rows));
                assert!(p.offset.0 < width);
                t.apc(format!("a=d,{miss},q=2"));
                assert_eq!(t.placements().len(), 1);
                t.apc(format!("a=d,{hit},q=2"));
                assert!(t.placements().is_empty());
            },
        );
        suite.test("anonymous placement id", || {
            let mut t = standard();
            assert_eq!(t.apc("a=T,p=1,f=32,s=1,v=1;/wAA/w=="), "");
            t.feed("\r\n\r\n");
            assert_eq!(t.apc("a=T,p=1,f=32,s=1,v=1;AAD//w=="), "");
            let placed = t.placements();
            assert_eq!(placed.len(), 2);
            assert_eq!((pixel(&placed[0]), pixel(&placed[1])), (RED, BLUE));
            assert_eq!((t.screen_row(&placed[0]), t.screen_row(&placed[1])), (0, 2));
            t.apc("a=T,i=5,p=1,f=32,s=1,v=1,q=2;/wAA/w==");
            t.apc("a=p,i=5,p=1,C=1,q=2");
            assert_eq!(t.placements().len(), 3);
            t.apc("a=T,I=9,p=2,f=32,s=1,v=1,q=2;/wAA/w==");
            t.apc("a=p,I=9,p=2,C=1,q=2");
            assert_eq!(t.placements().len(), 4);
        });
        cases(suite, "delete data", vec![("placement-only", false), ("image-data", true)], |free| {
            let mut t = standard();
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1;/wAA/w==");
            t.apc(format!("a=d,d={},i=7", if free { 'I' } else { 'i' }));
            assert!(t.placements().is_empty());
            let reply = t.apc("a=p,i=7,p=2,C=1");
            assert_eq!(t.placements().is_empty(), free);
            assert_eq!(reply, if free { "\x1b_Gi=7,p=2;ENOENT:No such image\x1b\\" } else { "\x1b_Gi=7,p=2;OK\x1b\\" });
        });
        suite.test("zero placement id", || {
            let mut t = standard();
            t.apc("a=t,i=7,f=32,s=1,v=1,q=2;/wAA/w==");
            let replies = t.query("\x1b[1;1H\x1b_Ga=p,i=7,p=0,C=1\x1b\\\x1b[3;5H\x1b_Ga=p,i=7,p=0,C=1\x1b\\");
            assert_eq!(replies, "\x1b_Gi=7;OK\x1b\\\x1b_Gi=7;OK\x1b\\");
            assert_eq!(t.placements().len(), 2);
            t.feed("\x1b[2;1H\x1b_Ga=p,i=7,p=3,C=1,q=2\x1b\\\x1b[4;1H\x1b_Ga=p,i=7,p=3,C=1,q=2\x1b\\");
            assert_eq!(t.placements().len(), 3);
            t.apc("a=d,d=i,i=7,p=0");
            assert!(t.placements().is_empty());
        });
        suite.test("query preserves image", || {
            let mut t = standard();
            t.apc("a=t,i=7,f=32,s=1,v=1;/wAA/w==");
            t.apc("a=q,i=7,f=32,s=1,v=1;AP8A/w==");
            assert!(t.placements().is_empty());
            t.apc("a=p,i=7,p=1,C=1");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(pixel(&t.placements()[0]), RED);
        });
        suite.test("interrupted transfer", || {
            let mut t = standard();
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,m=1;/wAA");
            assert!(t.placements().is_empty());
            t.apc("a=d,d=A");
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,m=1;AP8A");
            t.apc("m=0;/w==");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(pixel(&t.placements()[0]), GREEN);
        });
        let mut quiet_cases = Vec::new();
        for quiet in 0..3 {
            for valid in [false, true] {
                quiet_cases.push(("quiet", (quiet, valid)));
            }
        }
        cases(suite, "quiet replies", quiet_cases, |(quiet, valid)| {
            let mut t = standard();
            let reply = t.apc(format!("a=t,i=7,f=32,s=1,v=1,q={quiet};{}", if valid { "/wAA/w==" } else { "!!!" }));
            assert_eq!(reply.is_empty(), quiet == 2 || (valid && quiet == 1));
            if !reply.is_empty() {
                if valid {
                    assert_eq!(reply, "\x1b_Gi=7;OK\x1b\\");
                } else {
                    assert!(reply.starts_with("\x1b_Gi=7;EINVAL:"));
                }
            }
            t.apc("a=p,i=7,C=1");
            assert_eq!(t.placements().is_empty(), !valid);
        });
        cases(
            suite,
            "reply identifiers",
            vec![
                ("query-ok", ("a=q,i=5,p=3,f=32,s=1,v=1;/wAA/w==", "i=5,p=3;OK")),
                ("query-error", ("a=q,i=5,p=3,f=99;AAAA", "i=5,p=3;EINVAL:Unsupported image format")),
                ("transmit-ok", ("a=t,i=5,p=3,f=32,s=1,v=1;/wAA/w==", "i=5,p=3;OK")),
                ("number-ok", ("a=t,I=9,f=32,s=1,v=1;/wAA/w==", "i=1,I=9;OK")),
                ("number-error", ("a=t,I=9,f=32,s=1,v=1;!!!", "i=1,I=9;EINVAL:Invalid image payload")),
                ("display-missing", ("a=p,i=5,p=3", "i=5,p=3;ENOENT:No such image")),
                ("no-placement-id", ("a=t,i=5,f=99;AAAA", "i=5;EINVAL:Unsupported image format")),
            ],
            |(command, reply)| {
                let mut t = standard();
                assert_eq!(t.apc(command), format!("\x1b_G{reply}\x1b\\"));
            },
        );
        let mut multipart = Vec::new();
        for (initial, last) in [(0, None), (1, None), (2, None), (0, Some(1)), (0, Some(2)), (1, Some(2))] {
            for valid in [false, true] {
                multipart.push(("quiet", (initial, last, valid)));
            }
        }
        cases(suite, "multipart replies", multipart, |(initial, last, valid): (u32, Option<u32>, bool)| {
            let mut t = standard();
            assert_eq!(t.apc(format!("a=T,i=41,p=7,f=24,s=1,v=2,C=1,m=1,q={initial};/wAA")), "");
            assert!(t.placements().is_empty());
            let quiet = last.map(|q| format!(",q={q}")).unwrap_or_default();
            let reply = t.apc(format!("m=0{quiet};{}", if valid { "AP8A" } else { "AA==" }));
            let effective = last.unwrap_or(initial);
            if effective == 2 || (valid && effective == 1) {
                assert_eq!(reply, "");
            } else if valid {
                assert_eq!(reply, "\x1b_Gi=41,p=7;OK\x1b\\");
            } else {
                assert!(reply.starts_with("\x1b_Gi=41,p=7;EINVAL:"), "{reply:?}");
            }
            assert_eq!(t.placements().len(), usize::from(valid));
            if valid {
                let p = &t.placements()[0];
                assert_eq!((p.id, p.placement_id), (41, Some(7)));
                assert_eq!((p.image.pixel(0, 0), p.image.pixel(0, 1)), (RED, GREEN));
            }
            assert_eq!(t.apc("a=T,i=42,p=8,f=32,s=1,v=1,C=1;/wAA/w=="), "\x1b_Gi=42,p=8;OK\x1b\\");
            assert_eq!(t.placements().len(), usize::from(valid) + 1);
        });
        suite.test("multipart replacement", || {
            let mut t = standard();
            t.apc("a=T,i=7,p=1,f=24,s=1,v=1,C=1;/wAA");
            assert_eq!(t.apc("a=T,i=7,p=1,f=24,s=1,v=2,C=1,m=1;AP8A"), "");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(pixel(&t.placements()[0]), RED);
            t.feed("\x1b[3;4H");
            assert_eq!(t.apc("m=0;AAD/"), "\x1b_Gi=7,p=1;OK\x1b\\");
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!((t.screen_row(p), p.column, size(&p.image)), (2, 3, (1, 2)));
            assert_eq!((p.image.pixel(0, 0), p.image.pixel(0, 1)), (GREEN, BLUE));
        });
        cases(suite, "delete unmatched placement", vec![("unplaced", false), ("other-placement", true)], |placed| {
            let mut t = standard();
            t.apc("a=t,i=7,f=32,s=1,v=1;/wAA/w==");
            if placed {
                t.apc("a=p,i=7,p=1,C=1");
            }
            assert_eq!(t.apc("a=d,d=I,i=7,p=99"), "");
            assert_eq!(t.placements().len(), usize::from(placed));
            assert_eq!(t.apc("a=p,i=7,p=2,C=1"), "\x1b_Gi=7,p=2;OK\x1b\\");
            assert_eq!(t.placements().len(), usize::from(placed) + 1);
            assert_eq!(pixel(t.placements().last().unwrap()), RED);
        });
        cases(
            suite,
            "delete frees data",
            vec![
                ("unplaced-no-selector", (vec![], "d=I,i=7", true)),
                ("matched-last", (vec![1], "d=I,i=7,p=1", true)),
                ("matched-other-remains", (vec![1, 2], "d=I,i=7,p=1", false)),
                ("lowercase-matched-last", (vec![1], "d=i,i=7,p=1", false)),
            ],
            |(placements, command, freed)| {
                let mut t = standard();
                t.apc("a=t,i=7,f=32,s=1,v=1,q=2;/wAA/w==");
                for p in &placements {
                    t.apc(format!("a=p,i=7,p={p},C=1,q=2"));
                }
                assert_eq!(t.placements().len(), placements.len());
                t.apc(format!("a=d,{command}"));
                assert_eq!(t.placements().len(), placements.len().saturating_sub(1));
                let reply = t.apc("a=p,i=7,p=9,C=1");
                assert_eq!((reply.contains(";ENOENT:"), reply.contains(";OK")), (freed, !freed));
            },
        );
        suite.test("replace placement", || {
            let mut t = standard();
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1;/wAA/w==");
            t.feed("\x1b[3;4H");
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1;AP8A/w==");
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!(pixel(p), GREEN);
            assert_eq!((t.screen_row(p), p.column), (2, 3));
        });
        let retransmit = "\x1b_Ga=t,i=7,f=32,s=1,v=1,q=2;AAD//w==\x1b\\\x1b_Ga=p,i=7,p=2,C=1,q=2\x1b\\";
        cases(
            suite,
            "retransmit removes placements",
            vec![
                ("transmit", ("", retransmit)),
                ("transmit-and-display", ("", "\x1b_Ga=T,i=7,p=2,f=32,s=1,v=1,C=1,q=2;AAD//w==\x1b\\")),
                ("other-screen", ("\x1b[?1049h", retransmit)),
            ],
            |(before, retransmit)| {
                let mut t = standard();
                t.apc("a=T,i=8,p=1,f=32,s=1,v=1,C=1,q=2;/wAA/w==");
                t.apc("a=t,i=7,f=32,s=1,v=1,q=2;/wAA/w==");
                t.apc("a=p,i=7,p=1,C=1,q=2");
                t.apc("a=p,i=7,p=3,C=1,q=2");
                assert_eq!(t.placements().len(), 3);
                t.feed(format!("{before}{retransmit}"));
                let placed: Vec<(u32, [u8; 4])> = t.placements().iter().map(|p| (p.id, pixel(p))).collect();
                let mut expected = vec![(7, BLUE)];
                if before.is_empty() {
                    expected.push((8, RED));
                }
                assert_eq!(placed, expected);
                if !before.is_empty() {
                    let primary: Vec<(u32, [u8; 4])> =
                        t.term.primary().placements().iter().map(|p| (p.id, pixel(p))).collect();
                    assert_eq!(primary, [(7, RED), (7, RED), (8, RED)]);
                }
            },
        );
        let green = "\x1b_Ga=T,i=7,f=24,s=1,v=1,C=1,q=2;AP8A\x1b\\";
        cases(
            suite,
            "images per screen",
            vec![
                ("retransmit", green.to_owned()),
                ("free-on-other-screen", format!("{green}\x1b_Ga=d,d=I,i=7,q=2\x1b\\")),
                ("number-on-other-screen", "\x1b_Ga=t,I=42,f=24,s=1,v=1,q=2;AP8A\x1b\\".to_owned()),
            ],
            |alternate| {
                let mut t = standard();
                t.apc("a=t,i=7,f=24,s=1,v=1,q=2;/wAA");
                t.apc("a=t,I=42,f=24,s=1,v=1,q=2;/wAA");
                t.feed(format!("\x1b[?1049h{alternate}\x1b[?1049l"));
                t.apc("a=p,i=7,C=1,q=2");
                t.apc("a=p,I=42,C=1,q=2");
                assert!(!t.term.is_alternate());
                let colors: Vec<[u8; 4]> = t.placements().iter().map(pixel).collect();
                assert_eq!(colors, [RED, RED]);
            },
        );
        suite.test("chunked upload per screen", || {
            let mut t = standard();
            t.apc("a=t,i=7,f=24,s=2,v=1,m=1,q=2;/wAA");
            t.feed("\x1b[?1049h");
            t.apc("m=0,q=2;/wAA");
            t.apc("a=p,i=7,C=1,q=2");
            assert!(t.placements().is_empty());
            t.feed("\x1b[?1049l");
            t.apc("m=0,q=2;/wAA");
            t.apc("a=p,i=7,C=1,q=2");
            assert!(!t.term.is_alternate());
            assert_eq!(t.placements().len(), 1);
            let image = &t.placements()[0].image;
            assert_eq!(size(image), (2, 1));
            assert_eq!(image.pixel(1, 0), RED);
        });
        suite.test("image number", || {
            let mut t = standard();
            t.apc("a=t,i=1,f=32,s=1,v=1,q=2;AP8A/w==");
            assert_eq!(t.apc("a=t,I=42,f=32,s=1,v=1;/wAA/w=="), "\x1b_Gi=2,I=42;OK\x1b\\");
            assert_eq!(t.apc("a=p,I=42,p=1,C=1"), "\x1b_Gi=2,I=42,p=1;OK\x1b\\");
            assert_eq!(t.placements().len(), 1);
            assert_eq!((t.placements()[0].id, pixel(&t.placements()[0])), (2, RED));
            t.apc("a=t,I=42,f=32,s=1,v=1,q=2;AAD//w==");
            t.apc("a=p,I=42,C=1,q=2");
            assert_eq!(t.placements().len(), 2);
            assert_eq!((t.placements()[1].id, pixel(&t.placements()[1])), (3, BLUE));
            t.apc("a=d,d=n,I=42");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.placements()[0].id, 2);
            t.apc("a=d,d=N,I=42");
            assert_eq!(t.apc("a=p,I=42,C=1"), "\x1b_Gi=2,I=42;OK\x1b\\");
            assert_eq!(t.placements().len(), 2);
            assert_eq!(pixel(&t.placements()[1]), RED);
            t.apc("a=d,d=I,i=2");
            t.apc("a=t,i=2,f=32,s=1,v=1,q=2;AP8A/w==");
            assert!(t.apc("a=p,I=42,C=1").contains(";ENOENT:"));
            assert_eq!(t.query("\x1b_Ga=d,d=n,I=99\x1b\\\x1b_Ga=p,i=1,C=1\x1b\\"), "\x1b_Gi=1;OK\x1b\\");
        });
        suite.test("image number replaced by id", || {
            let mut t = standard();
            assert_eq!(t.apc("a=t,I=42,f=32,s=1,v=1;/wAA/w=="), "\x1b_Gi=1,I=42;OK\x1b\\");
            t.apc("a=t,i=1,f=32,s=1,v=1,q=2;AAD//w==");
            assert!(t.apc("a=p,I=42,C=1").contains(";ENOENT:"));
            assert!(t.placements().is_empty());
            assert_eq!(t.apc("a=p,i=1,C=1"), "\x1b_Gi=1;OK\x1b\\");
            assert_eq!(pixel(&t.placements()[0]), BLUE);
            t.apc("a=t,I=42,f=32,s=1,v=1,q=2;/wAA/w==");
            assert_eq!(t.apc("a=p,I=42,C=1"), "\x1b_Gi=2,I=42;OK\x1b\\");
        });
        cases(
            suite,
            "image freed on alternate reentry",
            vec![
                ("1049-reentry", ("\x1b[?1049h{upload}\x1b[?1049l\x1b[?1049h", false)),
                (
                    "1049-reentry-after-placing",
                    ("\x1b[?1049h{upload}\x1b_Ga=p,i=7,q=1\x1b\\\x1b[?1049l\x1b[?1049h", false),
                ),
                ("1049-keeps-primary", ("{upload}\x1b[?1049h\x1b[?1049l", true)),
                ("1047-reentry-keeps-data", ("\x1b[?1047h{upload}\x1b[?1047l\x1b[?1047h", true)),
            ],
            |(setup, kept)| {
                let mut t = standard();
                t.feed(setup.replace("{upload}", "\x1b_Ga=t,i=7,f=24,s=1,v=1,q=1;/wAA\x1b\\"));
                t.term.take_replies();
                let reply = if kept { "\x1b_Gi=7;OK\x1b\\" } else { "\x1b_Gi=7;ENOENT:No such image\x1b\\" };
                assert_eq!(t.apc("a=p,i=7,C=1"), reply);
                assert_eq!(t.placements().len(), usize::from(kept));
            },
        );
        suite.test("image not shared across screens", || {
            let mut t = standard();
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1;/wAA/w==");
            t.feed("\x1b[?47h");
            assert_eq!(t.apc("a=p,i=7,p=2,C=1"), "\x1b_Gi=7,p=2;ENOENT:No such image\x1b\\");
            assert!(t.placements().is_empty());
            t.feed("\x1b[?47l");
            assert_eq!(t.placements().len(), 1);
            t.apc("a=p,i=7,p=3,C=1");
            assert_eq!(t.placements().len(), 2);
            t.apc("a=d,d=I,i=7");
            assert_eq!(t.apc("a=p,i=7,C=1"), "\x1b_Gi=7;ENOENT:No such image\x1b\\");
        });
        suite.test("crop and offset", || {
            let mut t = standard();
            t.apc("a=t,i=7,f=32,s=2,v=1;/wAA/wD/AP8=");
            t.apc("a=p,i=7,p=1,x=1,y=0,w=1,h=1,c=2,r=1,X=3,Y=4,C=1");
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!((size(&p.image), pixel(p)), ((1, 1), GREEN));
            assert_eq!(p.size((8, 16)), (13.0, 12.0));
            assert_eq!(t.x(), 0);
        });
        suite.test("placement and delete", || {
            let mut t = standard();
            t.apc(format!("a=T,i=7,p=1,f=32,s=1,v=1,C=1;{}", base64(&RED)));
            assert!(t.placement(Source::Kitty, 7, None).is_some());
            assert_eq!(pixel(&t.placements()[0]), RED);
            assert_eq!(t.x(), 0);
            t.apc("a=d,d=i,i=7");
            assert!(t.placements().is_empty());
        });
        suite.test("delete visible preserves history", || {
            let mut t = fixture(8, 3);
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,c=1,r=1;/wAA/w==");
            t.feed("\r\n\r\n\r\n");
            t.apc("a=p,i=7,p=2,C=1,c=1,r=1");
            assert_eq!(t.placements().len(), 2);
            t.apc("a=d,d=A");
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!((p.placement_id, t.screen_row(p)), (Some(1), -1));
            assert_eq!(t.apc("a=p,i=7,p=3,C=1,c=1,r=1"), "\x1b_Gi=7,p=3;OK\x1b\\");
            assert_eq!(t.placements().len(), 2);
        });
        suite.test("kitty-graphics-apc-response", || {
            let mut t = T::new(80, 24);
            sized(&mut t, 8, 16);
            assert_eq!(t.query("\x1b_Ga=t,t=d,f=24,i=1,s=1,v=2,c=10,r=1;////////\x1b\\"), "\x1b_Gi=1;OK\x1b\\");
        });
        suite.test("kitty-graphics-apc-cancelled-or-aborted-is-discarded", || {
            for ending in [b"\x18".as_slice(), b"\x1a", b"\x9b"] {
                let mut t = T::new(80, 24);
                sized(&mut t, 8, 16);
                t.feed([b"\x1b_Ga=t,f=24,s=1,v=1,i=7;AAAA".as_slice(), ending].concat());
                assert!(t.query("\x1b_Ga=p,i=7\x1b\\").starts_with("\x1b_Gi=7;ENOENT"), "{ending:x?}");
            }
        });
        suite.test("kittygfx-query-validates-image-data", || {
            let mut t = kitty_terminal(5, 5);
            assert!(t.apc("a=q,f=24,s=1,v=1,i=31;AAA=").starts_with("\x1b_Gi=31;EINVAL"));
            assert!(!kitty_stored(&mut t, 31));
        });
        suite.test("kittygfx-valid-query-does-not-replace-or-store-image", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=31;/wAA"), kitty_ok("i=31"));
            assert_eq!(t.apc("a=q,f=24,s=1,v=1,i=31;AAAA"), kitty_ok("i=31"));
            assert_eq!(t.apc("a=p,i=31,C=1"), kitty_ok("i=31"));
            assert_eq!(pixel(t.placement(Source::Kitty, 31, None).unwrap()), [255, 0, 0, 255]);
        });
        suite.test("kittygfx-image-id-and-number-are-mutually-exclusive-for-every-action", || {
            let mut t = kitty_terminal(5, 5);
            for input in [
                "a=q,f=24,s=1,v=1,i=1,I=2,p=3;AAAA",
                "a=t,f=24,s=1,v=1,i=1,I=2,p=3;AAAA",
                "a=T,f=24,s=1,v=1,i=1,I=2,p=3;AAAA",
                "a=p,i=1,I=2,p=3",
                "a=d,d=a,i=1,I=2,p=3",
                "a=f,i=1,I=2,p=3;AAAA",
                "a=a,i=1,I=2,p=3",
                "a=c,i=1,I=2,p=3",
            ] {
                assert!(t.apc(input).starts_with("\x1b_Gi=1,I=2,p=3;EINVAL"), "{input}");
            }
            assert_eq!(t.count(Source::Kitty), 0);
            assert!(!kitty_stored(&mut t, 1));
        });
        suite.test("kittygfx-conflicting-identifiers-are-rejected-before-mutation", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=1;/wAA"), kitty_ok("i=1"));
            assert!(t.apc("a=p,i=1,I=2,p=7,C=1").starts_with("\x1b_Gi=1,I=2,p=7;E"));
            assert_eq!(t.count(Source::Kitty), 0);
            assert_eq!(t.apc("a=p,i=1,p=7,C=1"), kitty_ok("i=1,p=7"));
            assert_eq!(t.count(Source::Kitty), 1);
            assert!(t.apc("a=d,d=i,i=1,I=2,p=7").starts_with("\x1b_Gi=1,I=2,p=7;E"));
            assert_eq!(t.count(Source::Kitty), 1);
            assert_eq!(t.apc("a=d,d=i,i=1,I=2,p=7,q=2"), "");
            assert_eq!(t.count(Source::Kitty), 1);
        });
        suite.test("kittygfx-chunked-success-response-uses-initial-identifiers", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=2,I=93,p=7,m=1;AAAA"), "");
            assert_eq!(t.apc("m=0;AAAA"), kitty_ok("i=1,I=93,p=7"));
        });
        suite.test("kittygfx-chunked-error-response-uses-initial-identifiers", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=41,p=7,m=1;AA=="), "");
            assert!(t.apc("m=0;AA==").starts_with("\x1b_Gi=41,p=7;EINVAL"));
        });
        suite.test("kittygfx-more-chunks-with-q-1", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=T,f=24,t=d,i=1,s=1,v=2,c=10,r=1,m=1,q=1;////"), "");
            assert_eq!(t.apc("m=0;////"), "");
        });
        suite.test("kittygfx-more-chunks-with-q-0", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,t=d,s=1,v=2,c=10,r=1,m=1,i=1,q=0;////"), "");
            assert_eq!(t.apc("m=0;////"), kitty_ok("i=1"));
        });
        suite.test("kittygfx-more-chunks-with-chunk-increasing-q", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,t=d,s=1,v=2,c=10,r=1,m=1,i=1,q=0;////"), "");
            assert_eq!(t.apc("m=0,q=1;////"), "");
        });
        suite.test("kittygfx-delete-aborts-chunked-image-load", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=2,i=1,m=1;AAAA"), "");
            assert_eq!(t.apc("a=d"), "");
            assert_eq!(t.apc("a=t,f=24,s=1,v=2,i=1,m=1;AAAA"), "");
            assert_eq!(t.apc("m=0;AAAA"), kitty_ok("i=1"));
            assert!(kitty_stored(&mut t, 1));
        });
        suite.test("kittygfx-non-direct-transmission-abandons-chunked-image-load", || {
            let directory = std::env::temp_dir().join(format!("retty-kitty-{}", std::process::id()));
            std::fs::create_dir_all(&directory).unwrap();
            let file = directory.join("pixel.rgb");
            std::fs::write(&file, [1, 2, 3]).unwrap();
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=2,i=1,m=1;AAAA"), "");
            let path = retty_tests::encode::base64(file.to_str().unwrap().as_bytes());
            assert_eq!(t.apc(format!("a=t,t=f,f=24,s=1,v=1,i=2;{path}")), kitty_ok("i=2"));
            assert!(!kitty_stored(&mut t, 1));
            assert_eq!(t.apc("a=p,i=2,C=1"), kitty_ok("i=2"));
            assert_eq!(pixel(t.placement(Source::Kitty, 2, None).unwrap()), [1, 2, 3, 255]);
            std::fs::remove_dir_all(directory).unwrap();
        });
        suite.test("kittygfx-uppercase-id-delete-preserves-image-when-placement-does-not-match", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=1;AAAA"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=d,d=I,i=1,p=7"), "");
            assert!(kitty_stored(&mut t, 1));
        });
        suite.test("kittygfx-default-format-is-rgba", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,t=d,i=1,s=1,v=2,c=10,r=1;///////////"), kitty_ok("i=1"));
        });
        suite.test("kittygfx-test-valid-u32-expect-invalid-image-id", || {
            let mut t = kitty_terminal(5, 5);
            assert!(t.apc("a=p,i=4294967295").starts_with("\x1b_Gi=4294967295;ENOENT"));
        });
        suite.test("kittygfx-test-valid-i32-expect-invalid-image-id", || {
            let mut t = kitty_terminal(5, 5);
            assert!(t.apc("a=p,i=1,z=-2147483648").starts_with("\x1b_Gi=1;ENOENT"));
        });
        suite.test("kittygfx-letter-for-a-number-key-is-malformed", || {
            for keys in
                ["a=T,i=q,f=24,s=1,v=1", "a=T,i=1,f=24,s=x,v=1", "a=TT,i=1,f=24,s=1,v=1", "a=1,i=1,f=24,s=1,v=1"]
            {
                let mut t = fixture(10, 5);
                assert_eq!(t.apc(format!("{keys};AAAA")), "", "{keys}");
                assert!(t.placements().is_empty(), "{keys}");
            }
        });
        suite.test("kittygfx-control-character-in-keys-is-malformed", || {
            let mut t = fixture(10, 5);
            assert_eq!(t.apc("a=T,i=1\x00,f=24,s=1,v=1;AAAA"), "");
            assert!(t.placements().is_empty());
        });
        suite.test("kittygfx-no-response-with-no-image-id-or-number", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,t=d,s=1,v=2,c=10,r=1,i=0,I=0;////////"), "");
        });
        suite.test("kittygfx-no-response-with-no-image-id-or-number-load-and-display", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=T,f=24,t=d,s=1,v=2,c=10,r=1,i=0,I=0;////////"), "");
        });
        suite.test("kittygfx-retransmit-same-id-removes-existing-placements", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=2,C=1;////////"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=p,i=1,C=1"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=p,i=1,p=7,C=1"), kitty_ok("i=1,p=7"));
            assert_eq!(t.count(Source::Kitty), 3);
            assert_eq!(t.apc("a=t,t=d,f=24,i=1,s=1,v=2;AAAAAAAA"), kitty_ok("i=1"));
            assert_eq!(t.count(Source::Kitty), 0);
            assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=2,C=1;////////"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=2,C=1;AAAAAAAA"), kitty_ok("i=1"));
            assert_eq!(t.count(Source::Kitty), 1);
        });
        suite.test("kittygfx-chunked-retransmit-same-id-keeps-image-until-it-ends", || {
            for (end, stored) in [("m=0;AAAAAAAAAAAA", true), ("m=0;AA==", false), ("a=d,d=I,i=2", false)] {
                let mut t = kitty_terminal(5, 5);
                assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=2,C=1;////////"), kitty_ok("i=1"));
                assert_eq!(t.apc("a=t,t=d,f=24,i=1,s=1,v=4,m=1;AAAA"), "");
                assert_eq!(t.count(Source::Kitty), 1, "{end}");
                t.apc(end);
                assert_eq!(t.count(Source::Kitty), 0, "{end}");
                assert_eq!(kitty_stored(&mut t, 1), stored, "{end}");
            }
        });
        suite.test("kittygfx-display-clamps-cell-offsets", || {
            let mut t = T::new(5, 5);
            sized(&mut t, 10, 20);
            assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=1,c=2,r=1,X=99,Y=99,C=1;AAAA"), kitty_ok("i=1"));
            let p = t.placement(Source::Kitty, 1, None).unwrap();
            assert_eq!(p.offset, (9, 19));
            assert_eq!(p.size((10, 20)), (11.0, 1.0));
        });
        suite.test("kittygfx-placement-bounds-cursor-movement-for-untrusted-dimensions", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=T,t=d,f=24,i=1,s=1,v=1,c=4294967295,r=4294967295;////"), kitty_ok("i=1"));
            assert_eq!(t.count(Source::Kitty), 1);
            assert_eq!(t.history() + t.lines(), 10);
        });
        suite.test("kittygfx-placement-moves-cursor-past-a-tall-image", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,t=d,f=24,i=1,s=1,v=1;////"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=p,i=1,p=1,c=5,r=8"), kitty_ok("i=1,p=1"));
            assert_eq!(t.apc("a=p,i=1,p=2,C=1"), kitty_ok("i=1,p=2"));
            let first = t.placement(Source::Kitty, 1, Some(1)).unwrap().row;
            let second = t.placement(Source::Kitty, 1, Some(2)).unwrap().row;
            assert_eq!(second - first, 8);
        });
        suite.test("kittygfx-unknown-format-responds-with-einval", || {
            let mut t = kitty_terminal(5, 5);
            assert!(t.apc("a=t,f=42,t=d,i=31,s=1,v=1;AAAA").starts_with("\x1b_Gi=31;EINVAL"));
            assert!(!kitty_stored(&mut t, 31));
        });
        suite.test("kittygfx-unknown-format-on-query-responds-with-einval", || {
            let mut t = kitty_terminal(5, 5);
            assert!(t.apc("a=q,f=42,t=d,i=31,s=1,v=1;AAAA").starts_with("\x1b_Gi=31;EINVAL"));
        });
        suite.test("kittygfx-zero-format-is-rgba", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=0,t=d,i=1,s=1,v=2,c=10,r=1;///////////"), kitty_ok("i=1"));
        });
        suite.test("kittygfx-unknown-format-with-q-3-has-no-response", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=42,t=d,i=31,q=3,s=1,v=1;AAAA"), "");
        });
        suite.test("kittygfx-out-of-range-display-keys-are-tolerated", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=T,f=24,t=d,i=31,s=1,v=1,C=2,U=2;AAAA"), kitty_ok("i=31"));
        });
        suite.test("kittygfx-number-based-transmission-assigns-smallest-free-id", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,I=42;/wAA"), kitty_ok("i=1,I=42"));
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=2;/wAA"), kitty_ok("i=2"));
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,I=43;/wAA"), kitty_ok("i=3,I=43"));
            assert_eq!(t.apc("a=d,d=I,i=1"), "");
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,I=44;/wAA"), kitty_ok("i=1,I=44"));
            for id in 1..=3 {
                assert!(kitty_stored(&mut t, id), "{id}");
            }
        });
        suite.test("kittygfx-number-based-id-assignment-does-not-replace-client-image", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=2147483647;/wAA"), kitty_ok("i=2147483647"));
            assert_eq!(t.apc("a=p,i=2147483647,C=1"), kitty_ok("i=2147483647"));
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,I=42;AAD/"), kitty_ok("i=1,I=42"));
            assert_eq!(t.count(Source::Kitty), 1);
            assert_eq!(pixel(t.placement(Source::Kitty, 2_147_483_647, None).unwrap()), [255, 0, 0, 255]);
        });
        suite.test("kittygfx-implicit-id-assignment-does-not-replace-client-image", || {
            let mut t = kitty_terminal(5, 5);
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=2147483647;/wAA"), kitty_ok("i=2147483647"));
            assert_eq!(t.apc("a=p,i=2147483647,C=1"), kitty_ok("i=2147483647"));
            assert_eq!(t.apc("a=t,f=24,s=1,v=1;AAD/"), "");
            assert_eq!(t.count(Source::Kitty), 1);
            assert_eq!(pixel(t.placement(Source::Kitty, 2_147_483_647, None).unwrap()), [255, 0, 0, 255]);
        });
        suite.test("kittygfx-placements-created-after-a-full-reset-are-retained", || {
            let mut t = kitty_terminal(80, 24);
            t.feed("\x1bc");
            assert_eq!(t.apc("a=t,f=24,s=1,v=1,i=1;AAAA"), kitty_ok("i=1"));
            assert_eq!(t.apc("a=p,i=1,p=1,C=1"), kitty_ok("i=1,p=1"));
            assert_eq!(t.apc("a=p,i=1,p=2,C=1"), kitty_ok("i=1,p=2"));
            assert_eq!(t.count(Source::Kitty), 2);
        });
    });
}

fn file_command(path: &[u8]) -> String {
    format!("a=T,t=f,i=7,p=1,f=32,s=1,v=1,C=1;{}", base64(path))
}

/// Descriptors this process holds open on `path`.
fn descriptors_on(path: &[u8]) -> usize {
    let target =
        std::fs::canonicalize(OsStr::from_bytes(path)).unwrap_or_else(|_| PathBuf::from(OsStr::from_bytes(path)));
    (0..4096).filter(|&fd| descriptor_path(fd).is_some_and(|open| open == target)).count()
}

#[cfg(target_os = "macos")]
fn descriptor_path(fd: i32) -> Option<PathBuf> {
    let mut buffer = [0u8; libc::PATH_MAX as usize];
    if unsafe { libc::fcntl(fd, libc::F_GETPATH, buffer.as_mut_ptr()) } == -1 {
        return None;
    }
    let length = buffer.iter().position(|&b| b == 0)?;
    Some(PathBuf::from(OsStr::from_bytes(&buffer[..length])))
}

#[cfg(not(target_os = "macos"))]
fn descriptor_path(fd: i32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/self/fd/{fd}")).ok()
}

fn kitty_files(suite: &mut Suite) {
    suite.area("kitty files", |suite| {
        cases(
            suite,
            "transfer",
            vec![
                ("slice", ("O=3,S=4", true)),
                ("remaining-file", ("O=3", true)),
                ("past-end", ("O=99,S=4", false)),
                ("oversized-read", ("O=3,S=99", false)),
            ],
            |(parameters, valid)| {
                let dir = TempDir::new(&format!("transfer-{parameters}"));
                let file = dir.0.join("pixel.rgba");
                std::fs::write(&file, [b"hdr".as_slice(), &RED].concat()).unwrap();
                let mut t = standard();
                let reply = t.apc(format!(
                    "a=T,t=f,i=7,p=1,f=32,s=1,v=1,C=1,{parameters};{}",
                    base64(file.as_os_str().as_bytes())
                ));
                assert_eq!(t.placements().is_empty(), !valid);
                if valid {
                    assert_eq!(reply, "\x1b_Gi=7,p=1;OK\x1b\\");
                    assert_eq!(pixel(&t.placements()[0]), RED);
                } else {
                    assert!(reply.starts_with("\x1b_Gi=7,p=1;EINVAL:"), "{reply:?}");
                }
                assert!(file.exists());
            },
        );
        cases(
            suite,
            "policy",
            [
                "dev-null",
                "dev-missing",
                "proc",
                "sys",
                "missing",
                "directory",
                "fifo",
                "dev-symlink",
                "unreadable",
                "embedded-nul",
            ]
            .into_iter()
            .map(|kind| (kind, kind))
            .collect(),
            |kind| {
                let dir = TempDir::new(&format!("policy-{kind}"));
                let valid = dir.0.join("pixel.rgba");
                std::fs::write(&valid, RED).unwrap();
                let valid_path = valid.as_os_str().as_bytes().to_vec();
                let path: Vec<u8> = match kind {
                    "dev-null" => b"/dev/null".to_vec(),
                    "dev-missing" => b"/dev/retty-missing".to_vec(),
                    "proc" => b"/proc/self/cmdline".to_vec(),
                    "sys" => b"/sys/kernel/retty-missing".to_vec(),
                    "missing" => dir.0.join("missing.rgba").as_os_str().as_bytes().to_vec(),
                    "directory" => dir.0.as_os_str().as_bytes().to_vec(),
                    "fifo" => {
                        let path = dir.0.join("pipe.rgba");
                        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
                        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
                        path.as_os_str().as_bytes().to_vec()
                    }
                    "dev-symlink" => {
                        let path = dir.0.join("zero.rgba");
                        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
                        path.as_os_str().as_bytes().to_vec()
                    }
                    "unreadable" => {
                        if unsafe { libc::geteuid() } == 0 {
                            return;
                        }
                        let path = dir.0.join("secret.rgba");
                        std::fs::write(&path, GREEN).unwrap();
                        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
                        path.as_os_str().as_bytes().to_vec()
                    }
                    _ => [valid_path.as_slice(), b"\0suffix"].concat(),
                };
                let mut t = standard();
                let descriptors = descriptors_on(&path);
                for _ in 0..if kind == "embedded-nul" { 1 } else { 64 } {
                    let reply = t.apc(file_command(&path));
                    assert!(reply.starts_with("\x1b_Gi=7,p=1;EBADF:"), "{reply:?}");
                    assert!(t.placements().is_empty());
                }
                assert_eq!(descriptors_on(&path), descriptors);
                if matches!(kind, "fifo" | "unreadable" | "dev-symlink") {
                    assert!(std::fs::symlink_metadata(OsStr::from_bytes(&path)).is_ok());
                }
                assert_eq!(t.apc(file_command(&valid_path)), "\x1b_Gi=7,p=1;OK\x1b\\");
                assert_eq!(pixel(&t.placements()[0]), RED);
            },
        );
        suite.test("protected paths share error", || {
            let mut reply = None;
            for path in [
                "/dev/null",
                "/dev/retty-missing",
                "/proc/self/cmdline",
                "/proc/retty-missing",
                "/sys/kernel/retty-missing",
            ] {
                let mut t = T::new(20, 6);
                let got = t.apc(file_command(path.as_bytes()));
                assert_eq!(&got, reply.get_or_insert_with(|| got.clone()), "{path}");
            }
            assert!(reply.unwrap().starts_with("\x1b_Gi=7,p=1;EBADF:"));
        });
    });
}

fn scrolling(suite: &mut Suite) {
    suite.area("scrolling", |suite| {
        suite.test("placements scroll unless fixed", || {
            let mut t = fixture(10, 10);
            t.set_history(10);
            t.feed("\x1b[?80h\x1bPq~\x1b\\\x1b[?80l\x1b[6;1H");
            t.apc("a=T,i=1,f=32,s=1,v=1,c=1,r=2,C=1,q=2;/wAA/w==");
            t.feed("\x1b[10;1H\n\n\n");
            let rows: Vec<(Source, i64)> = t.placements().iter().map(|p| (p.source, t.screen_row(p))).collect();
            assert_eq!(rows, [(Source::Sixel, 0), (Source::Kitty, 2)]);
            t.feed("\n".repeat(20));
            let rows: Vec<(Source, i64)> = t.placements().iter().map(|p| (p.source, t.screen_row(p))).collect();
            assert_eq!(rows, [(Source::Sixel, 0)]);
        });
        cases(
            suite,
            "margins",
            vec![
                ("above-region", (0, 1, 0)),
                ("inside-region", (2, 1, 1)),
                ("below-region", (4, 1, 4)),
                ("straddles-top", (0, 2, 0)),
            ],
            |(row, rows, expected)| {
                let mut t = fixture(10, 6);
                t.feed(format!("\x1b[{};1H", row + 1));
                t.apc(format!("a=T,i=7,p=1,f=32,s=1,v=1,C=1,r={rows},c=1;/wAA/w=="));
                t.feed("\x1b[2;4r\x1b[4;1H\n");
                assert_eq!(t.placements().len(), 1);
                assert_eq!(t.screen_row(&t.placements()[0]), expected);
            },
        );
        cases(
            suite,
            "reverse margins",
            vec![("above-region", (0, 0)), ("inside-region", (2, 3)), ("below-region", (4, 4))],
            |(row, expected)| {
                let mut t = fixture(10, 6);
                t.feed(format!("\x1b[{};1H", row + 1));
                t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,r=1,c=1;/wAA/w==");
                t.feed("\x1b[2;4r\x1b[2;1H\x1bM");
                assert_eq!(t.placements().len(), 1);
                let p = &t.placements()[0];
                assert_eq!(t.screen_row(p), expected);
                assert_eq!(t.history(), 0);
                assert_eq!(pixel(p), RED);
            },
        );
        suite.test("scrolled placement retains image", || {
            let mut t = fixture(8, 2);
            t.set_history(2);
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,r=1,c=1;/wAA/w==");
            t.feed("zero\r\none\r\ntwo\r\nthree");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.screen_row(&t.placements()[0]), -2);
            t.feed("\r\nfour\r\nfive");
            assert!(t.placements().is_empty());
            t.feed("\x1b[H");
            assert_eq!(t.apc("a=p,i=7,p=2,C=1,c=1,r=1"), "\x1b_Gi=7,p=2;OK\x1b\\");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.screen_row(&t.placements()[0]), 0);
            assert_eq!(pixel(&t.placements()[0]), RED);
        });
        let mut clipping = Vec::new();
        for reverse in [false, true] {
            for height in [4, 32] {
                clipping.push((if reverse { "down" } else { "up" }, (reverse, height)));
            }
        }
        cases(suite, "kitty clipping", clipping, |(reverse, height): (bool, u32)| {
            let mut t = fixture(10, 6);
            let half = (height / 2) as usize;
            let pixels = [RED.repeat(half), GREEN.repeat(half)].concat();
            t.feed(if reverse { "\x1b[4;1H" } else { "\x1b[2;1H" });
            t.apc(format!("a=T,i=7,p=1,f=32,s=1,v={height},c=1,r=2,C=1;{}", base64(&pixels)));
            t.feed(format!("\x1b[2;5r{}", if reverse { "\x1b[2;1H\x1bM" } else { "\x1b[5;1H\n" }));
            assert_eq!(t.placements().len(), 1);
            let p = &t.placements()[0];
            assert_eq!((t.screen_row(p), p.rows), (if reverse { 4 } else { 1 }, 1));
            assert_eq!(p.size((8, 16)), (8.0, 16.0));
            assert_eq!(p.image.height(), height / 2);
            for y in 0..p.image.height() {
                assert_eq!(p.image.pixel(0, y), if reverse { RED } else { GREEN });
            }
            t.feed(if reverse { "\x1bM" } else { "\n" });
            assert!(t.placements().is_empty());
            t.apc("a=p,i=7,p=2,c=1,r=2,C=1");
            assert_eq!(t.placements().len(), 1);
            let image = &t.placements()[0].image;
            assert_eq!(image.height(), height);
            assert_eq!((image.pixel(0, 0), image.pixel(0, height - 1)), (RED, GREEN));
        });
        cases(
            suite,
            "kitty clipping geometry",
            vec![
                ("native-up", ("", 1, 16, 8, false, 8, (1.0, 8.0), 0, GREEN)),
                ("native-down", ("", 1, 16, 8, true, 16, (1.0, 16.0), 0, RED)),
                ("offset-up", (",Y=10", 1, 6, 14, false, 14, (1.0, 14.0), 0, GREEN)),
                ("offset-down", (",Y=10", 1, 6, 14, true, 6, (1.0, 6.0), 10, RED)),
                ("columns-up", (",c=1", 4, 8, 8, false, 8, (8.0, 16.0), 0, GREEN)),
                ("columns-down", (",c=1", 4, 8, 8, true, 8, (8.0, 16.0), 0, RED)),
            ],
            |(keys, width, red, green, reverse, image_height, shown, offset, color)| {
                let mut t = fixture(10, 6);
                let pixels = [RED.repeat(width * red), GREEN.repeat(width * green)].concat();
                t.feed(if reverse { "\x1b[4;1H" } else { "\x1b[2;1H" });
                t.apc(format!("a=T,i=7,p=1,f=32,s={width},v={},C=1{keys};{}", red + green, base64(&pixels)));
                assert_eq!(t.placements().len(), 1);
                assert_eq!(t.placements()[0].rows, 2);
                t.feed(format!("\x1b[2;5r{}", if reverse { "\x1b[2;1H\x1bM" } else { "\x1b[5;1H\n" }));
                assert_eq!(t.placements().len(), 1);
                let p = &t.placements()[0];
                assert_eq!((t.screen_row(p), p.rows, p.offset.1), (if reverse { 4 } else { 1 }, 1, offset));
                assert_eq!(p.image.height(), image_height);
                assert_eq!(p.size((8, 16)), shown);
                for y in 0..p.image.height() {
                    assert_eq!(p.image.pixel(0, y), color);
                }
            },
        );
        suite.test("sixel region clip still deletes", || {
            let mut t = fixture(10, 6);
            t.feed("\x1b[2;1H\x1bPq#1;2;100;0;0#1~~-~~-~~-~~\x1b\\");
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.placements()[0].rows, 2);
            t.feed("\x1b[2;5r\x1b[5;1H\n");
            assert!(t.placements().is_empty());
        });
        cases(
            suite,
            "kitty horizontal margins",
            vec![
                ("left-outside", (0, 1, 2)),
                ("inside", (3, 1, 1)),
                ("right-outside", (8, 1, 2)),
                ("straddles-left", (1, 2, 2)),
            ],
            |(column, columns, expected)| {
                let mut t = fixture(10, 6);
                t.feed(format!("\x1b[3;{}H", column + 1));
                t.apc(format!("a=T,i=7,p=1,f=32,s=1,v=1,C=1,r=1,c={columns};/wAA/w=="));
                t.feed("\x1b[?69h\x1b[3;8s\x1b[2;5r\x1b[5;3H\n");
                assert_eq!(t.placements().len(), 1);
                let p = &t.placements()[0];
                assert_eq!((t.screen_row(p), p.column), (expected, column));
                assert_eq!(t.history(), 0);
            },
        );
        cases(suite, "kitty line editing", vec![("insert-line", "\x1b[L"), ("delete-line", "\x1b[M")], |command| {
            let mut t = fixture(10, 6);
            t.feed("\x1b[3;1H");
            t.apc("a=T,i=7,p=1,f=32,s=1,v=1,C=1,r=1,c=1;/wAA/w==");
            t.feed(format!("\x1b[2;5r\x1b[2;1H{command}"));
            assert_eq!(t.placements().len(), 1);
            assert_eq!(t.screen_row(&t.placements()[0]), 2);
        });
        let kitty = "\x1b_Ga=T,i=7,p=1,f=32,s=1,v=1,C=1,c=1,r=1;/wAA/w==\x1b\\";
        let sixel = "\x1bPq#1;2;100;0;0#1~\x1b\\";
        let margins = "\x1b[?69h\x1b[3;8s\x1b[2;5r";
        cases(
            suite,
            "image paths",
            vec![
                ("kitty-dl-fullscreen", (format!("\x1b[3;1H{kitty}"), "\x1b[1;1H\x1b[M".to_owned(), 2, 1)),
                ("kitty-il-fullscreen", (format!("\x1b[3;1H{kitty}"), "\x1b[1;1H\x1b[L".to_owned(), 2, 1)),
                ("kitty-dl-margins", (format!("\x1b[3;4H{kitty}"), format!("{margins}\x1b[2;3H\x1b[M"), 2, 1)),
                ("kitty-ri-margins", (format!("\x1b[3;4H{kitty}"), format!("{margins}\x1b[2;3H\x1bM"), 3, 1)),
                (
                    "kitty-clip-margins",
                    (
                        "\x1b[2;4H\x1b_Ga=T,i=7,p=1,f=32,s=1,v=1,C=1,c=1,r=2;/wAA/w==\x1b\\".to_owned(),
                        format!("{margins}\x1b[5;3H\n"),
                        1,
                        1,
                    ),
                ),
                (
                    "kitty-wide-margins",
                    (
                        "\x1b[3;4H\x1b_Ga=T,i=7,p=1,f=32,s=1,v=1,C=1,c=20,r=1;/wAA/w==\x1b\\".to_owned(),
                        "\x1b[?69h\x1b[3;10s\x1b[2;5r\x1b[5;3H\n".to_owned(),
                        1,
                        1,
                    ),
                ),
                ("sixel-dl-fullscreen", (format!("\x1b[3;1H{sixel}"), "\x1b[1;1H\x1b[M".to_owned(), 1, 1)),
                ("sixel-dl-region", (format!("\x1b[3;1H{sixel}"), "\x1b[2;5r\x1b[2;1H\x1b[M".to_owned(), 1, 1)),
                ("sixel-il-region", (format!("\x1b[3;1H{sixel}"), "\x1b[2;5r\x1b[2;1H\x1b[L".to_owned(), 3, 1)),
                ("sixel-ind-margins", (format!("\x1b[3;4H{sixel}"), format!("{margins}\x1b[5;3H\n"), 1, 1)),
            ],
            |(place, command, row, rows)| {
                let mut t = fixture(10, 6);
                t.feed(place);
                assert_eq!(t.placements().len(), 1);
                let column = t.placements()[0].column;
                t.feed(command);
                assert_eq!(t.placements().len(), 1);
                let p = &t.placements()[0];
                assert_eq!((t.screen_row(p), p.rows, p.column), (row, rows, column));
            },
        );
    });
}

fn iterm(suite: &mut Suite) {
    suite.area("iterm", |suite| {
        cases(
            suite,
            "sizing",
            vec![
                ("cell-width", ("width=2", (16, 8))),
                ("pixel-width", ("width=12px", (12, 6))),
                ("percent-width", ("width=25%", (16, 8))),
                ("stretch", ("width=2;height=2;preserveAspectRatio=0", (16, 32))),
            ],
            |(options, expected)| {
                let mut t = fixture(8, 6);
                t.feed(inline(options, &png(8, 4, RED)));
                assert_eq!(t.decode(), 1);
                assert_eq!(t.placements().len(), 1);
                let p = &t.placements()[0];
                assert_eq!((p.source, size(&p.image)), (Source::ITerm, expected));
                assert_eq!((p.columns, p.rows), (expected.0.div_ceil(8) as usize, expected.1.div_ceil(16) as usize));
                assert_eq!(pixel(p), RED);
                assert_eq!(t.cursor(), (0, 0));
            },
        );
        suite.test("cursor moves past the image", || {
            let mut t = fixture(8, 6);
            t.feed(format!(
                "\x1b]1337;File=inline=1;width=2;height=2;preserveAspectRatio=0:{}\x07",
                base64(&png(8, 4, RED))
            ));
            assert_eq!(t.cursor(), (2, 1));
        });
        suite.test("report cell size", || {
            let mut t = standard();
            t.term.set_pixel_scale(2.0);
            assert_eq!(t.query("\x1b]1337;ReportCellSize\x07"), "\x1b]1337;ReportCellSize=8.00;4.00;2.00\x07");
        });
        suite.test("inline media is ignored", || {
            let mut t = standard();
            t.feed(format!("\x1b]1337;File=inlineMedia=1:{}\x07", base64(b"RIFF")));
            assert!(t.placements().is_empty());
            assert!(t.term.take_events().is_empty());
            assert_eq!(t.term.next_decode_job().map(|job| job.id()), None);
        });
        suite.test("decode keeps many placements", || {
            let mut t = fixture(20, 20);
            for i in 0..129 {
                t.feed(format!("\x1b[{};{}H", i / 20 + 1, i % 20 + 1));
                t.apc(format!("a=T,i={},f=32,s=1,v=1,C=1,q=2;AAD//w==", i + 1));
            }
            t.feed(format!("\x1b[16;1H{}", inline("", &png(8, 16, RED))));
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), 130);
            assert_eq!(t.count(Source::Kitty), 129);
            let p = t.placements().iter().find(|p| p.source == Source::ITerm).unwrap();
            assert_eq!((p.column, t.screen_row(p), pixel(p)), (0, 15, RED));
        });
        let mut boundary = Vec::new();
        for length in [16 * 1024 * 1024 - 1, 16 * 1024 * 1024, 16 * 1024 * 1024 + 2] {
            for ending in ["\x07", "\x1b\\"] {
                boundary.push((if ending.len() == 1 { "BEL" } else { "ST" }, (length, ending)));
            }
        }
        cases(suite, "payload boundary", boundary, |(length, ending): (usize, &str)| {
            let image = png(8, 16, RED);
            let mut padded = image.clone();
            padded.resize(length * 3 / 4, 0);
            let payload = base64(&padded).trim_end_matches('=').to_owned();
            assert_eq!(payload.len(), length);
            let mut t = standard();
            t.feed("\x1b]1337;File=inline=1;doNotMoveCursor=1:");
            for chunk in payload.as_bytes().chunks(65521) {
                t.feed(chunk);
            }
            assert!(t.placements().is_empty());
            for byte in ending.bytes() {
                t.feed([byte]);
            }
            let accepted = length <= 16 * 1024 * 1024;
            assert_eq!(t.placements().len(), usize::from(accepted));
            if accepted {
                assert_eq!(t.decode(), 1);
                assert_eq!(pixel(&t.placements()[0]), RED);
            }
            t.feed(format!("\x1b[2;1H{}X", inline("", &image)));
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), usize::from(accepted) + 1);
            assert_eq!(pixel(t.placements().last().unwrap()), RED);
            assert_eq!(t.row_text(t.line(1)).trim(), "X");
            assert_eq!(t.query("\x1b[6n"), "\x1b[2;2R");
        });
        let mut interrupted = Vec::new();
        for length in [70 * 1024, 16 * 1024 * 1024 + 1] {
            for (tag, cancel) in [("CAN", "\x18"), ("SUB", "\x1a"), ("CSI", "\x1b[31m"), ("non-ASCII", "\u{e9}\x1b\\")]
            {
                interrupted.push((tag, (length, cancel)));
            }
        }
        cases(suite, "payload interrupted", interrupted, |(length, cancel): (usize, &str)| {
            let mut t = standard();
            t.feed("\x1b]1337;File=inline=1;doNotMoveCursor=1:");
            let chunk = vec![b'A'; 65521];
            let mut offset = 0;
            while offset < length {
                let part = chunk.len().min(length - offset);
                t.feed(&chunk[..part]);
                offset += part;
            }
            assert!(t.placements().is_empty());
            t.feed(cancel);
            assert_eq!(t.query("X\x1b[6n"), "\x1b[1;2R");
            assert_eq!(t.row_text(t.line(0)).trim(), "X");
            assert!(t.placements().is_empty());
            assert_eq!(t.decode(), 0);
            t.feed(format!("\x1b]1337;File=inline=1;doNotMoveCursor=1:{}\x07", base64(&png(8, 16, GREEN))));
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), 1);
            assert_eq!(pixel(&t.placements()[0]), GREEN);
        });
        cases(
            suite,
            "pending decode",
            vec![("erase", "erase"), ("reset", "reset"), ("screen-switch", "screen-switch"), ("replace", "replace")],
            |action| {
                let mut t = standard();
                t.feed(inline("", &png(8, 16, RED)));
                assert_eq!(t.placements().len(), 1);
                assert_eq!(pixel(&t.placements()[0])[3], 0);
                match action {
                    "erase" => t.feed("\x1b[2J"),
                    "reset" => t.feed("\x1bc"),
                    "screen-switch" => t.feed("\x1b[?1049h"),
                    _ => t.feed(inline("", &png(8, 16, GREEN))),
                }
                t.decode();
                let primary = t.term.primary().placements();
                if matches!(action, "erase" | "reset") {
                    assert!(primary.is_empty());
                } else {
                    assert_eq!(primary.len(), 1);
                    assert_eq!(pixel(&primary[0]), if action == "replace" { GREEN } else { RED });
                    if action == "screen-switch" {
                        assert!(t.placements().is_empty());
                    }
                }
            },
        );
        cases(
            suite,
            "decode failure recovery",
            vec![("truncated-image-data", true), ("invalid-image-data", false)],
            |truncate| {
                let good = png(8, 16, GREEN);
                let idat = good.windows(4).position(|w| w == b"IDAT").unwrap();
                let mut bad = good.clone();
                if truncate {
                    bad.truncate(idat + 4);
                } else {
                    bad[idat + 4] ^= 0x7f;
                }
                let mut t = standard();
                t.feed(inline("", &bad));
                assert_eq!(t.decode(), 1);
                assert!(t.placements().is_empty());
                t.feed(inline("", &good));
                assert_eq!(t.decode(), 1);
                assert_eq!(t.placements().len(), 1);
                assert_eq!(pixel(&t.placements()[0]), GREEN);
            },
        );
        suite.test("queue saturation recovery", || {
            let image = png(8, 16, GREEN);
            let mut t = fixture(20, 20);
            let transmit = |t: &mut T, slot: usize| {
                t.feed(format!("\x1b[{};{}H{}", slot / 20 + 1, slot % 20 + 1, inline("", &image)))
            };
            transmit(&mut t, 0);
            transmit(&mut t, 1);
            let running: Vec<_> = (0..2).map(|_| t.term.next_decode_job().unwrap()).collect();
            for slot in 2..130 {
                transmit(&mut t, slot);
            }
            assert_eq!(t.placements().len(), 130);
            transmit(&mut t, 130);
            assert_eq!(t.placements().len(), 130);
            for job in running {
                let decoded = job.decode();
                t.term.finish_decode(job.id(), decoded);
            }
            assert_eq!(t.decode(), 128);
            assert_eq!(t.placements().len(), 130);
            for p in t.placements() {
                assert_eq!((size(&p.image), pixel(p)), ((8, 16), GREEN));
            }
            transmit(&mut t, 130);
            assert_eq!(t.decode(), 1);
            assert!(t.placements().iter().any(|p| t.screen_row(p) == 6 && p.column == 10 && size(&p.image) == (8, 16)));
            assert_eq!(t.placements().len(), 131);
        });
        suite.test("finishing an unknown decode is ignored", || {
            let mut t = standard();
            t.term.finish_decode(99, Some(Image::new(1, 1, RED.to_vec())));
            assert!(t.placements().is_empty());
            t.feed(inline("", &png(8, 16, RED)));
            assert_eq!(t.decode(), 1);
            assert_eq!(pixel(&t.placements()[0]), RED);
        });
    });
}

fn white_kitty(t: &mut T, id: u32, compressed: &str) -> String {
    t.apc(format!("a=t,i={id},f=32,s=4096,v=4096,o=z;{compressed}"))
}

fn white_4096() -> String {
    base64(&zlib(&vec![0xff; 4096 * 4096 * 4]))
}

fn held(t: &T) -> u64 {
    let mut seen = HashSet::new();
    t.placements()
        .iter()
        .filter(|p| seen.insert(p.image.data().as_ptr()))
        .map(|p| u64::from(p.image.width()) * u64::from(p.image.height()) * 4)
        .sum()
}

fn quota(suite: &mut Suite) {
    suite.area("quota", |suite| {
        suite.test("kitty evicts oldest unplaced", || {
            let mut t = standard();
            let compressed = white_4096();
            for id in 1..=6 {
                assert_eq!(white_kitty(&mut t, id, &compressed), format!("\x1b_Gi={id};OK\x1b\\"));
            }
            assert_eq!(t.apc("a=p,i=1,C=1"), "\x1b_Gi=1;ENOENT:No such image\x1b\\");
            assert_eq!(t.apc("a=p,i=2,p=1,c=1,r=1,C=1"), "\x1b_Gi=2,p=1;OK\x1b\\");
            assert_eq!(t.placements().len(), 1);
        });
        suite.test("kitty keeps visible placement", || {
            let mut t = standard();
            let compressed = white_4096();
            for id in 1..=6 {
                assert_eq!(white_kitty(&mut t, id, &compressed), format!("\x1b_Gi={id};OK\x1b\\"));
                if id == 1 {
                    t.apc("a=p,i=1,p=1,c=1,r=1,C=1");
                }
            }
            assert_eq!(t.placements().len(), 1);
            assert_eq!((t.placements()[0].id, pixel(&t.placements()[0])), (1, WHITE));
            assert_eq!(t.apc("a=p,i=2,p=2,c=1,r=1,C=1"), "\x1b_Gi=2,p=2;ENOENT:No such image\x1b\\");
            assert_eq!(t.apc("a=p,i=6,p=6,c=1,r=1,C=1"), "\x1b_Gi=6,p=6;OK\x1b\\");
            assert_eq!(t.placements().len(), 2);
        });
        suite.test("across screens with pending decode", || {
            let mut t = standard();
            let compressed = white_4096();
            for id in 1..=6 {
                if id == 2 {
                    t.feed("\x1b[?47h");
                }
                assert_eq!(white_kitty(&mut t, id, &compressed), format!("\x1b_Gi={id};OK\x1b\\"));
                if id <= 2 {
                    t.apc(format!("a=p,i={id},p=1,c=1,r=1,C=1"));
                }
                if id == 2 {
                    t.feed(format!("\x1b[2;1H{}", inline("", &png(8, 16, RED))));
                }
            }
            assert_eq!(t.term.primary().placements().len(), 1);
            assert_eq!(t.placements().len(), 2);
            assert_eq!(t.decode(), 1);
            assert_eq!(t.term.primary().placements().len(), 1);
            assert_eq!(t.term.primary().placements()[0].id, 1);
            assert!(t.placements().iter().any(|p| p.source == Source::Kitty && p.id == 2 && pixel(p) == WHITE));
            assert!(t.placements().iter().any(|p| p.source == Source::ITerm && pixel(p) == RED));
            assert_eq!(t.apc("a=p,i=6,p=2,c=1,r=1,C=1"), "\x1b_Gi=6,p=2;OK\x1b\\");
        });
        suite.test("iterm decode keeps visible kitty", || {
            let mut t = standard();
            t.apc(format!("a=T,i=1,p=1,f=32,s=4096,v=4096,o=z,z=-2000,c=1,r=1,C=1,q=2;{}", white_4096()));
            t.feed(format!("\x1b[2;1H{}", inline("", &png(8, 16, RED))));
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), 2);
            assert!(t.placement(Source::Kitty, 1, None).is_some());
            assert_eq!(pixel(&t.placements()[1]), RED);
        });
        suite.test("iterm keeps visible translucent images", || {
            let mut t = standard();
            let draw = format!("\x1b[1;1H{}", inline("", &png(2000, 2000, [255, 0, 0, 128])));
            for _ in 0..25 {
                t.feed(&draw);
            }
            assert_eq!(t.decode(), 25);
            for p in t.placements() {
                assert_eq!(size(&p.image), (2000, 2000));
            }
            assert_eq!(t.placements().len(), 20);
            assert!(held(&t) <= QUOTA);
        });
        suite.test("sixel keeps visible transparent images", || {
            let mut t = standard();
            let draw = "\x1b[?80h\x1bP0;1q\"1;1;4096;4096#1;2;100;0;0~\x1b\\";
            for _ in 0..8 {
                t.feed(draw);
            }
            for p in t.placements() {
                assert_eq!(size(&p.image), (4096, 4096));
            }
            assert_eq!(t.placements().len(), 5);
            assert!(held(&t) <= QUOTA);
            t.feed("\x1bP0;0q\"1;1;4096;4096#1;2;100;0;0~\x1b\\");
            assert_eq!(t.placements().len(), 1);
            assert!(t.placements()[0].image.is_opaque());
            t.feed("\x1b[2J\x1bP0;1q\"1;1;4096;4096#1;2;100;0;0~\x1b\\");
            assert_eq!(t.placements().len(), 1);
        });
        suite.test("iterm replaces covered opaque image", || {
            let mut t = standard();
            let encode = |color| inline("", &png(2000, 2000, color));
            t.feed(format!("\x1b[1;1H{}", encode(RED)));
            let translucent = format!("\x1b[2;2H{}", encode([0, 0, 255, 128]));
            for _ in 0..19 {
                t.feed(&translucent);
            }
            assert_eq!(t.decode(), 20);
            assert_eq!(t.placements().len(), 20);
            t.feed(format!("\x1b[1;1H{}", encode(GREEN)));
            assert_eq!(t.decode(), 1);
            assert_eq!(t.placements().len(), 20);
            let opaque: Vec<[u8; 4]> = t.placements().iter().map(pixel).filter(|color| color[3] == 255).collect();
            assert_eq!(opaque, [GREEN]);
        });
    });
}
