use std::sync::Arc;

use retty_font::{Bitmap, Sprite, Variant, draw_sprite};
use retty_render::{CellGlyphs, Frame, FrameCell, Glyphs, Rgb, Sprites, Style, Text, View};
use retty_terminal::Underline;
use retty_tests::term::T;

use crate::font::fonts::load;
use crate::support::Suite;

const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };
const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

fn glyphs(sprites: Sprites) -> Glyphs {
    Glyphs::new(load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0), true, sprites)
}

fn cell(text: Text) -> FrameCell {
    FrameCell { text, fg: WHITE, width: 1, ..FrameCell::default() }
}

fn underlined(text: Text, underline: Underline, color: Rgb) -> FrameCell {
    FrameCell { underline, underline_color: color, ..cell(text) }
}

/// The mask of atlas entry `index`, a slot wide.
fn mask(glyphs: &Glyphs, index: usize) -> Bitmap {
    let atlas = glyphs.atlas();
    let region = atlas.entry(index).mask;
    let side = atlas.size() as usize;
    let mut bitmap = Bitmap::new(region.width, region.height);
    for y in 0..region.height as usize {
        let from = (region.y as usize + y) * side + region.x as usize;
        bitmap.data[y * region.width as usize..][..region.width as usize]
            .copy_from_slice(&atlas.pixels()[from..from + region.width as usize]);
    }
    bitmap
}

fn inked_rows(bitmap: &Bitmap, width: u32) -> Vec<u32> {
    (0..bitmap.height).filter(|&y| (0..width).any(|x| bitmap.data[(y * bitmap.width + x) as usize] > 127)).collect()
}

fn inked_columns(bitmap: &Bitmap, y: u32) -> Vec<u32> {
    (0..bitmap.width).filter(|&x| bitmap.data[(y * bitmap.width + x) as usize] > 127).collect()
}

const FIRA: &str = "../../../assets/fonts/fira-code/FiraCodeNerdFontMono-Regular.ttf";
const JETBRAINS: &str = "../../../assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf";
const IOSEVKA: &str = "../../../assets/fonts/iosevka/IosevkaTermNerdFontMono-Regular.ttf";

/// The cells of a one-row terminal fed `bytes`, with ligatures.
fn ligature_row(glyphs: &mut Glyphs, bytes: &str) -> Vec<FrameCell> {
    let mut t = T::new(12, 1);
    t.feed(bytes);
    let mut frame = Frame::default();
    frame.update_ligatures(&mut t.term, &View::default(), glyphs);
    frame.cells().to_vec()
}

fn shaped(cells: &[FrameCell]) -> usize {
    cells.iter().filter(|cell| matches!(cell.text, Text::Shaped(_))).count()
}

/// The row `cells` draw, their glyphs blended over each other as the
/// renderer blends them.
fn composed(glyphs: &mut Glyphs, cells: &[FrameCell]) -> Bitmap {
    let width = glyphs.fonts().metrics().cell_width;
    let height = glyphs.atlas().slot(1).1;
    let mut row = Bitmap::new(width * (cells.len() as u32 + 1), height);
    for (x, cell) in cells.iter().enumerate() {
        let Some(index) = glyphs.cell(cell).unwrap().text else { continue };
        let slot = mask(glyphs, index);
        for y in 0..slot.height {
            for sx in 0..slot.width {
                let (a, b) = (
                    &mut row.data[(y * row.width + x as u32 * width + sx) as usize],
                    slot.data[(y * slot.width + sx) as usize],
                );
                *a = (u32::from(*a) + u32::from(b) - u32::from(*a) * u32::from(b) / 255) as u8;
            }
        }
    }
    row
}

pub fn register(suite: &mut Suite) {
    suite.test("ligatures-draw-as-the-whole-run", || {
        let cases: [(&str, f32, &[&str]); 6] = [
            (FIRA, 39.0, &["->", "!=", "===", "!==X", "<=>", "|>", "www", "a->b"]),
            (JETBRAINS, 20.0, &["->", "!=", "===", "!==X", "<=>", "|>"]),
            (IOSEVKA, 20.0, &["->", "!=", "===", "!==X", "<=>", "|>"]),
            ("GeistMono-Regular.ttf", 20.0, &["->", ">=", "===", "!==X"]),
            ("MonaspaceNeon-Regular.otf", 50.0, &["->", "===", "!==X", "mill"]),
            ("KawkabMono-Regular.ttf", 20.0, &["\u{628}\u{628}"]),
        ];
        for (font, size, texts) in cases {
            let mut glyphs = Glyphs::new(load(&[font], size), true, Sprites::default());
            let mut fonts = load(&[font], size);
            for text in texts {
                let cells = &ligature_row(&mut glyphs, text)[..text.chars().count()];
                let drawn = composed(&mut glyphs, cells);
                let whole = fonts.render(text, Variant::default(), true, drawn.width, drawn.height).unwrap().mask;
                let worst = drawn.data.iter().zip(&whole.data).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
                assert!(worst <= 2, "{font} {text}: {worst}");
                if font != "MonaspaceNeon-Regular.otf" || *text == "mill" {
                    assert!(shaped(cells) > 0, "{font} {text}");
                    let mut t = T::new(12, 1);
                    t.feed(text);
                    let mut plain = Frame::default();
                    plain.update(&mut t.term, &View::default());
                    let alone = composed(&mut glyphs, &plain.cells()[..cells.len()]);
                    assert!(alone.data.iter().zip(&whole.data).any(|(&a, &b)| a.abs_diff(b) > 2), "{font} {text}");
                }
            }
        }
    });
    suite.test("ligatures-break-where-the-look-changes", || {
        let mut glyphs = Glyphs::new(load(&[JETBRAINS], 20.0), true, Sprites::default());
        assert_eq!(shaped(&ligature_row(&mut glyphs, "!= x")), 2);
        assert_eq!(shaped(&ligature_row(&mut glyphs, "!\x1b[44m=\x1b[0m x")), 2);
        for split in ["!\x1b[1m=", "!\x1b[3m=", "!\x1b[31m=", "!\x1b[4m=", "!\x1b[58:5:1m\x1b[4m=", "!=\x1b[2G"] {
            assert_eq!(shaped(&ligature_row(&mut glyphs, split)), 0, "{split:?}");
        }
        let mut t = T::new(12, 1);
        t.feed("!= x");
        t.term.start_selection(t.point(1, 0), false);
        t.term.extend_selection(t.point(3, 0), false);
        let mut frame = Frame::default();
        frame.update_ligatures(&mut t.term, &View::default(), &mut glyphs);
        assert_eq!(shaped(frame.cells()), 0);
        let mut fira = Glyphs::new(load(&[FIRA], 39.0), true, Sprites::default());
        assert_eq!(shaped(&ligature_row(&mut fira, "ifi")), 0);
        assert!(load(&[FIRA], 39.0).shape_run("fi", Variant::default(), false)[1].is_some());
    });
    suite.test("ligatures-follow-the-cursor", || {
        let mut glyphs = Glyphs::new(load(&[JETBRAINS], 20.0), true, Sprites::default());
        let mut t = T::new(12, 2);
        t.feed("!= x\r\n!= x");
        let mut frame = Frame::default();
        frame.update_ligatures(&mut t.term, &View::default(), &mut glyphs);
        assert_eq!((shaped(frame.row(0)), shaped(frame.row(1))), (2, 2));
        t.feed("\x1b[2G");
        frame.update_ligatures(&mut t.term, &View::default(), &mut glyphs);
        assert_eq!(frame.dirty(), [false, true]);
        assert_eq!((shaped(frame.row(0)), shaped(frame.row(1))), (2, 0));
        let hidden = View { cursor_visible: false, ..View::default() };
        frame.update_ligatures(&mut t.term, &hidden, &mut glyphs);
        assert_eq!(frame.dirty(), [false, false]);
        t.feed("\x1b[1;4H");
        frame.update_ligatures(&mut t.term, &View::default(), &mut glyphs);
        assert_eq!(frame.dirty(), [true, true]);
        assert_eq!((shaped(frame.row(0)), shaped(frame.row(1))), (2, 2));
        t.feed("\x1b[1;2H");
        frame.update(&mut t.term, &View::default());
        assert_eq!(frame.dirty(), [true, true]);
        assert_eq!((shaped(frame.row(0)), shaped(frame.row(1))), (0, 0));
    });
    suite.test("ligatures-leave-other-text-alone", || {
        let mut glyphs = Glyphs::new(load(&[JETBRAINS], 20.0), true, Sprites::default());
        let mut t = T::new(40, 1);
        t.feed("terminal na\u{ef}ve \u{754c}\u{9762} e\u{301} \u{2500}\u{2500} \x1b[1mbold\x1b[0m");
        let mut plain = Frame::default();
        plain.update(&mut t.term, &View::default());
        let mut frame = Frame::default();
        frame.update_ligatures(&mut t.term, &View::default(), &mut glyphs);
        assert_eq!(frame.cells(), plain.cells());
        let mut aliased = Glyphs::new(load(&[JETBRAINS], 20.0), false, Sprites::default());
        assert_eq!(shaped(&ligature_row(&mut aliased, "!= x")), 0);
    });
    suite.test("ligature-cells-are-drawn-once", || {
        let mut glyphs = Glyphs::new(load(&[JETBRAINS], 20.0), true, Sprites::default());
        for cell in ligature_row(&mut glyphs, "!= != != !=") {
            glyphs.cell(&cell).unwrap();
        }
        assert_eq!(glyphs.atlas().len(), 2);
    });
    suite.test("status-labels", || {
        let font = "../../../assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf";
        let mut glyphs = Glyphs::new(load(&[font], 48.0), true, Sprites::default());
        let mut t = T::new(24, 1);
        t.feed("12:34 : 14/12 sleep");
        let mut frame = Frame::default();
        frame.update(&mut t.term, &View::default());
        let pane = frame.cells().to_vec();
        frame = Frame::default();
        frame.update_labels(&mut t.term, &mut glyphs);
        let mut draw = |cell: &FrameCell| {
            let index = glyphs.cell(cell).unwrap().text.unwrap();
            mask(&glyphs, index)
        };
        let clock = draw(&frame.cells()[2]);
        let colon = draw(&frame.cells()[6]);
        let top = |bitmap: &Bitmap| inked_rows(bitmap, bitmap.width)[0];
        assert_eq!(top(&colon) - top(&clock), 4);
        let ink = |bitmap: &Bitmap| bitmap.data.iter().map(|&a| u64::from(a)).sum::<u64>();
        for i in [0, 8, 14] {
            assert!(ink(&draw(&frame.cells()[i])) < ink(&draw(&pane[i])));
        }
        assert_eq!(draw(&pane[2]), draw(&pane[6]));
        frame.update_labels(&mut t.term, &mut glyphs);
        assert_eq!(frame.dirty(), [false]);
        t.feed("\r12\x1b[31m:\x1b[0m34");
        frame.update_labels(&mut t.term, &mut glyphs);
        assert_eq!(frame.cells()[2].text, frame.cells()[6].text);
        assert_ne!(frame.cells()[2].fg, frame.cells()[6].fg);
    });
    suite.test("status-labels-keep-pixel-fonts-and-clusters", || {
        let mut glyphs = Glyphs::new(load(&["CozetteVector.ttf"], 13.0), false, Sprites::default());
        let mut t = T::new(16, 1);
        t.feed("12:34 界 e\u{301}");
        let mut frame = Frame::default();
        frame.update_labels(&mut t.term, &mut glyphs);
        assert_eq!(frame.cells()[2].text, Text::Char(':'));
        let mut normal = Frame::default();
        normal.update(&mut t.term, &View::default());
        assert_eq!(frame.cells(), normal.cells());
        let mut modern = Frame::default();
        modern.update_labels(&mut t.term, &mut self::glyphs(Sprites::default()));
        assert_eq!(&modern.cells()[6..], &normal.cells()[6..]);
    });
    suite.test("drawn-once", || {
        let mut glyphs = glyphs(Sprites::default());
        let first = glyphs.cell(&cell(Text::Char('a'))).unwrap();
        assert!(glyphs.atlas_mut().take_dirty().is_some());
        let again = glyphs.cell(&FrameCell { bg: RED, ..cell(Text::Char('a')) }).unwrap();
        assert_eq!(first, again);
        assert_eq!(glyphs.atlas().len(), 1);
        assert_eq!(glyphs.atlas_mut().take_dirty(), None);
        let cluster = glyphs.cell(&cell(Text::Cluster(Arc::from("e\u{301}")))).unwrap();
        let same = glyphs.cell(&cell(Text::Cluster(Arc::from("e\u{301}")))).unwrap();
        assert_eq!(cluster, same);
        assert_ne!(cluster.text, first.text);
        assert_eq!(glyphs.atlas().len(), 2);
    });
    suite.test("blank-cells-draw-nothing", || {
        let mut glyphs = glyphs(Sprites::default());
        assert_eq!(glyphs.cell(&cell(Text::None)).unwrap(), CellGlyphs::default());
        assert_eq!(glyphs.cell(&FrameCell { width: 0, ..cell(Text::Char('a')) }).unwrap(), CellGlyphs::default());
        assert!(glyphs.atlas().is_empty());
    });
    suite.test("styles-are-separate-glyphs", || {
        let mut glyphs = glyphs(Sprites::default());
        let mut seen = Vec::new();
        for style in [Style::empty(), Style::BOLD, Style::ITALIC, Style::BOLD | Style::ITALIC] {
            let entry = glyphs.cell(&FrameCell { style, ..cell(Text::Char('g')) }).unwrap().text.unwrap();
            assert!(!seen.contains(&entry));
            seen.push(entry);
        }
        let faint = glyphs.cell(&FrameCell { style: Style::FAINT, ..cell(Text::Char('g')) }).unwrap();
        assert_eq!(faint.text, Some(seen[0]));
    });
    suite.test("wide-cells-take-two-columns", || {
        let mut glyphs = glyphs(Sprites::default());
        let wide = glyphs.cell(&FrameCell { width: 2, ..cell(Text::Char('界')) }).unwrap().text.unwrap();
        let narrow = glyphs.cell(&cell(Text::Char('a'))).unwrap().text.unwrap();
        let cell_width = glyphs.fonts().metrics().cell_width;
        assert_eq!(glyphs.atlas().entry(wide).mask.width, 2 * cell_width + cell_width / 3);
        assert_eq!(glyphs.atlas().entry(narrow).mask.width, cell_width + cell_width / 3);
    });
    suite.test("sprites-follow-the-settings", || {
        let metrics = load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0).metrics();
        let (width, height) = (metrics.cell_width, metrics.cell_height);
        let mut on = glyphs(Sprites::default());
        let mut off = glyphs(Sprites { geometric: false, powerline: false });
        for c in ['─', '█', '\u{e0b0}', '⠿'] {
            let sprite = draw_sprite(c, width, height, false, true).unwrap();
            let entry = on.cell(&cell(Text::Char(c))).unwrap().text.unwrap();
            let drawn = mask(&on, entry);
            for y in 0..height {
                let row = (y * drawn.width) as usize;
                assert_eq!(
                    drawn.data[row..row + width as usize],
                    sprite.data[(y * width) as usize..][..width as usize]
                );
            }
            let entry = off.cell(&cell(Text::Char(c))).unwrap().text.unwrap();
            let font = mask(&off, entry);
            assert_eq!(font == drawn, Sprite::of(c) == Some(Sprite::Braille), "{c}");
        }
    });
    suite.area("decorations", |suite| {
        suite.test("positions", || {
            let mut glyphs = glyphs(Sprites::default());
            let width = glyphs.fonts().metrics().cell_width;
            let mut rows = |cell: FrameCell| {
                let entry = glyphs.cell(&cell).unwrap().text.unwrap();
                inked_rows(&mask(&glyphs, entry), width)
            };
            assert_eq!(rows(underlined(Text::None, Underline::Single, WHITE)), [23]);
            assert_eq!(rows(underlined(Text::None, Underline::Double, WHITE)), [21, 23]);
            assert_eq!(rows(FrameCell { style: Style::STRIKE, ..cell(Text::None) }), [14]);
            assert_eq!(rows(FrameCell { style: Style::OVERLINE, ..cell(Text::None) }), [0]);
            assert_eq!(rows(underlined(Text::None, Underline::Curly, WHITE)), [21, 22]);
        });
        suite.test("dots-and-dashes", || {
            let mut glyphs = glyphs(Sprites::default());
            let dotted = glyphs.cell(&underlined(Text::None, Underline::Dotted, WHITE)).unwrap().text.unwrap();
            assert_eq!(inked_columns(&mask(&glyphs, dotted), 23), [0, 3, 6, 9]);
            let dashed = glyphs.cell(&underlined(Text::None, Underline::Dashed, WHITE)).unwrap().text.unwrap();
            assert_eq!(inked_columns(&mask(&glyphs, dashed), 23), [0, 1, 2, 3, 6, 7, 8, 9]);
        });
        suite.test("lines-span-the-glyph", || {
            let mut glyphs = glyphs(Sprites::default());
            let width = glyphs.fonts().metrics().cell_width;
            let cell = FrameCell { width: 2, ..underlined(Text::Char('界'), Underline::Single, WHITE) };
            let entry = glyphs.cell(&cell).unwrap().text.unwrap();
            assert_eq!(inked_columns(&mask(&glyphs, entry), 23), (0..2 * width).collect::<Vec<_>>());
        });
        suite.test("underline-in-its-own-color", || {
            let mut glyphs = glyphs(Sprites::default());
            let plain = glyphs.cell(&cell(Text::Char('a'))).unwrap();
            let same = glyphs.cell(&underlined(Text::Char('a'), Underline::Single, WHITE)).unwrap();
            assert!(same.underline.is_none());
            assert_ne!(same.text, plain.text);
            let apart = glyphs.cell(&underlined(Text::Char('a'), Underline::Single, RED)).unwrap();
            assert_eq!(apart.text, plain.text);
            let line = apart.underline.unwrap();
            let other = glyphs.cell(&underlined(Text::Char('b'), Underline::Single, RED)).unwrap();
            assert_eq!(other.underline, Some(line));
            let width = glyphs.fonts().metrics().cell_width;
            assert_eq!(inked_rows(&mask(&glyphs, line), width), [23]);
            assert!(glyphs.atlas().entry(line).has_mask);
        });
    });
    suite.test("frame-cells", || {
        let mut t = T::new(8, 2);
        t.feed("a界\u{1b}[1mb\u{1b}[4:3mc");
        let mut frame = Frame::default();
        frame.update(&mut t.term, &View::default());
        let mut glyphs = glyphs(Sprites::default());
        let found: Vec<CellGlyphs> = frame.row(0).iter().map(|cell| glyphs.cell(cell).unwrap()).collect();
        assert!(found[0].text.is_some() && found[1].text.is_some());
        assert_eq!(found[2], CellGlyphs::default());
        assert!(found[3].text.is_some() && found[4].text.is_some());
        assert!(found[5..].iter().all(|glyphs| *glyphs == CellGlyphs::default()));
        let wide = glyphs.atlas().entry(found[1].text.unwrap()).mask.width;
        assert!(wide > glyphs.atlas().entry(found[0].text.unwrap()).mask.width);
    });
    suite.test("reset", || {
        let mut glyphs = glyphs(Sprites::default());
        glyphs.cell(&cell(Text::Char('a'))).unwrap();
        glyphs.reset(true);
        assert!(glyphs.atlas().is_empty() && glyphs.atlas().allow_large());
        assert_eq!(glyphs.cell(&cell(Text::Char('a'))).unwrap().text, Some(0));
    });
}
