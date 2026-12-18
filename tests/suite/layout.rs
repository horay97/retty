use retty_app::layout::{BarSide, Layout};
use retty_config::{BundledFont, FONTS, Profile, Settings};

use crate::support::Suite;

const LIMIT: u32 = 16384;

pub fn register(suite: &mut Suite) {
    suite.area("layout", |suite| {
        suite.test("outline-font-fills-the-window", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            let font = jetbrains.resolve(24, 100, 10, jetbrains.base_width);
            let layout = Layout::new((1280.0, 800.0), 2.0, LIMIT, &font, 0.0, 1.0, 0.5, None, None);
            assert_eq!(layout.virtual_size, (1280.0, 800.0));
            assert_eq!((layout.capture, layout.native, layout.drawn()), ((2560, 1600), None, (2560, 1600)));
            assert_eq!((layout.origin, layout.area), ((0, 0), (2560, 1600)));
            assert_eq!(layout.burn_in, (1280, 800));
            assert_eq!(layout.grid((29, 52)), (30, 88));
        });

        suite.test("pixel-font-is-drawn-at-its-own-size", || {
            let amber = Profile::builtin("Amber").unwrap();
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            let font = terminess.resolve(24, 100, 10, 1.0);
            let layout = Layout::new((1024.0, 768.0), 2.0, LIMIT, &font, amber.margin_pixels(), 1.0, 0.5, None, None);
            assert_eq!(layout.virtual_size, (512.0, 384.0));
            assert_eq!((layout.capture, layout.native), ((2048, 1536), Some((512, 384))));
            assert_eq!((layout.origin, layout.area), ((9, 9), (494, 366)));
            assert_eq!(layout.burn_in, (1024, 768));
        });

        suite.test("status-bar-takes-a-line-at-an-edge", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            let font = jetbrains.resolve(24, 100, 10, jetbrains.base_width);
            let bottom =
                Layout::new((1280.0, 800.0), 2.0, LIMIT, &font, 0.0, 1.0, 0.5, Some((BarSide::Bottom, 52)), None);
            assert_eq!(bottom.virtual_size, (1280.0, 800.0));
            assert_eq!((bottom.origin, bottom.area), ((0, 0), (2560, 1548)));
            assert_eq!(bottom.bar, Some([0, 1548, 2560, 52]));

            let amber = Profile::builtin("Amber").unwrap();
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            let font = terminess.resolve(24, 100, 10, 1.0);
            let top = Layout::new(
                (1024.0, 768.0),
                2.0,
                LIMIT,
                &font,
                amber.margin_pixels(),
                1.0,
                0.5,
                Some((BarSide::Top, 16)),
                None,
            );
            assert_eq!(top.virtual_size, (512.0, 384.0));
            assert_eq!((top.origin, top.area), ((9, 25), (494, 350)));
            assert_eq!(top.bar, Some([0, 0, 512, 16]));
        });

        suite.test("bars-are-as-tall-as-an-odd-cell", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            let font = jetbrains.resolve(24, 100, 10, jetbrains.base_width);
            let bars = Some((BarSide::Bottom, 37));
            let layout = Layout::new((1280.0, 800.0), 2.0, LIMIT, &font, 0.0, 1.0, 0.5, bars, Some(37));
            assert_eq!(layout.menu, Some([0, 0, 2560, 37]));
            assert_eq!(layout.bar, Some([0, 1563, 2560, 37]));
            assert_eq!(layout.drawn(), (2560, 1600));
            let top =
                Layout::new((1280.0, 800.0), 2.0, LIMIT, &font, 0.0, 1.0, 0.5, Some((BarSide::Top, 37)), Some(37));
            assert_eq!(top.bar, Some([0, 37, 2560, 37]));
            assert!(top.origin.1 >= 74, "{:?}", top.origin);
        });

        suite.test("only-whole-pixel-fonts-skip-the-crt", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            let at = |width| jetbrains.resolve(24, width, 10, jetbrains.base_width);
            assert!(retty_app::layout::unscaled(&at(100), 2.0));
            assert!(retty_app::layout::unscaled(&at(150), 2.0));
            assert!(!retty_app::layout::unscaled(&at(80), 2.0));
            assert!(!retty_app::layout::unscaled(&at(100), 1.5));
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            assert!(!retty_app::layout::unscaled(&terminess.resolve(24, 100, 10, 1.0), 2.0));
        });

        suite.test("bars-stay-inside-the-capture", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            for font_width in [50, 60, 80, 100, 120, 150] {
                for scale in [1.0, 1.5, 2.0] {
                    let font = jetbrains.resolve(24, font_width, 10, jetbrains.base_width);
                    let layout = Layout::new(
                        (1680.0, 1050.0),
                        scale,
                        LIMIT,
                        &font,
                        0.0,
                        1.0,
                        0.5,
                        Some((BarSide::Bottom, 34)),
                        Some(34),
                    );
                    let (w, h) = layout.drawn();
                    for [x, y, width, height] in [layout.bar, layout.menu].into_iter().flatten() {
                        assert!(
                            x + width <= w && y + height <= h,
                            "{font_width} at {scale}: {:?} in {w}x{h}",
                            layout.bar
                        );
                    }
                }
            }
        });

        suite.test("fractional-scale-at-texture-limit", || {
            let font = BundledFont::SYSTEM.resolve(10, 100, 0, 1.0);
            for limit in [8192, LIMIT] {
                let window = (256.0, limit as f32 / 2.0);
                let bar = Some((BarSide::Bottom, 17));
                let layout = Layout::new(window, 1.25, limit, &font, 0.0, 1.0, 0.5, bar, None);
                assert_eq!(layout.capture, (512, limit));
                assert_eq!(layout.bar, Some([0, limit - 17, 512, 17]));
                assert_eq!(layout.origin.1 + layout.area.1, limit - 17);
            }
        });

        suite.test("smallest-pixel-font-keeps-its-size", || {
            let unscii = BundledFont::find("UNSCII_8_SCALED").unwrap();
            let font = unscii.resolve(6, 100, 0, unscii.base_width);
            let layout = Layout::new((3360.0, 1890.0), 2.0, LIMIT, &font, 0.0, 1.0, 0.5, None, None);
            assert_eq!((layout.capture, layout.native), ((8960, 5040), Some((8960, 2520))));
        });

        suite.test("textures-fit-the-gpu", || {
            for (window, scale) in [((3360.0, 1890.0), 2.0), ((1890.0, 3360.0), 2.0), ((5120.0, 2880.0), 1.5)] {
                for limit in [8192, LIMIT] {
                    for (font, size, width) in FONTS.iter().flat_map(|font| {
                        Settings::FONT_SIZE.flat_map(move |size| [50, 75, 100, 150].map(|width| (font, size, width)))
                    }) {
                        let resolved = font.resolve(size, width, 10, font.base_width);
                        let bar = Some((BarSide::Bottom, 17));
                        let layout = Layout::new(window, scale, limit, &resolved, 13.0, 1.0, 1.0, bar, Some(17));
                        for (w, h) in [layout.capture, layout.drawn(), layout.burn_in] {
                            assert!(w <= limit && h <= limit, "{} {size}px {width}%: {w}x{h} > {limit}", font.name);
                        }
                    }
                }
            }
        });

        suite.test("menu-bar-takes-the-top-line", || {
            let amber = Profile::builtin("Amber").unwrap();
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            let font = terminess.resolve(24, 100, 10, 1.0);
            let margin = amber.margin_pixels();
            let top =
                Layout::new((1024.0, 768.0), 2.0, LIMIT, &font, margin, 1.0, 0.5, Some((BarSide::Top, 16)), Some(16));
            assert_eq!(top.menu, Some([0, 0, 512, 16]));
            assert_eq!(top.bar, Some([0, 16, 512, 16]));
            assert_eq!((top.origin, top.area), ((9, 41), (494, 334)));
            let bottom = Layout::new(
                (1024.0, 768.0),
                2.0,
                LIMIT,
                &font,
                margin,
                1.0,
                0.5,
                Some((BarSide::Bottom, 16)),
                Some(16),
            );
            assert_eq!(bottom.menu, Some([0, 0, 512, 16]));
            assert_eq!((bottom.origin, bottom.area), ((9, 25), (494, 334)));
            assert_eq!(bottom.bar, Some([0, 368, 512, 16]));
            let alone = Layout::new((1024.0, 768.0), 2.0, LIMIT, &font, margin, 1.0, 0.5, None, None);
            assert_eq!(alone.menu, None);
        });

        suite.test("menu-bar-titles", || {
            let palette = retty_app::status::Palette::NEUTRAL;
            let (_, spans) = retty_app::menus::compose(None, &palette, 80);
            assert_eq!(spans, vec![1..7, 7..13, 13..19, 19..25, 25..31], "File Edit View Pane Help");
            let (narrow, cut) = retty_app::menus::compose(Some(1), &palette, 14);
            assert_eq!(cut, vec![1..7, 7..13]);
            let mut t = retty_tests::term::T::new(14, 1);
            t.feed(narrow);
            let text: String = (0..14).map(|column| t.text(t.at(column, 0))).collect();
            assert_eq!(text.trim_end(), "  File  Edit");
            let lit = retty_terminal::Color::Rgb(palette.bright.r, palette.bright.g, palette.bright.b);
            assert_ne!(t.at(2, 0).bg, lit);
            assert_eq!(t.at(8, 0).bg, lit, "the open menu's title is lit");
            assert_eq!(retty_app::menus::entries(0).last(), Some(&Some(retty_model::Action::Quit)));
            assert!(retty_app::menus::entries(2).contains(&Some(retty_model::Action::ToggleMenuBar)));
        });

        suite.test("rounding-remainder-sits-above-the-grid", || {
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            let font = terminess.resolve(24, 100, 10, 1.0);
            let layout = Layout::new((1024.0, 801.0), 1.0, LIMIT, &font, 4.0, 1.0, 0.5, None, None);
            assert_eq!(layout.virtual_size, (512.0, 401.0));
            assert_eq!((layout.origin, layout.area), ((2, 3), (508, 396)));
        });
    });
}
