use retty_font::{Atlas, Bitmap, ColorBitmap, Region, Sprite, draw_sprite};

use crate::support::Suite;

pub mod fonts;

const SIZES: [(u32, u32); 6] = [(7, 15), (8, 16), (9, 17), (11, 21), (12, 24), (18, 36)];

fn draw(c: u32, (w, h): (u32, u32)) -> Bitmap {
    draw_bold(c, (w, h), false)
}

fn draw_bold(c: u32, (w, h): (u32, u32), bold: bool) -> Bitmap {
    draw_sprite(char::from_u32(c).unwrap(), w, h, bold, false).expect("a sprite")
}

/// Each sprite fills a bitmap of the cell's size, and shows something
/// once the cell is big enough to hold it.
fn every_size(bold: bool, antialias: bool) {
    let sprites = (0..=0x10ffff).filter_map(char::from_u32).filter(|&c| Sprite::of(c).is_some());
    let sizes = (1..=20).flat_map(|w| (1..=40).map(move |h| (w, h))).chain([(64, 128), (97, 193), (200, 400)]);
    let sizes: Vec<(u32, u32)> = sizes.collect();
    for c in sprites {
        for &(w, h) in &sizes {
            let b = draw_sprite(c, w, h, bold, antialias).expect("a sprite");
            assert_eq!((b.width, b.height, b.data.len()), (w, h, (w * h) as usize), "U+{:X} at {w}x{h}", u32::from(c));
            if w >= 3 && h >= 6 && c != '\u{2800}' {
                assert!(coverage(&b) > 0, "U+{:X} is blank at {w}x{h}", u32::from(c));
            }
        }
    }
}

fn inked(b: &Bitmap, x: u32, y: u32) -> bool {
    b.data[(y * b.width + x) as usize] > 0
}

fn coverage(b: &Bitmap) -> usize {
    b.data.iter().filter(|&&a| a > 0).count()
}

fn area(b: &Bitmap, x: u32, y: u32, w: u32, h: u32) -> usize {
    (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).filter(|&(x, y)| inked(b, x, y)).count()
}

/// The inked rows of column `x`.
fn rows(b: &Bitmap, x: u32) -> Vec<u32> {
    (0..b.height).filter(|&y| inked(b, x, y)).collect()
}

fn columns(b: &Bitmap, y: u32) -> Vec<u32> {
    (0..b.width).filter(|&x| inked(b, x, y)).collect()
}

fn runs(values: &[u32]) -> usize {
    values.iter().enumerate().filter(|&(i, &v)| i == 0 || v != values[i - 1] + 1).count()
}

pub fn register(suite: &mut Suite) {
    suite.area("font", |suite| {
        fonts::register(suite);
        suite.area("atlas", atlas);
        suite.area("sprite", |suite| {
            for (bold, antialias) in [(false, false), (false, true), (true, false), (true, true)] {
                suite.test(format!("every-sprite-at-every-size/bold-{bold}-antialias-{antialias}"), move || {
                    every_size(bold, antialias);
                });
            }
            for size in SIZES {
                let name = format!("{}x{}", size.0, size.1);
                suite.test(format!("blocks/{name}"), move || blocks(size));
                suite.test(format!("lines/{name}"), move || lines(size));
                suite.test(format!("braille-and-powerline/{name}"), move || braille_and_powerline(size));
            }
            suite.test("classification", || {
                assert_eq!(Sprite::of('─'), Some(Sprite::Geometric));
                assert_eq!(Sprite::of('\u{1fb3c}'), Some(Sprite::Geometric));
                assert_eq!(Sprite::of('\u{1cd00}'), Some(Sprite::Geometric));
                assert_eq!(Sprite::of('⠿'), Some(Sprite::Braille));
                assert_eq!(Sprite::of('\u{e0b0}'), Some(Sprite::Powerline));
                assert_eq!(Sprite::of('\u{e0c0}'), None);
                assert_eq!(Sprite::of('A'), None);
                assert!(draw_sprite('A', 8, 16, false, true).is_none());
            });
            suite.test("every-sprite-draws-at-any-size", || {
                let ranges = [0x2500..=0x259f, 0x2800..=0x28ff, 0x1cd00..=0x1cde5, 0x1fb00..=0x1fb8b, 0xe0b0..=0xe0bf];
                for c in ranges.into_iter().flatten().chain([0xe0d2, 0xe0d4]).filter_map(char::from_u32) {
                    for (w, h) in [(1, 1), (2, 3), (7, 15), (40, 80)] {
                        for (bold, antialias) in [(false, false), (true, true)] {
                            let bitmap = draw_sprite(c, w, h, bold, antialias).expect("a sprite");
                            assert_eq!(bitmap.data.len(), (w * h) as usize, "{c:?}");
                        }
                    }
                }
            });
            suite.test("sextants-and-octants", || {
                let size = (8, 24);
                let upper_left = draw(0x1fb00, size);
                assert!(inked(&upper_left, 1, 1) && !inked(&upper_left, 6, 1) && !inked(&upper_left, 1, 12));
                let before_skip = draw(0x1fb13, size);
                assert!(inked(&before_skip, 1, 12) && inked(&before_skip, 1, 20), "U+1FB13 is sextant 3-5");
                assert!(!inked(&before_skip, 6, 12) && !inked(&before_skip, 1, 4));
                let after_skip = draw(0x1fb14, size);
                assert!(
                    inked(&after_skip, 6, 4) && inked(&after_skip, 1, 12) && inked(&after_skip, 1, 20),
                    "U+1FB14 is sextant 2-3-5"
                );
                assert!(!inked(&after_skip, 1, 4));
                let last = draw(0x1fb3b, size);
                assert!(
                    !inked(&last, 1, 4) && inked(&last, 1, 22) && inked(&last, 6, 4),
                    "U+1FB3B is sextant 2-3-4-5-6"
                );
                let octant = draw(0x1cd00, (8, 16));
                assert_eq!(coverage(&octant), 4 * 4, "U+1CD00 is octant 3");
                assert!(inked(&octant, 0, 4) && !inked(&octant, 0, 0));
            });
            suite.test("antialiased-shades-are-partial", || {
                let shade = draw_sprite('░', 8, 16, false, true).unwrap();
                assert!(shade.data.iter().all(|&a| a == 64));
                let full = draw_sprite('█', 8, 16, false, true).unwrap();
                assert!(full.data.iter().all(|&a| a == 255));
            });
        });
    });
}

fn blocks(size: (u32, u32)) {
    let (w, h) = size;
    let total = (w * h) as usize;
    assert_eq!(coverage(&draw(0x2588, size)), total);
    let (upper, lower) = (draw(0x2580, size), draw(0x2584, size));
    assert_eq!(columns(&upper, 0).len(), w as usize);
    assert!(columns(&upper, h - 1).is_empty());
    assert_eq!(columns(&lower, h - 1).len(), w as usize);
    assert!(columns(&lower, 0).is_empty());
    assert_eq!(coverage(&upper) + coverage(&lower), total);
    let (left, right) = (draw(0x258c, size), draw(0x2590, size));
    assert_eq!(rows(&left, 0).len(), h as usize);
    assert!(rows(&left, w - 1).is_empty());
    assert_eq!(rows(&right, w - 1).len(), h as usize);
    assert!(rows(&right, 0).is_empty());
    assert_eq!(coverage(&left) + coverage(&right), total);
    let (eighth, top_eighth) = (draw(0x2581, size), draw(0x2594, size));
    assert_eq!(columns(&eighth, h - 1).len(), w as usize);
    assert!((w as usize..=((h / 8 + 1) * w) as usize).contains(&coverage(&eighth)));
    assert_eq!(columns(&top_eighth, 0).len(), w as usize);
    assert!(coverage(&top_eighth) <= ((h / 8 + 1) * w) as usize);
    let light = coverage(&draw(0x2591, size));
    let medium = coverage(&draw(0x2592, size));
    let dark = coverage(&draw(0x2593, size));
    assert!(light < medium && medium < dark, "{light} {medium} {dark}");
    assert!((total / 10..=total * 4 / 10).contains(&light));
    assert!((total * 6 / 10..=total * 9 / 10).contains(&dark));
}

fn lines(size: (u32, u32)) {
    let (w, h) = size;
    let (horizontal, vertical) = (draw(0x2500, size), draw(0x2502, size));
    let stroke_rows = rows(&horizontal, w / 2);
    let stroke_columns = columns(&vertical, h / 2);
    assert!(!stroke_rows.is_empty() && !stroke_columns.is_empty());
    assert_eq!((runs(&stroke_rows), runs(&stroke_columns)), (1, 1));
    assert_eq!(rows(&horizontal, 0), stroke_rows);
    assert_eq!(rows(&horizontal, w - 1), stroke_rows);
    assert_eq!(columns(&vertical, 0), stroke_columns);
    assert_eq!(columns(&vertical, h - 1), stroke_columns);
    assert!(columns(&horizontal, 0).is_empty() && columns(&horizontal, h - 1).is_empty());
    let centered = |values: &[u32], extent: u32| (values[0] + values[values.len() - 1]).abs_diff(extent - 1) <= 2;
    assert!(centered(&stroke_rows, h) && centered(&stroke_columns, w));

    let cross = draw(0x253c, size);
    assert_eq!((rows(&cross, 0), rows(&cross, w - 1)), (stroke_rows.clone(), stroke_rows.clone()));
    assert_eq!((columns(&cross, 0), columns(&cross, h - 1)), (stroke_columns.clone(), stroke_columns.clone()));

    let corner = draw(0x250c, size);
    assert!(columns(&corner, 0).is_empty() && rows(&corner, 0).is_empty());
    assert_eq!(rows(&corner, w - 1), stroke_rows);
    assert_eq!(columns(&corner, h - 1), stroke_columns);

    assert!(rows(&draw(0x2501, size), w / 2).len() > stroke_rows.len());
    assert!(columns(&draw(0x2503, size), h / 2).len() > stroke_columns.len());
    assert!(rows(&draw_bold(0x2500, size, true), w / 2).len() >= stroke_rows.len());

    let doubled = draw(0x2550, size);
    assert_eq!(runs(&rows(&doubled, w / 2)), 2);
    assert_eq!(runs(&rows(&doubled, 0)), 2);

    let arc = draw(0x256d, size);
    assert!(!inked(&arc, 0, 0));
    assert!(!rows(&arc, w - 1).is_empty() && !columns(&arc, h - 1).is_empty());
    assert!(columns(&arc, 0).is_empty());

    let diagonal = draw(0x2571, size);
    assert!(area(&diagonal, w - 2, 0, 2, 2) > 0 && area(&diagonal, 0, h - 2, 2, 2) > 0);
    assert!(!inked(&diagonal, 0, 0) && !inked(&diagonal, w - 1, h - 1));
}

fn braille_and_powerline(size: (u32, u32)) {
    let (w, h) = size;
    assert_eq!(coverage(&draw(0x2800, size)), 0);
    let (all, first) = (draw(0x28ff, size), draw(0x2801, size));
    let dots = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
    for (dot, (column, row)) in dots.into_iter().enumerate() {
        let (x, y) = (column * w / 2, row * h / 4);
        assert!(area(&all, x, y, w / 2, h / 4) > 0, "dot {}", dot + 1);
        assert_eq!(area(&first, x, y, w / 2, h / 4) > 0, dot == 0);
    }
    let (right, left) = (draw(0xe0b0, size), draw(0xe0b2, size));
    assert!(inked(&right, 0, h / 2) && !inked(&right, w - 1, 0) && !inked(&right, w - 1, h - 1));
    assert!(inked(&left, w - 1, h / 2) && !inked(&left, 0, 0) && !inked(&left, 0, h - 1));
    let total = (w * h) as usize;
    for triangle in [&right, &left] {
        assert!((total * 3 / 10..=total * 7 / 10).contains(&coverage(triangle)));
    }
}

/// A slot-sized bitmap filled with a value that identifies it.
fn slot(atlas: &Atlas, columns: u8, fill: u8) -> Bitmap {
    let (width, height) = atlas.slot(columns);
    Bitmap { width, height, data: vec![fill; (width * height) as usize] }
}

fn pixels(atlas: &Atlas, region: Region) -> Vec<u8> {
    let side = atlas.size();
    (region.y..region.y + region.height)
        .flat_map(|y| (region.x..region.x + region.width).map(move |x| (y * side + x) as usize))
        .map(|i| atlas.pixels()[i])
        .collect()
}

fn overlaps(a: Region, b: Region) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn inside(region: Region, side: u32) -> bool {
    region.x + region.width <= side && region.y + region.height <= side
}

fn atlas(suite: &mut Suite) {
    suite.test("initial-size-and-slots", || {
        let atlas = Atlas::new(12, 24);
        assert_eq!((atlas.size(), atlas.color_size(), atlas.slot(1), atlas.slot(2)), (1024, 0, (16, 24), (28, 24)));
        assert_eq!(Atlas::new(96, 64).size(), 2897);
    });

    suite.test("growth-and-exhaustion", || {
        let mut atlas = Atlas::new(96, 64);
        let initial = atlas.size();
        let mut columns = Vec::new();
        loop {
            let wide = if columns.len() % 7 == 0 { 2 } else { 1 };
            let bitmap = slot(&atlas, wide, (columns.len() % 251) as u8 + 1);
            match atlas.insert(&bitmap, None, true) {
                Some(index) => assert_eq!(index, columns.len()),
                None => break,
            }
            columns.push(wide);
        }
        assert!(atlas.size() > initial && atlas.size() <= 4096);
        let mut regions: Vec<Region> = Vec::new();
        for (i, &wide) in columns.iter().enumerate() {
            let region = atlas.entry(i).mask;
            assert!(inside(region, atlas.size()));
            assert_eq!((region.width, region.height), atlas.slot(wide));
            assert!(regions.iter().all(|&other| !overlaps(region, other)), "slot {i} overlaps");
            assert!(pixels(&atlas, region).iter().all(|&p| p == (i % 251) as u8 + 1), "slot {i} kept its pixels");
            regions.push(region);
        }
        let last = slot(&atlas, 2, 0);
        assert_eq!(atlas.insert(&last, None, true), None);
        atlas.set_allow_large(true);
        assert_eq!(atlas.insert(&last, None, true), Some(columns.len()));
        assert!(atlas.size() > 4096);
    });

    suite.test("dirty-regions", || {
        let mut atlas = Atlas::new(12, 24);
        let first = atlas.insert(&slot(&atlas, 1, 9), None, true).unwrap();
        let second = atlas.insert(&slot(&atlas, 2, 9), None, true).unwrap();
        let (a, b) = (atlas.entry(first).mask, atlas.entry(second).mask);
        assert_eq!(atlas.take_dirty(), Some(Region { x: 0, y: 0, width: a.width + b.width, height: 24 }));
        assert_eq!(atlas.take_dirty(), None);
        assert_eq!(atlas.take_color_dirty(), None);
    });

    suite.test("color-plane-grows-and-keeps-pixels", || {
        let mut atlas = Atlas::new(64, 96);
        let mut regions = Vec::new();
        for i in 0..32u8 {
            let (width, height) = atlas.slot(2);
            let color = ColorBitmap { width, height, data: vec![i + 1; (width * height * 4) as usize] };
            let index = atlas.insert(&Bitmap::new(width, height), Some(&color), false).unwrap();
            let entry = atlas.entry(index);
            let region = entry.color.expect("a color region");
            assert!(!entry.has_mask && inside(region, atlas.color_size()));
            assert!(regions.iter().all(|&other| !overlaps(region, other)));
            regions.push(region);
        }
        assert!(atlas.color_size() > 256);
        let side = atlas.color_size() as usize;
        for (i, region) in regions.iter().enumerate() {
            let start = ((region.y as usize * side) + region.x as usize) * 4;
            assert_eq!(atlas.color_pixels()[start], i as u8 + 1, "color slot {i} kept its pixels");
        }
    });
}
