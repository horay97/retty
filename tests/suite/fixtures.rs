use retty_terminal::{Color, Event, Point, RowFlags};
use retty_tests::term::{T, Wide, trim_lines};
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

pub(crate) const RED_BG: &str = "\x1b[48;2;255;0;0m";

pub(crate) fn print_family(t: &mut T) {
    t.print(&[0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467]);
}

pub(crate) fn three_rows(t: &mut T) {
    t.print_string("ABC\nDEF\nGHI");
}

pub(crate) fn margins_keeping_cursor(t: &mut T, left: usize, right: usize) {
    t.feed("\x1b7");
    t.set(69, true);
    t.set_left_and_right_margin(left, right);
    t.feed("\x1b8");
}

pub(crate) fn abc123(t: &mut T) {
    t.print_string("ABC123\nDEF456\nGHI789");
}

pub(crate) fn letters(t: &mut T, count: u32) {
    for i in 0..count {
        if i > 0 {
            t.feed("\r\n");
        }
        t.print(&['A' as u32 + i]);
    }
}

pub(crate) const RED_SPEC: &str = "rgb:ffff/0000/0000";

pub(crate) const BLUE_SPEC: &str = "rgb:0000/0000/ffff";

pub(crate) fn no_history(t: &mut T) {
    t.set_history(0);
}

pub(crate) fn expect_screen(t: &mut T, expected: &str) {
    assert_eq!(t.screen_string(), trim_lines(expected));
}

pub(crate) fn total_rows(t: &T) -> usize {
    t.history() + t.lines()
}

pub(crate) fn screen_codepoint(t: &T, column: usize, line: usize) -> u32 {
    t.codepoint_of(t.absolute_cell(column, line))
}

pub(crate) fn screen_wide(t: &T, column: usize, line: usize) -> Wide {
    if t.absolute_cell(column, line).is_spacer() {
        Wide::SpacerTail
    } else if column + 1 < t.columns() && t.absolute_cell(column + 1, line).is_spacer() {
        Wide::Wide
    } else {
        Wide::Narrow
    }
}

pub(crate) fn screen_blank(t: &T, column: usize, line: usize) -> bool {
    screen_wide(t, column, line) == Wide::Narrow && t.text(t.absolute_cell(column, line)) == " "
}

pub(crate) fn protected_abc(t: &mut T, on: &str, after: &str) {
    t.feed(on);
    t.print_string("ABC");
    t.feed(after);
}

pub(crate) fn protected_rows(t: &mut T, on: &str, after: &str) {
    t.feed(on);
    t.print_string("ABC\nDEF\nGHI");
    t.feed(after);
}

pub(crate) fn protected_x(t: &mut T, digits: &str, leading_a: bool) {
    if leading_a {
        t.print_string("A\n");
    }
    t.print_string(digits);
    t.set_cursor_pos(t.y() + 1, 6);
    t.csi("1\"q");
    t.print(&['X' as u32]);
}

pub(crate) fn ten_output_rows(t: &mut T) {
    for _ in 0..10 {
        t.print_string("x\n");
    }
}

pub(crate) fn two_short_rows(t: &mut T) {
    t.print_string("ab\nab");
}

pub(crate) fn prompt_row(t: &T, row: usize) -> bool {
    t.row_flags(row).contains(RowFlags::PROMPT_START)
}

pub(crate) fn wrap_states(t: &T, rows: usize) -> String {
    (0..rows)
        .map(|y| {
            let (wraps, continues) = (t.wrapped(y), y > 0 && t.wrapped(y - 1));
            match (wraps, continues) {
                (true, true) => 'b',
                (true, false) => 'w',
                (false, true) => 'c',
                (false, false) => '.',
            }
        })
        .collect()
}

pub(crate) fn cursor_style(t: &mut T) -> String {
    t.query("\x1bP$q q\x1b\\")
}

pub(crate) fn tab_stops_after(setup: &str) -> Vec<usize> {
    let mut t = T::new(20, 2);
    t.feed(setup);
    t.feed("\r");
    (0..4)
        .map(|_| {
            t.feed("\t");
            t.x()
        })
        .collect()
}

pub(crate) fn sized(t: &mut T, width: u32, height: u32) -> &mut T {
    t.term.set_cell_pixels(width, height);
    let (columns, lines) = (t.columns(), t.lines());
    t.resize(columns, lines);
    t
}

pub(crate) fn sgr_after(parameters: &str) -> String {
    let mut t = T::new(10, 2);
    t.csi(format!("{parameters}m"));
    let reply = t.query("\x1bP$qm\x1b\\");
    match reply.strip_prefix("\x1bP1$r").and_then(|rest| rest.strip_suffix("m\x1b\\")) {
        Some(setting) => setting.to_owned(),
        None => reply,
    }
}

pub(crate) fn expect_sgr<'a>(cases: impl IntoIterator<Item = (&'a str, &'a str)>) {
    for (parameters, expected) in cases {
        assert_eq!(format!("{parameters} -> {}", sgr_after(parameters)), format!("{parameters} -> {expected}"));
    }
}

pub(crate) fn selection_string(
    t: &mut T,
    x1: usize,
    y1: usize,
    x2: usize,
    y2: usize,
    trim: bool,
    rectangle: bool,
) -> String {
    let (start, end) = (t.point(x1, y1), t.point(x2, y2));
    t.term.start_selection(start, rectangle);
    t.term.extend_selection(end, trim);
    let text = t.term.selected_text(trim);
    t.term.clear_selection();
    text
}

pub(crate) fn visible_text(t: &T) -> String {
    let mut text = String::new();
    for row in 0..t.lines() {
        for column in 0..t.columns() {
            text.push_str(&t.text(t.at(column, row)));
        }
    }
    text
}

pub(crate) fn color_row_starts(t: &mut T) {
    for y in 1..t.lines() {
        t.cursor_absolute(0, y);
        t.feed(RED_BG);
        t.csi("X");
        t.csi("0m");
    }
}

pub(crate) fn expect_wrapped_pairs(t: &T, rows: usize) {
    for y in 0..rows {
        assert_eq!(t.wrapped_line(y), y % 2 == 0);
        assert_eq!(screen_codepoint(t, 0, y), if y % 2 == 0 { 'a' } else { 'c' } as u32);
    }
}

pub(crate) fn osc(t: &mut T, body: impl AsRef<str>) -> String {
    t.query(format!("\x1b]{}\x1b\\", body.as_ref()))
}

pub(crate) fn color_reply(t: &mut T, prefix: impl AsRef<str>) -> String {
    let reply = osc(t, format!("{}?", prefix.as_ref()));
    match reply.find("rgb:") {
        Some(start) => reply[start..(start + 18).min(reply.len())].to_owned(),
        None => reply,
    }
}

pub(crate) fn linked_letters(t: &mut T) {
    for i in 0..10 {
        t.start_hyperlink(&format!("http://example.com/{i}"));
        t.print(&['A' as u32 + i]);
        t.end_hyperlink();
    }
}

pub(crate) fn protected_grid(t: &mut T) {
    t.print_string("ABC\nD");
    t.csi("1\"q");
    t.print(&['E' as u32]);
    t.csi("0\"q");
    t.print_string("F\nGHI");
    t.set_cursor_pos(2, 2);
}

pub(crate) fn titles_after(steps: &[&[u8]]) -> Vec<String> {
    let mut t = T::new(10, 2);
    let mut titles = Vec::new();
    for step in steps {
        t.feed(step);
        titles.extend(t.term.take_events().into_iter().filter_map(|event| match event {
            Event::TitleChanged(title) => Some(title),
            _ => None,
        }));
    }
    titles
}

pub(crate) fn resize_requests(t: &mut T) -> Vec<(u16, u16)> {
    t.term
        .take_events()
        .into_iter()
        .filter_map(|event| match event {
            Event::ResizeRequest { rows, columns } => Some((rows, columns)),
            _ => None,
        })
        .collect()
}

pub(crate) fn base64_bytes(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let digits: Vec<u8> = text.bytes().filter(|&c| c != b'=').map(value).collect();
    digits
        .chunks(4)
        .flat_map(|chunk| {
            let bits = chunk.iter().fold(0u32, |bits, &d| bits << 6 | u32::from(d)) << (6 * (4 - chunk.len()));
            bits.to_be_bytes()[1..chunk.len()].to_vec()
        })
        .collect()
}

/// Events, screen and replies after feeding `chunks`.
pub(crate) fn observe(chunks: &[&[u8]], columns: usize, rows: usize) -> String {
    let mut t = T::new(columns, rows);
    for chunk in chunks {
        t.feed(chunk);
    }
    format!("{:?}#{}#{:?}", t.term.take_events(), t.screen_string(), t.replies())
}

pub(crate) fn expect_chunking_independent(input: &[u8], splits: &[usize], columns: usize, rows: usize) {
    let bytes: Vec<&[u8]> = input.chunks(1).collect();
    let expected = observe(&bytes, columns, rows);
    assert_eq!(observe(&[input], columns, rows), expected, "{:x?} whole", &input[..input.len().min(48)]);
    for &split in splits {
        let (head, tail) = input.split_at(split);
        assert_eq!(
            observe(&[head, tail], columns, rows),
            expected,
            "{:x?} split {split}",
            &input[..input.len().min(48)]
        );
    }
}

pub(crate) fn every_split(input: &[u8]) -> Vec<usize> {
    let len = input.len();
    (0..=len).filter(|&split| len <= 64 || split <= 16 || split + 16 >= len || split == len / 2).collect()
}

/// What double (word or link) or triple (line) clicking at `x`, `y` copies.
pub(crate) fn click_selection(columns: usize, rows: usize, bytes: &str, x: usize, y: usize, clicks: u8) -> String {
    let mut t = T::new(columns, rows);
    t.feed(bytes);
    let point = t.point(x, y);
    let range = match clicks {
        2 => t.term.link_range(point).or_else(|| t.term.word_range(point, point)),
        _ => t.term.trim_range(t.term.line_range(point)),
    };
    let Some((start, end)) = range else { return String::new() };
    t.term.select(start, end, true);
    t.term.selected_text(true)
}

pub(crate) fn expect_clicks(columns: usize, rows: usize, bytes: &str, clicks: u8, cases: &[(usize, usize, &str)]) {
    for &(x, y, expected) in cases {
        assert_eq!(click_selection(columns, rows, bytes, x, y, clicks), expected, "({x},{y}) in {bytes:?}");
    }
}

pub(crate) fn double_click_at(input: &str, x: usize) -> String {
    click_selection(140, 3, input, x, 0, 2)
}

pub(crate) fn kitty_ok(ids: &str) -> String {
    format!("\x1b_G{ids};OK\x1b\\")
}

pub(crate) fn kitty_stored(t: &mut T, id: u32) -> bool {
    let stored = t.apc(format!("a=p,i={id},C=1")) == kitty_ok(&format!("i={id}"));
    if stored {
        t.apc(format!("a=d,d=i,i={id}"));
    }
    stored
}

pub(crate) fn kitty_terminal(columns: usize, rows: usize) -> T {
    let mut t = T::new(columns, rows);
    sized(&mut t, 8, 16);
    t
}

/// The default terminal of these tests: 6 rows of 20 columns.
pub(crate) fn fixture() -> T {
    T::new(20, 6)
}

pub(crate) fn rows(t: &T, count: usize) -> Vec<String> {
    (0..count).map(|line| t.row_text(line)).collect()
}

pub(crate) const NONE: &str = "..........";

pub(crate) const ALL: &str = "BBBBBBBBBB";

/// Edits at row 2, column 3 of four rows of text, and the cells each one
/// fills with the current background.
pub(crate) const BACKGROUNDS: [(&str, &str, [&str; 4]); 15] = [
    ("ech", "\x1b[2X", [NONE, "..BB......", NONE, NONE]),
    ("el-right", "\x1b[K", [NONE, "..BBBBBBBB", NONE, NONE]),
    ("el-left", "\x1b[1K", [NONE, "BBB.......", NONE, NONE]),
    ("el-all", "\x1b[2K", [NONE, ALL, NONE, NONE]),
    ("ed-below", "\x1b[J", [NONE, "..BBBBBBBB", ALL, ALL]),
    ("ed-above", "\x1b[1J", [ALL, "BBB.......", NONE, NONE]),
    ("ed-all", "\x1b[2J", [ALL, ALL, ALL, ALL]),
    ("ich", "\x1b[2@", [NONE, "..BB......", NONE, NONE]),
    ("dch", "\x1b[2P", [NONE, "........BB", NONE, NONE]),
    ("il", "\x1b[L", [NONE, ALL, NONE, NONE]),
    ("dl", "\x1b[M", [NONE, NONE, NONE, ALL]),
    ("su", "\x1b[S", [NONE, NONE, NONE, ALL]),
    ("sd", "\x1b[T", [ALL, NONE, NONE, NONE]),
    ("ind-bottom", "\x1b[4;1H\n", [NONE, NONE, NONE, ALL]),
    ("ri-top", "\x1b[1;1H\x1bM", [ALL, NONE, NONE, NONE]),
];

pub(crate) fn background_mask(t: &T, line: usize, columns: usize) -> String {
    (0..columns)
        .map(|x| match t.absolute_cell(x, line).bg {
            Color::Indexed(100) => 'B',
            Color::Default => '.',
            _ => '?',
        })
        .collect()
}

/// The clusters the terminal makes of `clusters`: code points up to U+FF
/// never join one, so ASCII stays on the fast path, and a skin tone modifier
/// joins only an emoji or a Prepend character.
pub(crate) fn terminal_clusters(clusters: &[String]) -> Vec<String> {
    use retty_terminal::unicode::{is_emoji_modifier, is_extended_pictographic, is_prepend};
    let mut result: Vec<String> = Vec::new();
    for cluster in clusters {
        let mut previous: Option<char> = None;
        for c in cluster.chars() {
            let split = previous.is_some_and(|p| {
                u32::from(c) <= 0xff || (is_emoji_modifier(c) && !is_extended_pictographic(p) && !is_prepend(p))
            });
            if previous.is_none() || split {
                result.push(String::new());
            }
            result.last_mut().unwrap().push(c);
            previous = Some(c);
        }
    }
    result
}

pub(crate) fn grapheme_break_case(clusters: &[String]) {
    let clusters = &terminal_clusters(clusters);
    let width = |cluster: &str| cluster.chars().next().and_then(retty_terminal::unicode::char_width);
    let mut expected = vec![String::from(" ")];
    for cluster in clusters {
        if width(cluster) == Some(0) {
            expected.last_mut().unwrap().push_str(cluster);
        } else {
            expected.push(cluster.clone());
        }
    }
    expected[0].remove(0);
    expected.retain(|cell| !cell.is_empty());
    let mut t = T::new(80, 1);
    t.feed(format!("\x1b[?2027h {}", clusters.concat()));
    let mut actual = Vec::new();
    for x in 0..t.x() {
        let mut text = t.text(t.at(x, 0));
        if x == 0 {
            text.remove(0);
        }
        if !text.is_empty() {
            actual.push(text);
        }
    }
    let points = |cells: &[String]| {
        cells
            .iter()
            .map(|cell| cell.chars().map(|c| format!("{:X}", u32::from(c))).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    assert_eq!(points(&actual), points(&expected));
}

pub(crate) fn line_sizes(t: &T) -> String {
    (0..t.lines())
        .map(|row| {
            let flags = t.row_flags(row);
            if flags.contains(RowFlags::DOUBLE_HEIGHT_TOP) {
                'T'
            } else if flags.contains(RowFlags::DOUBLE_HEIGHT_BOTTOM) {
                'B'
            } else if flags.contains(RowFlags::DOUBLE_WIDTH) {
                'W'
            } else {
                '.'
            }
        })
        .collect()
}

/// Describes the first wide character split from its spacer, if any.
pub(crate) fn wide_cell_error(t: &T) -> Option<String> {
    for line in 0..t.history() + t.lines() {
        for x in 0..t.columns() {
            let cell = t.absolute_cell(x, line);
            let next_spacer = x + 1 < t.columns() && t.absolute_cell(x + 1, line).is_spacer();
            if cell.is_spacer() && (x == 0 || !t.absolute_cell(x - 1, line).is_wide()) {
                return Some(format!("orphaned spacer at {x},{line}"));
            }
            let wide_text = cell.content.as_char().and_then(retty_terminal::unicode::char_width) == Some(2);
            if (cell.is_wide() || wide_text) && !cell.is_spacer() && !next_spacer {
                return Some(format!("wide character without spacer at {x},{line}"));
            }
        }
    }
    None
}

pub(crate) fn narrow_only(text: &str) -> String {
    text.chars().filter(|&c| retty_terminal::unicode::char_width(c) == Some(1)).collect()
}

pub(crate) fn copied(t: &T) -> String {
    t.term.selected_text(false)
}

pub(crate) fn link_map(t: &T, rows: usize, columns: usize) -> String {
    let mut map = String::new();
    for line in 0..rows {
        for column in 0..columns {
            let cell = t.absolute_cell(column, line);
            map.push(if t.term.extra(&cell).is_some_and(|extra| extra.link.is_some()) { 'L' } else { '.' });
        }
        map.push('|');
    }
    map
}

pub(crate) fn link_uri(t: &T, column: usize, line: usize) -> String {
    let cell = t.absolute_cell(column, line);
    t.term.extra(&cell).and_then(|extra| extra.link.as_ref()).map(|link| link.uri.to_string()).unwrap_or_default()
}

pub(crate) fn select(t: &mut T, start: (usize, usize), end: (usize, usize), trim: bool) {
    let point = |(x, y): (usize, usize)| Point::new(t.term.screen().grid.trimmed() + y as u64, x);
    let (start, end) = (point(start), point(end));
    t.term.start_selection(start, false);
    t.term.extend_selection(end, trim);
}

pub(crate) fn rows_from(t: &T, top: usize, count: usize) -> Vec<String> {
    (top..top + count).map(|line| t.row_text(line)).collect()
}

/// A 5×5 screen with 5 lines of scrollback, 10×20 pixel cells and
/// grapheme clustering on.
pub(crate) struct K(pub(crate) T);

impl Deref for K {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl DerefMut for K {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl K {
    pub(crate) fn new() -> Self {
        Self::sized(5, 5, 5)
    }

    pub(crate) fn sized(columns: usize, lines: usize, scrollback: usize) -> Self {
        let mut t = T::new(columns, lines);
        t.term.set_cell_pixels(10, 20);
        t.set_history(scrollback);
        t.set(2027, true);
        Self(t)
    }

    /// The column, past the last one while a wrap is pending.
    pub(crate) fn x(&self) -> usize {
        self.0.x() + usize::from(self.pending_wrap())
    }

    pub(crate) fn line_text(&self, row: usize) -> String {
        self.lines_string(self.line(row), 1)
    }

    pub(crate) fn continued(&self, row: usize) -> bool {
        row > 0 && self.wrapped(row - 1)
    }

    pub(crate) fn reset(&mut self) {
        self.feed("\x1bc");
        self.set(2027, true);
    }

    pub(crate) fn cursor_to(&mut self, column: usize, row: usize) {
        self.set_cursor_pos(row + 1, column + 1);
    }

    pub(crate) fn cursor_back(&mut self, count: usize) {
        self.csi(format!("{count}D"));
    }

    pub(crate) fn expect_line(&self, row: usize, expected: &str) {
        assert_eq!(self.line_text(row), trim_lines(expected), "row {row}");
    }

    pub(crate) fn expect_pos(&self, x: usize, y: usize) {
        assert_eq!((self.x(), self.y()), (x, y));
    }
}

pub(crate) fn char_init(s: &mut K) {
    s.reset();
    s.feed("abcde\x1b[1m");
    s.cursor_back(4);
    assert_eq!(s.x(), 0);
    s.cursor_to(1, 0);
}

pub(crate) fn erase_init(s: &mut K) {
    s.reset();
    s.feed("12345".repeat(5));
    s.cursor_to(2, 1);
    s.feed("\x1b[1m");
    assert!((0..5).all(|y| s.wrapped(y) == (y < 4)));
}

pub(crate) fn expect_rows(s: &K, rows: [&str; 5], wrapped: [bool; 5]) {
    for y in 0..5 {
        assert_eq!(s.line_text(y), rows[y], "row {y}");
        assert_eq!(s.wrapped(y), wrapped[y], "row {y}");
    }
}

pub(crate) fn decrqss(s: &mut K, setting: &str) -> String {
    let reply = s.query(format!("\x1bP$q{setting}\x1b\\"));
    reply.strip_prefix("\x1bP1$r").and_then(|r| r.strip_suffix("\x1b\\")).map_or(reply.clone(), str::to_owned)
}

/// A directory removed with everything in it when dropped.
pub(crate) struct TempDir(pub(crate) PathBuf);

impl TempDir {
    pub(crate) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("retty-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
