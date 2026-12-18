use std::ops::Range;

use fancy_regex::Regex;

use crate::cell::Cell;
use crate::prompt::Point;
use crate::terminal::Terminal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Regex,
    IgnoreCase,
    Exact,
}

/// A compiled search pattern.
#[derive(Debug, Clone)]
pub struct Query {
    regex: Regex,
}

impl Query {
    /// # Errors
    /// When `pattern` is not a valid regular expression.
    pub fn new(pattern: &str, mode: SearchMode) -> Result<Self, fancy_regex::Error> {
        let pattern = match mode {
            SearchMode::Regex => pattern.to_owned(),
            SearchMode::IgnoreCase => format!("(?i){}", fancy_regex::escape(pattern)),
            SearchMode::Exact => fancy_regex::escape(pattern).into_owned(),
        };
        Ok(Self { regex: Regex::new(&pattern)? })
    }
}

/// A match from its first cell to its last, both inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub start: Point,
    pub end: Point,
}

/// Where a cell's text starts in a line's text, and the cells it covers.
#[derive(Debug, Clone, Copy)]
struct Span {
    byte: usize,
    start: Point,
    end: Point,
}

impl Terminal {
    /// The absolute rows a search covers: history and screen.
    pub fn search_rows(&self) -> Range<u64> {
        let grid = &self.screen().grid;
        grid.trimmed()..grid.trimmed() + grid.total() as u64
    }

    /// Matches of `query` in the lines that start in `rows`, joining rows
    /// that wrap. Returns them with the row after the last line read, so a
    /// long search can continue from there.
    pub fn search(&self, query: &Query, rows: Range<u64>) -> (Vec<SearchMatch>, u64) {
        let all = self.search_rows();
        let mut row = rows.start.max(all.start);
        let mut matches = Vec::new();
        let mut text = String::new();
        let mut spans = Vec::new();
        while row < rows.end.min(all.end) {
            text.clear();
            spans.clear();
            let first = row;
            loop {
                let wrapped = self.push_search_row(row, &mut text, &mut spans);
                row += 1;
                if !wrapped || row >= all.end {
                    break;
                }
            }
            self.collect_matches(query, first, &text, &spans, &mut matches);
        }
        (matches, row)
    }

    fn push_search_row(&self, row: u64, text: &mut String, spans: &mut Vec<Span>) -> bool {
        let Some(line) = self.line_at(row) else { return false };
        let cells = line.cells();
        let len =
            if line.is_wrapped() { cells.len() } else { cells.iter().rposition(Cell::is_written).map_or(0, |x| x + 1) };
        for (x, cell) in cells[..len].iter().enumerate() {
            if cell.is_spacer() {
                continue;
            }
            let width = if cells.get(x + 1).is_some_and(Cell::is_spacer) { 2 } else { 1 };
            spans.push(Span { byte: text.len(), start: Point::new(row, x), end: Point::new(row, x + width - 1) });
            if cell.is_written() {
                self.push_content(cell.content, text);
            } else {
                text.push(' ');
            }
        }
        line.is_wrapped()
    }

    fn collect_matches(&self, query: &Query, row: u64, text: &str, spans: &[Span], matches: &mut Vec<SearchMatch>) {
        let point_at = |byte: usize| match spans.partition_point(|span| span.byte <= byte) {
            0 => Point::new(row, 0),
            i if byte == text.len() => {
                let last = spans[i - 1].end;
                Point::new(last.row, (last.column + 1).min(self.columns() - 1))
            }
            i => spans[i - 1].start,
        };
        for found in query.regex.find_iter(text) {
            let Ok(found) = found else { break };
            let start = point_at(found.start());
            let end = if found.start() == found.end() {
                start
            } else {
                let i = spans.partition_point(|span| span.byte < found.end());
                spans[i - 1].end
            };
            matches.push(SearchMatch { start, end });
        }
    }
}
