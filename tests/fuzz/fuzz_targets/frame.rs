#![no_main]

use std::cell::RefCell;

use libfuzzer_sys::fuzz_target;
use retty_font::Fonts;
use retty_render::{Frame, Glyphs, Sprites, Text, View};
use retty_terminal::{Point, Query, SearchMode};
use retty_tests::term::T;

thread_local! {
    static GLYPHS: RefCell<Glyphs> = RefCell::new({
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf"
        );
        let mut fonts = Fonts::new(20.0, false);
        let family = fonts.register(std::fs::read(path).expect("the bundled font")).remove(0);
        assert!(fonts.set_family(&family));
        Glyphs::new(fonts, true, Sprites::default())
    });
}

const CANNED: [&str; 13] = [
    "\x1b[?5h",
    "\x1b[?5l",
    "\x1b]10;#ff0000\x07",
    "\x1b]11;#000080\x07",
    "\x1b]4;1;#00ff00\x07",
    "\x1b]104\x07\x1b]110\x07\x1b]111\x07",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b]133;A\x07$ \x1b]133;B\x07pending input",
    "\x1b[5mblink\x1b[25m \x1b[1;3;4:3;58;5;2mstyled\x1b[0m",
    "\x1b[?25l",
    "\x1b[?25h",
    "a != b -> c\x1b[1m=>\x1b[0m d === e\x1b[31m<=\x1b[0m>",
];

fuzz_target!(|data: &[u8]| {
    let mut t = T::new(20, 6);
    t.set_history(40);
    t.feed("a界🙂 e\u{301} b\r\none two\r\nx != y -> z\r\n");
    let mut frame = Frame::default();
    let mut ligatures = Frame::default();
    let mut view = View::default();
    let mut rest = data;
    for _ in 0..96 {
        let [op, arg, tail @ ..] = rest else { break };
        let (op, arg) = (*op, *arg);
        rest = tail;
        let point = |t: &T| {
            Point::new(t.term.viewport_top() + u64::from(arg >> 4) % t.lines() as u64, usize::from(arg) % t.columns())
        };
        match op % 12 {
            0..=3 => {
                let n = usize::from(arg % 64).min(rest.len());
                t.feed(&rest[..n]);
                rest = &rest[n..];
            }
            4 => t.term.scroll_viewport(i64::from(arg as i8 % 16)),
            5 => t.resize(1 + usize::from(arg % 40), 1 + usize::from(arg / 40 % 12)),
            6 => t.term.start_selection(point(&t), op & 16 == 0),
            7 => t.term.extend_selection(point(&t), op & 16 == 0),
            8 => t.term.clear_selection(),
            9 => {
                view.bold = arg & 1 != 0;
                view.italic = arg & 2 != 0;
                view.blink_visible = arg & 4 != 0;
                view.cursor_visible = arg & 8 != 0;
                view.frozen = arg & 16 != 0;
            }
            10 => {
                let pattern = ["a", "o", "界", "e\u{301}", "[a-z]+"][usize::from(arg) % 5];
                let mode = if arg % 5 == 4 { SearchMode::Regex } else { SearchMode::IgnoreCase };
                let query = Query::new(pattern, mode).unwrap();
                let (matches, _) = t.term.search(&query, t.term.search_rows());
                view.search = matches.get(usize::from(arg >> 3) % matches.len().max(1)).copied();
            }
            _ => t.feed(CANNED[usize::from(arg) % CANNED.len()]),
        }
        let before = (frame.lines(), frame.columns(), frame.cells().to_vec());
        let shaped_before = (ligatures.lines(), ligatures.columns(), ligatures.cells().to_vec());
        frame.update(&mut t.term, &view);
        GLYPHS.with_borrow_mut(|glyphs| ligatures.update_ligatures(&mut t.term, &view, glyphs));
        let resized = (frame.lines(), frame.columns()) != (before.0, before.1);
        if view.frozen && !resized {
            assert_eq!(frame.cells(), before.2);
            assert_eq!(ligatures.cells(), shaped_before.2);
            continue;
        }
        let mut fresh_ligatures = Frame::default();
        GLYPHS.with_borrow_mut(|glyphs| fresh_ligatures.update_ligatures(&mut t.term, &view, glyphs));
        let shaped_resized = (ligatures.lines(), ligatures.columns()) != (shaped_before.0, shaped_before.1);
        for y in 0..ligatures.lines() {
            assert_eq!(ligatures.row(y), fresh_ligatures.row(y), "shaped row {y} differs from a fresh frame");
            let changed =
                shaped_resized || shaped_before.2[y * shaped_before.1..(y + 1) * shaped_before.1] != *ligatures.row(y);
            assert!(!changed || ligatures.dirty()[y], "shaped row {y} changed without being marked dirty");
        }
        for (shaped, plain) in ligatures.cells().iter().zip(frame.cells()) {
            match (&shaped.text, &plain.text) {
                (Text::Shaped(s), Text::Char(c)) => assert_eq!(s.text, *c),
                (text, plain_text) => assert_eq!(text, plain_text),
            }
            assert_eq!(
                (shaped.fg, shaped.bg, shaped.style, shaped.width),
                (plain.fg, plain.bg, plain.style, plain.width)
            );
        }
        assert_eq!(ligatures.cursor(), frame.cursor());
        let mut fresh = Frame::default();
        fresh.update(&mut t.term, &view);
        assert_eq!((frame.lines(), frame.columns()), (t.lines(), t.columns()));
        assert_eq!((fresh.lines(), fresh.columns()), (t.lines(), t.columns()));
        for y in 0..frame.lines() {
            assert_eq!(frame.row(y), fresh.row(y), "row {y} differs from a fresh frame");
            let changed = resized || before.2[y * before.1..(y + 1) * before.1] != *frame.row(y);
            assert!(!changed || frame.dirty()[y], "row {y} changed without being marked dirty");
        }
        assert_eq!(frame.cursor(), fresh.cursor());
        assert_eq!(frame.background(), fresh.background());
        let images =
            |f: &Frame| f.images().iter().map(|i| (i.line, i.placement.row, i.placement.rows)).collect::<Vec<_>>();
        assert_eq!(images(&frame), images(&fresh));
        if let Some(c) = frame.cursor() {
            assert!(c.x + c.width <= frame.columns() && c.y < frame.lines());
        }
    }
});
