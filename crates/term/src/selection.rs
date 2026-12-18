use std::borrow::Cow;

use crate::cell::{Cell, Flags};
use crate::grid::RowRef;
use crate::prompt::Point;
use crate::terminal::Terminal;

/// A selected range of cells in absolute coordinates, both ends inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    begin: Point,
    pub start: Point,
    pub end: Point,
    pub rectangle: bool,
}

impl Selection {
    /// Whether `point` is selected.
    pub fn contains(&self, point: Point) -> bool {
        if self.rectangle {
            let (left, right) = self.columns();
            return (self.start.row..=self.end.row).contains(&point.row) && (left..=right).contains(&point.column);
        }
        self.start <= point && point <= self.end
    }

    /// The columns of a rectangular selection.
    pub fn columns(&self) -> (usize, usize) {
        (self.start.column.min(self.end.column), self.start.column.max(self.end.column))
    }

    /// The selected columns of `row`, inclusive.
    pub fn columns_in(&self, row: u64, columns: usize) -> Option<(usize, usize)> {
        if row < self.start.row || row > self.end.row {
            return None;
        }
        if self.rectangle {
            return Some(self.columns());
        }
        let first = if row == self.start.row { self.start.column } else { 0 };
        let last = if row == self.end.row { self.end.column } else { columns - 1 };
        (first <= last).then_some((first, last))
    }

    /// Rows `top..=bottom` moved by `delta` rows; selected text they
    /// overwrote is deselected.
    pub(crate) fn rows_moved(&mut self, top: u64, bottom: u64, delta: i64) -> bool {
        let begin_is_start = self.begin == self.start;
        let destination = (top as i64 + delta, bottom as i64 + delta);
        let mut keep = true;
        for point in [&mut self.start, &mut self.end] {
            if (top..=bottom).contains(&point.row) {
                point.row = (point.row as i64 + delta).max(0) as u64;
            } else if (destination.0..=destination.1).contains(&(point.row as i64)) {
                keep = false;
            }
        }
        self.begin = if begin_is_start { self.start } else { self.end };
        keep
    }
}

impl Terminal {
    pub fn selection(&self) -> Option<&Selection> {
        self.screen().selection.as_ref()
    }

    pub fn clear_selection(&mut self) {
        self.screen_mut().selection = None;
    }

    pub(crate) fn line_at(&self, row: u64) -> Option<RowRef<'_>> {
        let grid = &self.screen().grid;
        let index = row.checked_sub(grid.trimmed())?;
        (index < grid.total() as u64).then(|| grid.line(index as usize))
    }

    /// Starts a selection at `point`; a column one past the last selects the last.
    pub fn start_selection(&mut self, point: Point, rectangle: bool) {
        let columns = self.columns();
        let point = Point::new(point.row, point.column.min(columns - 1));
        self.screen_mut().selection = Some(Selection { begin: point, start: point, end: point, rectangle });
    }

    /// Extends the selection to `point`, widening it to the end of the row
    /// when nothing but blanks follow there.
    pub fn extend_selection(&mut self, point: Point, trim_whitespace: bool) {
        let columns = self.columns();
        let Some(mut selection) = self.screen().selection else { return };
        if point < selection.begin {
            selection.start = point;
            selection.end = selection.begin;
        } else {
            let mut point = point;
            if point.column >= columns {
                point.column = columns - 1;
            }
            selection.start = selection.begin;
            selection.end = point;
        }
        if !selection.rectangle {
            if selection.start.column > 0
                && self.line_at(selection.start.row).is_some_and(|row| row.cell(selection.start.column).is_spacer())
            {
                selection.start.column -= 1;
            }
            let is_text = |cells: &[Cell], x: usize| {
                let cell = cells[x];
                if cell.is_spacer() {
                    return x > 0 && cells[x - 1].is_written();
                }
                cell.is_written() && (!trim_whitespace || !cell.content.as_char().is_some_and(char::is_whitespace))
            };
            if let Some(row) = self.line_at(selection.end.row) {
                let cells = row.cells();
                let last =
                    if row.flags.intersects(crate::grid::RowFlags::DOUBLE_WIDTH) { columns / 2 } else { columns };
                let beyond = (selection.end.column..last.min(cells.len())).all(|x| !is_text(cells, x));
                if beyond {
                    selection.end.column = columns - 1;
                }
            }
        }
        self.screen_mut().selection = Some(selection);
    }

    /// The cells of an absolute row that copying considers: trailing
    /// unwritten cells dropped, unless `keep_background` keeps colored ones.
    fn copy_cells(&self, row: u64, keep_background: bool) -> (Cow<'_, [Cell]>, bool) {
        let Some(line) = self.line_at(row) else { return (Cow::Borrowed(&[]), false) };
        if line.len() > line.cells().len() {
            return (Cow::Owned(line.to_row().into_cells()), true);
        }
        let cells = line.cells();
        let mut count = cells.len();
        while count > 0
            && !line.is_wrapped()
            && !cells[count - 1].is_written()
            && (!keep_background || cells[count - 1].bg == crate::cell::Color::Default)
        {
            count -= 1;
        }
        if count > 0 && count < cells.len() && cells[count].is_spacer() {
            count += 1;
        }
        (Cow::Borrowed(&cells[..count]), line.is_wrapped())
    }

    fn push_cells(&self, cells: &[Cell], wrapped: bool, out: &mut String) {
        let guard = if wrapped { cells.len().checked_sub(1) } else { cells.iter().rposition(Cell::is_written) };
        for (x, cell) in cells.iter().enumerate() {
            if cell.content.grapheme_id().is_some() {
                self.push_content(cell.content, out);
            } else if (cell.is_written() || guard.is_some_and(|g| x <= g)) && !cell.is_spacer() {
                if cell.flags.contains(Flags::SPACER_HEAD) {
                    continue;
                }
                self.push_content(cell.content, out);
            }
        }
    }

    /// The text from `start` to `end` inclusive, with line breaks between
    /// rows that did not wrap.
    pub fn text(&self, start: Point, end: Point) -> String {
        let mut out = String::new();
        let mut last_len = 0;
        for row in start.row..=end.row {
            let (cells, wrapped) = self.copy_cells(row, false);
            last_len = cells.len();
            let stop = if row == end.row { (end.column + 1).min(cells.len()) } else { cells.len() };
            let first = if row == start.row { start.column } else { 0 }.min(stop);
            self.push_cells(&cells[first..stop], wrapped, &mut out);
            let newline = if row < end.row { !wrapped } else { end.column >= cells.len() };
            if newline {
                out.push('\n');
            }
        }
        let wrapped_wide = self.line_at(end.row).is_some_and(|row| {
            row.is_wrapped()
                && end.column + 1 >= last_len
                && row.cell(last_len.saturating_sub(1)).flags.contains(Flags::SPACER_HEAD)
        });
        if wrapped_wide && self.line_at(end.row + 1).is_some() {
            out.push_str(&self.text(Point::new(end.row + 1, 0), Point::new(end.row + 1, 1)));
        }
        out
    }

    /// The selected text as copying puts it on the clipboard. Without a
    /// selection, the current or last command region the shell marked.
    pub fn selected_text(&self, trim_trailing_spaces: bool) -> String {
        let Some(selection) = self.screen().selection else {
            let screen = self.screen();
            let Some((start, end)) = screen.prompts.copy_range() else { return String::new() };
            let start = start.max(Point::new(screen.grid.trimmed(), 0));
            if end <= start {
                return String::new();
            }
            let columns = self.columns();
            let end = if end.column == 0 {
                Point::new(end.row.saturating_sub(1), columns - 1)
            } else {
                Point::new(end.row, end.column - 1)
            };
            return self.text(start, end);
        };
        if selection.rectangle {
            let (left, right) = selection.columns();
            let mut out = String::new();
            for row in selection.start.row..=selection.end.row {
                let (cells, wrapped) = self.copy_cells(row, false);
                let end = (right + 1).min(cells.len());
                let start = left.min(end);
                let row_start = out.len();
                self.push_cells(&cells[start..end], wrapped, &mut out);
                while trim_trailing_spaces && out.len() > row_start && out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
            }
            while out.ends_with('\n') {
                out.pop();
            }
            return out;
        }
        let selected = self.text(selection.start, selection.end);
        let mut out = String::with_capacity(selected.len());
        let mut lines = selected.split('\n').peekable();
        while let Some(line) = lines.next() {
            out.push_str(if trim_trailing_spaces { line.trim_end_matches(' ') } else { line });
            if lines.peek().is_some() {
                out.push('\n');
            }
        }
        while out.ends_with('\n') {
            out.pop();
        }
        if out.is_empty() && !selected.contains('\n') { selected } else { out }
    }
}
