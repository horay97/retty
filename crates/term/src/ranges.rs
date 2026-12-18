use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::grid::RowFlags;
use crate::prompt::Point;
use crate::terminal::Terminal;

const WORD_BOUNDARIES: [char; 19] =
    [' ', '\t', '\'', '"', '\u{2502}', '`', '|', ':', ';', ',', '(', ')', '[', ']', '{', '}', '<', '>', '$'];
const LINK_REACH: usize = 1024;

/// URLs with a known scheme, and file paths.
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    let schemes =
        r"https?://|mailto:|ftp://|file:|ssh:|git://|ssh://|tel:|magnet:|ipfs://|ipns://|gemini://|gopher://|news:";
    let ipv6 = r"(?:\[[:0-9a-fA-F]+(?:[:0-9a-fA-F]*)+\](?::[0-9]+)?)";
    let scheme_chars = r"[\w\-.~:/?#@!$&*+,;=%]";
    let path_chars = r"[\w\-.~:/?#@!$&*+;=%]";
    let bracketed_suffix = r"(?:[(\[]\w*[)\]])?";
    let no_trailing_punctuation = r"(?<![,.])";
    let no_trailing_path_punctuation = r"(?:(?<![:.;!?])|(?<=/\.)(?!\.)|(?<=/\.\.)(?!\.))";
    let dotted = r"(?=[\w\-.~:/?#@!$&*+;=%]*\.)";
    let bare_dotted = r"(?=[\w\-.~:/?#@!$&*+;=%]*\.[\w\-.~:/?#@!$&*+;=%])";
    let not_dotted = r"(?![\w\-.~:/?#@!$&*+;=%]*\.)";
    let dotted_spaces = r"(?:(?<![:;!?]) (?!\w+://)(?!\.{0,2}/)(?!~/)[\w\-.~:/?#@!$&*+;=%]*[/.])*";
    let any_spaces = r"(?:(?<![:;!?]) (?!\w+://)(?!\.{0,2}/)(?!~/)[\w\-.~:/?#@!$&*+;=%]+)*";
    let rooted_prefix =
        r"(?:\.\./|\./|(?<!\w)~/|(?:\w[\w\-.]*/)*(?<!\w)\$[A-Za-z_]\w*/|\.\w[\w\-.]*/|(?<![\w~/])/(?!/))";
    let scheme = format!("(?:{schemes})(?:{ipv6}|{scheme_chars}+{bracketed_suffix})+{no_trailing_punctuation}");
    let rooted = format!(
        "{rooted_prefix}(?:{dotted}{path_chars}+{dotted_spaces}{no_trailing_path_punctuation}\
         |{not_dotted}{path_chars}+{any_spaces}{no_trailing_path_punctuation})"
    );
    let bare = format!(r"(?<!\$)(?<!\w){bare_dotted}\w[\w\-.]*/{path_chars}+{no_trailing_path_punctuation}");
    Regex::new(&format!("{scheme}|{rooted}|{bare}")).expect("valid link pattern")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Word,
    Boundary,
    Empty,
}

/// Ranges that double and triple clicks select: words, wrapped lines,
/// command output and links. Points are absolute and ranges inclusive.
impl Terminal {
    fn last_row(&self) -> u64 {
        let grid = &self.screen().grid;
        grid.trimmed() + grid.total() as u64 - 1
    }

    fn row_wrapped(&self, row: u64) -> bool {
        self.line_at(row).is_some_and(|line| line.is_wrapped())
    }

    /// The first character of the cell at `point`, or of the wide
    /// character it is the right half of.
    fn character(&self, point: Point) -> Option<char> {
        let line = self.line_at(point.row)?;
        let mut cell = line.cell(point.column);
        if cell.is_spacer() && point.column > 0 {
            cell = line.cell(point.column - 1);
        }
        if !cell.is_written() {
            return None;
        }
        cell.content.as_char().or_else(|| self.cluster(cell.content)?.chars().next())
    }

    fn class(&self, point: Point) -> Class {
        let mut c = self.character(point);
        if c.is_none()
            && point.column == self.columns() - 1
            && point.row < self.last_row()
            && self.row_wrapped(point.row)
            && self.line_at(point.row + 1).is_some_and(|line| line.cell(1).is_spacer())
        {
            c = self.character(Point::new(point.row + 1, 0));
        }
        match c {
            None => Class::Empty,
            Some(c) if WORD_BOUNDARIES.contains(&c) => Class::Boundary,
            Some(_) => Class::Word,
        }
    }

    fn has_text(&self, point: Point) -> bool {
        self.character(point).is_some_and(|c| c != ' ' && c != '\t')
    }

    fn next_point(&self, point: Point) -> Point {
        if point.column + 1 < self.columns() {
            Point::new(point.row, point.column + 1)
        } else {
            Point::new(point.row + 1, 0)
        }
    }

    fn previous_point(&self, point: Point) -> Point {
        match point.column {
            0 => Point::new(point.row.saturating_sub(1), self.columns() - 1),
            x => Point::new(point.row, x - 1),
        }
    }

    /// The rows of the line that wraps through `point`.
    pub fn line_range(&self, point: Point) -> (Point, Point) {
        let (mut top, mut bottom) = (point.row, point.row);
        while top > self.screen().grid.trimmed() && self.row_wrapped(top - 1) {
            top -= 1;
        }
        while bottom < self.last_row() && self.row_wrapped(bottom) {
            bottom += 1;
        }
        (Point::new(top, 0), Point::new(bottom, self.columns() - 1))
    }

    /// `range` without the blanks at either end; None when it is all blank.
    pub fn trim_range(&self, (mut start, mut end): (Point, Point)) -> Option<(Point, Point)> {
        while !self.has_text(start) {
            if start >= end {
                return None;
            }
            start = self.next_point(start);
        }
        while !self.has_text(end) {
            end = self.previous_point(end);
        }
        Some((start, end))
    }

    /// The run of word or boundary characters around `point`, within its line.
    fn class_run(&self, point: Point) -> (Point, Point) {
        let class = self.class(point);
        let (mut start, mut end) = (point, point);
        loop {
            let previous = if start.column > 0 {
                Point::new(start.row, start.column - 1)
            } else if start.row > self.screen().grid.trimmed() && self.row_wrapped(start.row - 1) {
                Point::new(start.row - 1, self.columns() - 1)
            } else {
                break;
            };
            if self.class(previous) != class {
                break;
            }
            start = previous;
        }
        loop {
            let next = if end.column + 1 < self.columns() {
                Point::new(end.row, end.column + 1)
            } else if end.row < self.last_row() && self.row_wrapped(end.row) {
                Point::new(end.row + 1, 0)
            } else {
                break;
            };
            if self.class(next) != class {
                break;
            }
            end = next;
        }
        (start, end)
    }

    /// The word at `point`, or the first one from there toward `toward`
    /// when `point` is on an empty cell; None if there is none before it.
    pub fn word_range(&self, mut point: Point, toward: Point) -> Option<(Point, Point)> {
        let forward = point < toward;
        while self.class(point) == Class::Empty {
            if point == toward {
                return None;
            }
            point = if forward { self.next_point(point) } else { self.previous_point(point) };
        }
        Some(self.class_run(point))
    }

    /// The output of the command around `point`, by the OSC 133 marks;
    /// None on a prompt or input row.
    pub fn output_range(&self, point: Point) -> Option<(Point, Point)> {
        let marks = |row: u64| self.line_at(row).map_or(RowFlags::empty(), |line| line.flags & RowFlags::SEMANTIC);
        let first = self.screen().grid.trimmed();
        let last = self.last_row();
        let columns = self.columns();
        let marker = (first..=point.row).rev().find(|&row| !marks(row).is_empty());
        let (start, end_row) = if let Some(marker) = marker {
            if marks(marker) != RowFlags::OUTPUT_START {
                return None;
            }
            let next = (marker + 1..=last).find(|&row| !marks(row).is_empty());
            (Point::new(marker, 0), next.map_or(last, |next| next - 1))
        } else {
            let next = (point.row + 1..=last)
                .find(|&row| marks(row).contains(RowFlags::PROMPT_START))
                .filter(|&n| n > first)?;
            (Point::new(first, 0), next - 1)
        };
        let mut end = Point::new(end_row, columns - 1);
        while end != start && self.character(end).is_none() {
            end = self.previous_point(end);
        }
        Some((start, end))
    }

    /// The URL or file path under `point`.
    pub fn link_range(&self, point: Point) -> Option<(Point, Point)> {
        let (first, last) = self.line_range(point);
        let columns = self.columns();
        let reach = (LINK_REACH / columns) as u64;
        let mut text = String::new();
        let mut cells = Vec::new();
        for row in first.row.max(point.row.saturating_sub(reach))..=last.row.min(point.row + reach) {
            let Some(line) = self.line_at(row) else { continue };
            for x in 0..columns {
                let cell = line.cell(x);
                if cell.is_spacer() {
                    continue;
                }
                if cell.is_written() {
                    self.push_content(cell.content, &mut text);
                } else {
                    text.push(' ');
                }
                cells.resize(text.len(), Point::new(row, x));
            }
        }
        let mut offset = 0;
        while offset < text.len() {
            let Ok(Some(found)) = LINK.find(&text[offset..]) else { break };
            let (start, end) = (cells[offset + found.start()], cells[offset + found.end() - 1]);
            if start <= point && point <= end {
                return Some((start, end));
            }
            offset += found.end().max(1);
        }
        None
    }

    /// Selects `start..=end` as a click does, widening to the end of the
    /// row when only blanks follow.
    pub fn select(&mut self, start: Point, end: Point, trim_whitespace: bool) {
        self.start_selection(start, false);
        self.extend_selection(end, trim_whitespace);
    }

    pub fn select_all(&mut self) {
        let start = Point::new(self.screen().grid.trimmed(), 0);
        let end = Point::new(self.last_row(), self.columns() - 1);
        self.select(start, end, false);
    }
}
