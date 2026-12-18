use retty_font::{Bitmap, Fonts, Rendered, Variant};

use crate::support::Suite;

const FONTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts");

pub fn load(files: &[&str], size: f32) -> Fonts {
    let mut fonts = Fonts::new(size, false);
    let mut primary = None;
    for file in files {
        let families = fonts.register(std::fs::read(format!("{FONTS}/{file}")).expect("a test font"));
        primary.get_or_insert(families[0].clone());
    }
    assert!(fonts.set_family(&primary.expect("a font")));
    fonts
}

fn render(fonts: &mut Fonts, text: &str, variant: Variant, antialias: bool) -> Rendered {
    let metrics = fonts.metrics();
    let width = metrics.cell_width * 2 + metrics.cell_width / 3;
    fonts.render(text, variant, antialias, width, metrics.cell_height).expect("a slot")
}

fn ink(bitmap: &Bitmap) -> u64 {
    bitmap.data.iter().map(|&a| u64::from(a)).sum()
}

fn pattern(bitmap: &Bitmap, width: u32) -> Vec<String> {
    (0..bitmap.height)
        .map(|y| {
            (0..width).map(|x| if bitmap.data[(y * bitmap.width + x) as usize] > 127 { '#' } else { '.' }).collect()
        })
        .collect()
}

/// The horizontal center of the ink in rows `rows`.
fn center(bitmap: &Bitmap, rows: std::ops::Range<u32>) -> f32 {
    let (mut sum, mut total) = (0.0, 0.0);
    for y in rows {
        for x in 0..bitmap.width {
            let a = f32::from(bitmap.data[(y * bitmap.width + x) as usize]);
            sum += a * x as f32;
            total += a;
        }
    }
    sum / total
}

/// Cell width, height and baseline, and the underline position, line width
/// and strikeout position, as measured on macOS.
type ExpectedMetrics = (&'static str, f32, u32, u32, u32, f32, f32, f32);

const EXPECTED_METRICS: &[ExpectedMetrics] = &[
    ("CodeNewRoman-Regular.otf", 14.0, 8, 14, 11, 1.8125, 0.9844, 3.4635),
    ("CodeNewRoman-Regular.otf", 20.0, 11, 20, 15, 2.5938, 1.4062, 4.9479),
    ("CodeNewRoman-Regular.otf", 32.0, 18, 32, 24, 4.1562, 2.25, 7.9219),
    ("CozetteVector.ttf", 14.0, 6, 14, 11, 1.0625, 1.0625, 3.5885),
    ("CozetteVector.ttf", 20.0, 9, 20, 16, 1.5312, 1.5312, 5.125),
    ("CozetteVector.ttf", 32.0, 15, 32, 25, 2.4531, 2.4531, 8.2031),
    ("GeistMono-Regular.ttf", 14.0, 8, 16, 13, 1.3906, 0.6875, 4.2917),
    ("GeistMono-Regular.ttf", 20.0, 12, 22, 19, 2.0, 1.0, 6.1302),
    ("GeistMono-Regular.ttf", 32.0, 19, 36, 30, 3.1875, 1.5938, 9.8125),
    ("JetBrainsMonoNoNF-Regular.ttf", 14.0, 8, 18, 15, 2.1562, 0.6875, 4.7552),
    ("JetBrainsMonoNoNF-Regular.ttf", 20.0, 12, 26, 21, 3.0938, 1.0, 6.7969),
    ("JetBrainsMonoNoNF-Regular.ttf", 32.0, 19, 43, 33, 4.9531, 1.5938, 10.875),
    ("JuliaMono-Regular.ttf", 14.0, 8, 16, 14, 1.3906, 0.6875, 4.4323),
    ("JuliaMono-Regular.ttf", 20.0, 12, 24, 19, 2.0, 1.0, 6.3281),
    ("JuliaMono-Regular.ttf", 32.0, 19, 37, 31, 3.1875, 1.5938, 10.1302),
    ("KawkabMono-Regular.ttf", 14.0, 10, 27, 19, 1.0469, 0.6875, 6.0625),
    ("KawkabMono-Regular.ttf", 20.0, 14, 39, 26, 1.5, 1.0, 8.6667),
    ("KawkabMono-Regular.ttf", 32.0, 22, 63, 42, 2.3906, 1.5938, 13.8646),
    ("MonaspaceNeon-Regular.otf", 14.0, 9, 14, 11, 0.4844, 0.5, 3.651),
    ("MonaspaceNeon-Regular.otf", 20.0, 12, 20, 16, 0.6875, 0.7188, 5.2135),
    ("MonaspaceNeon-Regular.otf", 32.0, 20, 32, 26, 1.1094, 1.1406, 8.3438),
    ("NotoSansJavanese.ttf", 14.0, 13, 29, 16, 1.3906, 0.6875, 5.224),
    ("NotoSansJavanese.ttf", 20.0, 18, 40, 23, 1.9844, 0.9844, 7.4635),
    ("NotoSansJavanese.ttf", 32.0, 29, 65, 36, 3.1875, 1.5938, 11.9427),
    ("NotoSerifTibetan.ttf", 14.0, 13, 40, 21, 1.3906, 0.6875, 6.8385),
    ("NotoSerifTibetan.ttf", 20.0, 19, 56, 30, 1.9844, 0.9844, 9.7708),
    ("NotoSerifTibetan.ttf", 32.0, 30, 90, 47, 3.1875, 1.5938, 15.6354),
];

pub fn register(suite: &mut Suite) {
    suite.area("metrics", |suite| {
        for &(file, size, width, height, baseline, underline, line, strike) in EXPECTED_METRICS {
            suite.test(format!("expected/{file}/{size}"), move || {
                let metrics = load(&[file], size).metrics();
                assert_eq!((metrics.cell_width, metrics.cell_height, metrics.baseline), (width, height, baseline));
                let near = |actual: f32, expected: f32| (actual - expected).abs() <= 1.0 / 64.0 + 1e-3;
                assert!(near(metrics.underline_position, underline), "underline {}", metrics.underline_position);
                assert!(near(metrics.line_width, line), "line width {}", metrics.line_width);
                assert!(near(metrics.strikeout_position, strike), "strikeout {}", metrics.strikeout_position);
            });
        }
        suite.test("variable-font-default-instance", || {
            let metrics = load(&["Inconsolata-Regular.ttf"], 20.0).metrics();
            assert_eq!((metrics.cell_width, metrics.cell_height, metrics.baseline), (10, 21, 18));
        });
        suite.test("line-spacing", || {
            let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0);
            fonts.set_size(20.0, 3.4);
            assert_eq!(fonts.metrics().cell_height, 29);
            fonts.set_size(20.0, -5.0);
            assert_eq!(fonts.metrics().cell_height, 26);
            fonts.set_size(14.0, 0.0);
            assert_eq!((fonts.metrics().cell_width, fonts.metrics().cell_height), (8, 18));
        });
    });
    suite.area("faces", |suite| {
        suite.test("register-and-select", || {
            let mut fonts = Fonts::new(20.0, false);
            let bytes = std::fs::read(format!("{FONTS}/GeistMono-Regular.ttf")).unwrap();
            assert_eq!(fonts.register(bytes), ["Geist Mono"]);
            assert!(!fonts.set_family("No Such Family"));
            assert!(fonts.set_family("Geist Mono"));
            assert_eq!(fonts.metrics().cell_width, 12);
        });
        suite.test("bold-and-italic-faces", || {
            let files = [
                "JetBrainsMonoNerdFont-Regular.ttf",
                "JetBrainsMonoNerdFont-Bold.ttf",
                "JetBrainsMonoNerdFont-Italic.ttf",
                "JetBrainsMonoNerdFont-BoldItalic.ttf",
            ];
            let mut family = load(&files, 20.0);
            for (index, file) in files.iter().enumerate() {
                let variant = Variant { bold: index & 1 != 0, italic: index & 2 != 0 };
                let mut alone = load(&[file], 20.0);
                assert_eq!(
                    render(&mut family, "g", variant, true),
                    render(&mut alone, "g", Variant::default(), true),
                    "{file}"
                );
            }
        });
        suite.test("oblique-flagged-only-by-its-angle", || {
            let mut oblique = std::fs::read(format!("{FONTS}/JetBrainsMonoNerdFont-Italic.ttf")).unwrap();
            let tables = usize::from(u16::from_be_bytes([oblique[4], oblique[5]]));
            for record in (0..tables).map(|index| 12 + index * 16) {
                let at = u32::from_be_bytes(oblique[record + 8..record + 12].try_into().unwrap()) as usize;
                match &oblique[record..record + 4] {
                    b"OS/2" => oblique[at + 63] = 0x40,
                    b"head" => oblique[at + 45] &= !0x02,
                    _ => {}
                }
            }
            let regular = std::fs::read(format!("{FONTS}/JetBrainsMonoNerdFont-Regular.ttf")).unwrap();
            for order in [[oblique.clone(), regular.clone()], [regular, oblique]] {
                let mut fonts = Fonts::new(20.0, false);
                for data in order {
                    fonts.register(data);
                }
                assert!(fonts.set_family("JetBrainsMono Nerd Font"));
                for (variant, file) in [
                    (Variant::default(), "JetBrainsMonoNerdFont-Regular.ttf"),
                    (Variant { bold: false, italic: true }, "JetBrainsMonoNerdFont-Italic.ttf"),
                ] {
                    let mut alone = load(&[file], 20.0);
                    let expected = render(&mut alone, "g", Variant::default(), true);
                    assert_eq!(render(&mut fonts, "g", variant, true), expected, "{file}");
                }
            }
        });
        suite.test("synthetic-bold", || {
            let mut fonts = load(&["MonaspaceNeon-Regular.otf"], 32.0);
            let line = fonts.metrics().line_width;
            let regular = render(&mut fonts, "H", Variant::default(), true).mask;
            let bold = render(&mut fonts, "H", Variant { bold: true, italic: false }, true).mask;
            assert!(ink(&bold) as f32 > ink(&regular) as f32 * 1.05, "{} {}", ink(&bold), ink(&regular));
            let rows = 0..regular.height;
            let shift = center(&bold, rows.clone()) - center(&regular, rows);
            assert!((shift - line / 4.0).abs() < 0.2, "shift {shift}");
        });
        suite.test("synthetic-italic", || {
            let mut fonts = load(&["MonaspaceNeon-Regular.otf"], 32.0);
            let baseline = fonts.metrics().baseline;
            let regular = render(&mut fonts, "|", Variant::default(), true).mask;
            let italic = render(&mut fonts, "|", Variant { bold: false, italic: true }, true).mask;
            let lean = |bitmap: &Bitmap| center(bitmap, 4..10) - center(bitmap, baseline - 6..baseline);
            assert!(lean(&regular).abs() < 0.5);
            assert!(lean(&italic) > 2.0, "lean {}", lean(&italic));
            assert!((ink(&italic) as f32 / ink(&regular) as f32 - 1.0).abs() < 0.05);
        });
        suite.test("variable-font-bold-weight", || {
            let mut fonts = load(&["Inconsolata-Regular.ttf"], 32.0);
            let regular = render(&mut fonts, "H", Variant::default(), true).mask;
            let bold = render(&mut fonts, "H", Variant { bold: true, italic: false }, true).mask;
            assert!(ink(&bold) as f32 > ink(&regular) as f32 * 1.2);
            let rows = 0..regular.height;
            assert!((center(&bold, rows.clone()) - center(&regular, rows)).abs() < 0.3);
        });
    });
    suite.area("raster", |suite| {
        suite.test("aliased/cozette-g", || {
            let mut fonts = load(&["CozetteVector.ttf"], 14.0);
            let rendered = render(&mut fonts, "g", Variant::default(), false);
            let expected = [
                ".......", ".......", ".......", ".......", ".......", "..####.", ".#...#.", ".#...#.", ".#...#.",
                ".#...#.", "..####.", ".....#.", ".....#.", "..###..",
            ];
            assert_eq!(pattern(&rendered.mask, 7), expected);
        });
        suite.test("aliased/jetbrains-H", || {
            let mut fonts = load(&["JetBrainsMonoNerdFont-Regular.ttf"], 14.0);
            let rendered = render(&mut fonts, "H", Variant::default(), false);
            let expected = [
                "........", "........", "........", "........", "........", ".##...#.", ".##...#.", ".##...#.",
                ".##...#.", ".######.", ".##...#.", ".##...#.", ".##...#.", ".##...#.", ".##...#.", "........",
                "........", "........",
            ];
            assert_eq!(pattern(&rendered.mask, 8), expected);
        });
        #[cfg(target_os = "macos")]
        suite.test("antialiased/jetbrains-g", || {
            let regular = [
                "00000013050000000000",
                "0021cfffecb9ec4b0000",
                "0091ffc9adfaff510000",
                "00e6ea04009fff510000",
                "00fdb7000060ff510000",
                "00f9ca000079ff510000",
                "00b8ff5938d9ff510000",
                "0052f7fffffaff510000",
                "00001166567bff510000",
                "000011122fccfe210000",
                "0000f7ffffffb3000000",
                "000080857f3800000000",
            ];
            let bold = [
                "0000001c120000000000",
                "0021ecfffee8fbb70000",
                "00aafff9e0feffc20000",
                "00f4ff4600baffc20000",
                "00feff0c0066ffc20000",
                "00fcff1f008bffc20000",
                "00d3ffbe5bf0ffc20000",
                "005dfefffffeffc20000",
                "000013949b99ffc20000",
                "00001b2245e8ff850000",
                "0000fcfffffffb160000",
                "0000a3c4c17a09000000",
            ];
            let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf"], 14.0);
            for (variant, expected) in [(Variant::default(), regular), (Variant { bold: true, italic: false }, bold)] {
                let mask = render(&mut fonts, "g", variant, true).mask;
                let rows: Vec<String> = (6..18)
                    .map(|y| (0..10).map(|x| format!("{:02x}", mask.data[(y * mask.width + x) as usize])).collect())
                    .collect();
                assert_eq!(rows, expected, "{variant:?}");
            }
        });
        suite.test("aliased-is-two-level", || {
            let mut fonts = load(&["GeistMono-Regular.ttf"], 20.0);
            let rendered = render(&mut fonts, "@", Variant::default(), false);
            assert!(rendered.mask.data.iter().all(|&a| a == 0 || a == 255));
            assert!(ink(&rendered.mask) > 0);
        });
        suite.test("antialiased-is-darkened", || {
            let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0);
            let antialiased = render(&mut fonts, "H", Variant::default(), true).mask;
            let aliased = render(&mut fonts, "H", Variant::default(), false).mask;
            let ratio = ink(&antialiased) as f32 / ink(&aliased) as f32;
            assert!((1.05..1.4).contains(&ratio), "ratio {ratio}");
        });
        suite.test("bitmap-font", || {
            let mut fonts = load(&["spleen-8x16.otb"], 16.0);
            assert_eq!((fonts.metrics().cell_width, fonts.metrics().cell_height), (8, 16));
            let rendered = render(&mut fonts, "A", Variant::default(), false);
            let expected = [
                "........", "........", ".#####..", "##...##.", "##...##.", "##...##.", "#######.", "##...##.",
                "##...##.", "##...##.", "##...##.", "##...##.", "........", "........", "........", "........",
            ];
            assert_eq!(pattern(&rendered.mask, 8), expected);
        });
        suite.test("outline-font-draws-its-strike-unantialiased", || {
            let file =
                concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/fonts/terminus/TerminessNerdFontMono-Regular.ttf");
            let mut fonts = Fonts::new(16.0, false);
            let families = fonts.register(std::fs::read(file).expect("the Terminess font"));
            assert!(fonts.set_family(&families[0]));
            let rendered = render(&mut fonts, "m", Variant::default(), false);
            let stems = "#..#..#.";
            let expected = [&["........"; 8][..], &["######.."], &[stems; 6], &["........"; 2]].concat();
            assert_eq!(pattern(&rendered.mask, 8), expected);
        });
        suite.test("private-use-glyphs", || {
            let mut fonts = load(&["JetBrainsMonoNerdFont-Regular.ttf"], 20.0);
            let mut plain = load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0);
            for text in ["\u{e0b0}", "\u{f024b}", "\u{3c9}"] {
                assert!(ink(&render(&mut fonts, text, Variant::default(), true).mask) > 0, "{text}");
            }
            let notdef = render(&mut plain, "\u{f024b}", Variant::default(), true);
            assert_ne!(render(&mut fonts, "\u{f024b}", Variant::default(), true), notdef);
        });
        suite.test("pen-starts-at-the-cell", || {
            let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0);
            let rendered = render(&mut fonts, "|", Variant::default(), true).mask;
            let middle = fonts.metrics().cell_width as f32 / 2.0 - 0.5;
            assert!((center(&rendered, 0..rendered.height) - middle).abs() < 0.5);
        });
    });
    suite.area("fallback", |suite| {
        suite.test("by-script", || {
            let mut alone = load(&["JetBrainsMonoNoNF-Regular.ttf"], 32.0);
            let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf", "NotoSansDevanagari.ttf"], 32.0);
            for text in ["क", "क्षि"] {
                let fallback = render(&mut fonts, text, Variant::default(), true);
                assert!(fallback.has_mask && fallback.color.is_none());
                assert_ne!(fallback, render(&mut alone, text, Variant::default(), true), "{text}");
            }
        });
        suite.test("cluster-shapes-in-one-face", || {
            let mut fonts = load(&["NotoSansDevanagari.ttf"], 32.0);
            let conjunct = render(&mut fonts, "क्षि", Variant::default(), true).mask;
            let mut parts = load(&["NotoSansDevanagari.ttf"], 32.0);
            let mut overlay = Bitmap::new(conjunct.width, conjunct.height);
            for part in ["क", "्", "ष", "ि"] {
                for (sum, a) in
                    overlay.data.iter_mut().zip(render(&mut parts, part, Variant::default(), true).mask.data)
                {
                    *sum = (*sum).max(a);
                }
            }
            assert_ne!(conjunct, overlay);
            assert!(ink(&conjunct) > 0);
        });
        suite.test("fallback-family-goes-first", || {
            let icon = "\u{f121}";
            let with = |file: &str| {
                let mut fonts = load(&["JetBrainsMonoNoNF-Regular.ttf"], 32.0);
                let mut family = String::new();
                for other in ["JetBrainsMonoNerdFont-Regular.ttf", "CozetteVector.ttf"] {
                    let families = fonts.register(std::fs::read(format!("{FONTS}/{other}")).expect("a test font"));
                    if other == file {
                        family.clone_from(&families[0]);
                    }
                }
                assert!(fonts.set_fallback_family(&family));
                assert!(!fonts.set_fallback_family("No Such Family"));
                render(&mut fonts, icon, Variant::default(), true)
            };
            let nerd = with("JetBrainsMonoNerdFont-Regular.ttf");
            let cozette = with("CozetteVector.ttf");
            assert!(ink(&nerd.mask) > 0 && ink(&cozette.mask) > 0);
            assert_ne!(nerd, cozette, "the fallback family draws what the primary lacks");
        });
        suite.test("system-monospace-families", || {
            let families = retty_font::monospace_families();
            assert!(families.windows(2).all(|pair| pair[0].to_lowercase() <= pair[1].to_lowercase()));
            if cfg!(target_os = "macos") {
                assert!(families.iter().any(|family| family == "Menlo"), "{families:?}");
                assert!(!families.iter().any(|family| family == "Helvetica"), "{families:?}");
            }
        });
        suite.test("text-falls-back-to-plain-faces-before-color-ones", || {
            let mut fonts = load(&["NotoEmoji-Regular.ttf", "ColorTest.ttf", "GeistMono-Regular.ttf"], 20.0);
            let rendered = render(&mut fonts, "A", Variant::default(), true);
            assert!(rendered.has_mask && rendered.color.is_none(), "a plain face draws the text");
            let mut fonts = load(&["NotoEmoji-Regular.ttf", "ColorTest.ttf"], 20.0);
            assert!(render(&mut fonts, "A", Variant::default(), true).color.is_some(), "only a color face has it");
        });
        suite.test("missing-everywhere-draws-notdef", || {
            let mut fonts = load(&["GeistMono-Regular.ttf"], 20.0);
            let rendered = render(&mut fonts, "\u{10ffff}", Variant::default(), true);
            assert!(rendered.has_mask && rendered.color.is_none());
        });
    });
    suite.area("colr", |suite| {
        let draw = |text: &str| {
            let mut fonts = load(&["ColorTest.ttf"], 32.0);
            render(&mut fonts, text, Variant::default(), true)
        };
        let sample = move |text: &str, points: &[(f32, f32)]| -> Vec<[u8; 4]> {
            let rendered = draw(text);
            let color = rendered.color.expect("a color glyph");
            let pixel = |x: u32, y: u32| {
                let i = ((y * color.width + x) * 4) as usize;
                [color.data[i], color.data[i + 1], color.data[i + 2], color.data[i + 3]]
            };
            let painted: Vec<(u32, u32)> = (0..color.height)
                .flat_map(|y| (0..color.width).map(move |x| (x, y)))
                .filter(|&(x, y)| pixel(x, y)[3] > 200)
                .collect();
            let (left, right) =
                (painted.iter().map(|p| p.0).min().unwrap(), painted.iter().map(|p| p.0).max().unwrap());
            let (top, bottom) =
                (painted.iter().map(|p| p.1).min().unwrap(), painted.iter().map(|p| p.1).max().unwrap());
            points
                .iter()
                .map(|&(fx, fy)| {
                    let x = left + ((right - left) as f32 * fx).round() as u32;
                    let y = top + ((bottom - top) as f32 * fy).round() as u32;
                    pixel(x, y)
                })
                .collect()
        };
        let red = |p: [u8; 4]| p[0] > 200 && p[2] < 60 && p[3] == 255;
        let blue = |p: [u8; 4]| p[2] > 200 && p[0] < 60 && p[3] == 255;
        suite.test("v0-layers-in-palette-colors", move || {
            let pixels = sample("A", &[(0.2, 0.5), (0.8, 0.5)]);
            assert!(red(pixels[0]) && blue(pixels[1]), "{pixels:?}");
            assert!(!draw("A").has_mask, "a color glyph draws no coverage");
        });
        suite.test("v1-linear-gradient", move || {
            let pixels = sample("B", &[(0.0, 0.5), (0.5, 0.5), (1.0, 0.5)]);
            assert!(red(pixels[0]) && blue(pixels[2]), "{pixels:?}");
            assert!(pixels[1][0] > 60 && pixels[1][2] > 60, "blended in the middle: {pixels:?}");
        });
        suite.test("v1-radial-gradient", move || {
            let pixels = sample("C", &[(0.5, 0.5), (0.02, 0.02), (0.98, 0.98)]);
            assert!(red(pixels[0]) && blue(pixels[1]) && blue(pixels[2]), "{pixels:?}");
        });
        suite.test("v1-sweep-counterclockwise", move || {
            let pixels = sample("D", &[(0.95, 0.45), (0.95, 0.55)]);
            assert!(pixels[0][0] > pixels[0][2], "red just past the start, above the axis: {pixels:?}");
            assert!(pixels[1][2] > pixels[1][0], "blue just before the end, below it: {pixels:?}");
        });
        suite.test("v1-transform", move || {
            let full = draw("A").color.expect("a color glyph");
            let ink = |data: &[u8]| data.chunks(4).filter(|p| p[3] > 0).count();
            let half = draw("E").color.expect("a color glyph");
            let ratio = ink(&half.data) as f32 / ink(&full.data) as f32;
            assert!((ratio - 0.25).abs() < 0.05, "scaled to half each way: {ratio}");
            let green = sample("E", &[(0.5, 0.5)])[0];
            assert!(green[1] > 200 && green[0] < 60 && green[2] < 60, "{green:?}");
        });
        suite.test("foreground-palette-entry", move || {
            let white = sample("F", &[(0.5, 0.5)])[0];
            assert_eq!(white, [255; 4]);
        });
        suite.test("plain-glyph-stays-a-mask", move || {
            let plain = draw("x");
            assert!(plain.color.is_none() && plain.has_mask);
        });
    });
    let emoji = {
        let mut fonts = Fonts::new(32.0, true);
        fonts.set_family("Apple Color Emoji") && fonts.set_family("Menlo")
    };
    suite.area("emoji", |suite| {
        suite.optional("color-glyphs", emoji, || {
            let mut fonts = Fonts::new(32.0, true);
            assert!(fonts.set_family("Menlo"));
            for text in ["😀", "👍🏼", "👩‍💻", "♥️", "⚡", "🇩🇪", "1️⃣"] {
                let rendered = render(&mut fonts, text, Variant::default(), true);
                assert!(rendered.color.is_some() && !rendered.has_mask, "{text}");
            }
            for text in ["♥", "⚡\u{fe0e}", "A"] {
                let rendered = render(&mut fonts, text, Variant::default(), true);
                assert!(rendered.color.is_none() && rendered.has_mask, "{text}");
            }
            let mixed = render(&mut fonts, "😀x", Variant::default(), true);
            assert!(mixed.color.is_some() && mixed.has_mask);
        });
        suite.optional("centered-in-the-cell", emoji, || {
            let mut fonts = Fonts::new(32.0, true);
            assert!(fonts.set_family("Menlo"));
            let rendered = render(&mut fonts, "😀", Variant::default(), true);
            let color = rendered.color.unwrap();
            let inked: Vec<u32> = (0..color.height)
                .filter(|&y| (0..color.width).any(|x| color.data[((y * color.width + x) * 4 + 3) as usize] > 0))
                .collect();
            let (top, bottom) = (inked[0], color.height - 1 - inked[inked.len() - 1]);
            assert!(top.abs_diff(bottom) <= 2, "top {top} bottom {bottom}");
        });
    });
}
