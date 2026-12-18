use std::collections::VecDeque;

use crate::cell::{Cell, Color, Content, Flags};
use crate::grid::{Row, RowFlags, RowRef};

#[derive(Debug, Clone, Copy)]
struct Break {
    start: usize,
    flags: RowFlags,
}

/// One logical line of scrollback: the cells of its rows joined, without
/// the spacer head a wide character leaves at the end of a row it did not
/// fit. Rewrapping it to a new width only moves `breaks`.
#[derive(Debug, Clone, Default)]
struct Line {
    cells: Vec<Cell>,
    /// The first row's flags, without `WRAPPED`.
    flags: RowFlags,
    /// Where each row after the first starts, with its flags.
    breaks: Vec<Break>,
    /// The line continues on the screen.
    open: bool,
    /// Rows dropped from the top of the line by the history limit.
    hidden: usize,
    /// Cells removed from the front, so positions stay valid.
    drained: usize,
}

impl Line {
    fn rows(&self) -> usize {
        self.breaks.len() + 1 - self.hidden
    }

    fn start(&self, k: usize) -> usize {
        if k == 0 { 0 } else { self.breaks[k - 1].start }
    }

    fn end(&self, k: usize) -> usize {
        self.breaks.get(k).map_or(self.cells.len(), |b| b.start)
    }

    fn flags(&self, k: usize) -> RowFlags {
        if k == 0 { self.flags } else { self.breaks[k - 1].flags }
    }

    /// Removes the first `rows` rows for good.
    fn drain(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        let start = self.breaks[rows - 1].start;
        self.flags = self.breaks[rows - 1].flags;
        self.cells.drain(..start);
        self.breaks.drain(..rows);
        for b in &mut self.breaks {
            b.start -= start;
        }
        self.hidden -= rows;
        self.drained += start;
    }

    /// Breaks the line into rows of `columns` cells, as printing it at that
    /// width would: a wide character that would straddle the edge starts
    /// the next row, and each row takes the flags of the row its text
    /// came from.
    fn layout(&mut self, columns: usize) {
        self.drain(self.hidden);
        let last = self.start(self.breaks.len());
        let len = self.cells.iter().rposition(|cell| cell.is_written() || cell.bg != Color::Default);
        self.cells.truncate(len.map_or(0, |x| x + 1).max(last));
        if columns == 1 {
            self.narrow();
        }
        let sources = std::mem::take(&mut self.breaks);
        let len = self.cells.len();
        let mut next = 0;
        let mut last = self.flags;
        let mut start = 0;
        loop {
            let mut end = len.min(start + columns);
            let wide_break = end < len && columns > 1 && self.cells[end - 1].is_wide();
            if wide_break {
                end -= 1;
            }
            while next < sources.len() && sources[next].start <= start {
                last = sources[next].flags;
                next += 1;
            }
            let mut flags = if start == 0 { self.flags } else { last - RowFlags::SEMANTIC };
            let inside = |s: usize| s < len && (s < end || (wide_break && s == end));
            for source in sources[next..].iter().take_while(|b| inside(b.start)) {
                if !flags.intersects(RowFlags::SEMANTIC) {
                    flags = source.flags;
                }
            }
            if start == 0 {
                self.flags = flags;
            } else {
                self.breaks.push(Break { start, flags });
            }
            if end >= len {
                break;
            }
            start = end;
        }
    }

    /// Wide characters cannot fit one column: they become blanks.
    fn narrow(&mut self) {
        let cells = std::mem::take(&mut self.cells);
        let mut next = 0;
        for (x, cell) in cells.into_iter().enumerate() {
            while next < self.breaks.len() && self.breaks[next].start == x {
                self.breaks[next].start = self.cells.len();
                next += 1;
            }
            if cell.is_spacer() {
                continue;
            }
            self.cells.push(if cell.is_wide() {
                Cell { content: Content::BLANK, flags: cell.flags - Flags::WIDE - Flags::WRITTEN, ..cell }
            } else {
                cell
            });
        }
        for b in &mut self.breaks[next..] {
            b.start = self.cells.len();
        }
    }

    /// The visible row and column of cell `offset`.
    fn locate(&self, offset: usize) -> Option<(usize, usize)> {
        let offset = offset.checked_sub(self.drained)?;
        let k = self.breaks.partition_point(|b| b.start <= offset);
        Some((k.checked_sub(self.hidden)?, offset - self.start(k)))
    }
}

/// A cell in a logical line, which a rewrap moves to another row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Position {
    line: u64,
    offset: usize,
}

/// Scrollback as logical lines, so rewrapping it costs a few steps per row
/// instead of copying every cell.
#[derive(Debug, Clone, Default)]
pub(crate) struct History {
    lines: VecDeque<Line>,
    /// The first visible row of each line, counted from `base`.
    starts: VecDeque<usize>,
    base: usize,
    rows: usize,
    /// Lines ever dropped from the top.
    dropped: u64,
    columns: usize,
    spare: Vec<Vec<Cell>>,
}

impl History {
    pub(crate) fn new(columns: usize) -> Self {
        Self { columns, ..Self::default() }
    }

    pub(crate) fn rows(&self) -> usize {
        self.rows
    }

    /// The line holding row `index` and the row within it, hidden rows counted.
    fn find(&self, index: usize) -> (usize, usize) {
        let row = self.base + index;
        let number = self.starts.partition_point(|&start| start <= row) - 1;
        (number, row - self.starts[number] + self.lines[number].hidden)
    }

    pub(crate) fn row(&self, index: usize) -> RowRef<'_> {
        let (number, k) = self.find(index);
        let line = &self.lines[number];
        let wrapped = k < line.breaks.len() || line.open;
        let cells = &line.cells[line.start(k)..line.end(k)];
        let spacer_head = wrapped && self.columns > 1 && cells.len() + 1 == self.columns;
        let mut flags = line.flags(k);
        flags.set(RowFlags::WRAPPED, wrapped);
        RowRef::new(cells, flags, spacer_head)
    }

    /// Appends a row that left the top of the screen.
    pub(crate) fn push(&mut self, row: Row) {
        let wrapped = row.is_wrapped();
        let flags = row.flags - RowFlags::WRAPPED;
        let mut cells = row.into_cells();
        if wrapped {
            if cells.len() == self.columns && cells[self.columns - 1].flags.contains(Flags::SPACER_HEAD) {
                cells.pop();
            } else {
                cells.resize(self.columns, Cell::BLANK);
            }
        } else {
            let len = cells.iter().rposition(|cell| cell.is_written() || cell.bg != Color::Default);
            cells.truncate(len.map_or(0, |x| x + 1));
        }
        match self.lines.back_mut() {
            Some(line) if line.open => {
                line.breaks.push(Break { start: line.cells.len(), flags });
                line.cells.append(&mut cells);
                line.open = wrapped;
                self.recycle(cells);
            }
            _ => {
                self.starts.push_back(self.base + self.rows);
                self.lines.push_back(Line { cells, flags, open: wrapped, ..Line::default() });
            }
        }
        self.rows += 1;
    }

    /// Takes the last row off the end.
    pub(crate) fn pop(&mut self) -> Option<Row> {
        let line = self.lines.back_mut()?;
        let k = line.breaks.len();
        let row = self.row(self.rows - 1).to_row();
        let line = self.lines.back_mut().expect("checked above");
        if line.rows() == 1 {
            self.lines.pop_back();
            self.starts.pop_back();
        } else {
            line.cells.truncate(line.start(k));
            line.breaks.pop();
            line.open = true;
        }
        self.rows -= 1;
        Some(row)
    }

    /// Drops rows from the top until at most `max` remain, returning how many.
    pub(crate) fn limit(&mut self, max: usize) -> usize {
        let excess = self.rows.saturating_sub(max);
        let mut left = excess;
        while left > 0 {
            let line = self.lines.front_mut().expect("rows belong to lines");
            let rows = line.rows();
            if rows <= left {
                let line = self.lines.pop_front().expect("checked above");
                self.starts.pop_front();
                self.recycle(line.cells);
                self.dropped += 1;
                left -= rows;
            } else {
                line.hidden += left;
                self.starts[0] += left;
                if line.start(line.hidden) * 2 > line.cells.len() {
                    line.drain(line.hidden);
                }
                left = 0;
            }
        }
        self.base += excess;
        self.rows -= excess;
        excess
    }

    fn recycle(&mut self, cells: Vec<Cell>) {
        if self.spare.len() < 4 && cells.capacity() <= 2 * self.columns {
            self.spare.push(cells);
        }
    }

    /// A cleared cell buffer from a dropped row, to reuse.
    pub(crate) fn take_spare(&mut self) -> Option<Vec<Cell>> {
        let mut cells = self.spare.pop()?;
        cells.clear();
        Some(cells)
    }

    pub(crate) fn clear(&mut self) -> usize {
        let rows = self.rows;
        self.dropped += self.lines.len() as u64;
        self.base += rows;
        self.lines.clear();
        self.starts.clear();
        self.rows = 0;
        rows
    }

    /// Rewraps every line to `columns`.
    pub(crate) fn reflow(&mut self, columns: usize) {
        self.columns = columns;
        self.base = 0;
        self.rows = 0;
        self.starts.clear();
        for line in &mut self.lines {
            line.layout(columns);
            self.starts.push_back(self.rows);
            self.rows += line.rows();
        }
    }

    /// Sets the width of an empty history.
    pub(crate) fn set_columns(&mut self, columns: usize) {
        debug_assert_eq!(self.rows, 0);
        self.columns = columns;
    }

    /// The first row of the line that holds row `index`.
    pub(crate) fn line_start(&self, index: usize) -> usize {
        let (number, _) = self.find(index);
        self.starts[number] - self.base
    }

    /// The first row of the line that continues on the screen.
    pub(crate) fn open_start(&self) -> Option<usize> {
        self.lines.back().filter(|line| line.open).map(|_| self.starts[self.lines.len() - 1] - self.base)
    }

    /// Takes every row from `from`, the start of a line, to the end.
    pub(crate) fn split_off(&mut self, from: usize) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.rows.saturating_sub(from));
        while self.rows > from {
            rows.extend(self.pop());
        }
        rows.reverse();
        rows
    }

    /// Where the cell at row `index`, column `x` sits in its line.
    pub(crate) fn position(&self, index: usize, x: usize) -> Position {
        let (number, k) = self.find(index);
        let line = &self.lines[number];
        Position { line: self.dropped + number as u64, offset: line.drained + line.start(k) + x }
    }

    /// The row and column of `position` now, unless its row was dropped.
    pub(crate) fn locate(&self, position: Position) -> Option<(usize, usize)> {
        let number = usize::try_from(position.line.checked_sub(self.dropped)?).ok()?;
        let (k, x) = self.lines.get(number)?.locate(position.offset)?;
        Some((self.starts[number] - self.base + k, x))
    }

    pub(crate) fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.lines.iter().flat_map(|line| &line.cells)
    }

    pub(crate) fn remove_flags(&mut self, flags: RowFlags) {
        for line in &mut self.lines {
            line.flags.remove(flags);
            for b in &mut line.breaks {
                b.flags.remove(flags);
            }
        }
    }
}
