use std::collections::VecDeque;
use std::ops::Range;

use bitflags::bitflags;

use crate::cell::{Cell, Color, Flags};
use crate::history::History;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct RowFlags: u8 {
        /// The row's text continues on the next row.
        const WRAPPED = 1 << 0;
        const DOUBLE_WIDTH = 1 << 1;
        const DOUBLE_HEIGHT_TOP = 1 << 2;
        const DOUBLE_HEIGHT_BOTTOM = 1 << 3;
        /// OSC 133 marks: a prompt, command input or command output begins here.
        const PROMPT_START = 1 << 4;
        const INPUT_START = 1 << 5;
        const OUTPUT_START = 1 << 6;

        const DOUBLE = Self::DOUBLE_WIDTH.bits() | Self::DOUBLE_HEIGHT_TOP.bits() | Self::DOUBLE_HEIGHT_BOTTOM.bits();
        const SEMANTIC = Self::PROMPT_START.bits() | Self::INPUT_START.bits() | Self::OUTPUT_START.bits();
    }
}

/// One line of cells. Cells past the end are implicitly blank, so a row is
/// only as long as the furthest column that was written or erased with a
/// background color.
#[derive(Debug, Clone, Default)]
pub struct Row {
    cells: Vec<Cell>,
    pub flags: RowFlags,
    /// Names the row's contents for the renderer; 0 once they change.
    stamp: u64,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        self.cells == other.cells && self.flags == other.flags
    }
}

impl Eq for Row {}

impl Row {
    pub(crate) fn stamp(&mut self, next: &mut u64) -> u64 {
        if self.stamp == 0 {
            *next += 1;
            self.stamp = *next;
        }
        self.stamp
    }

    pub fn from_cells(cells: Vec<Cell>, flags: RowFlags) -> Self {
        Self { cells, flags, stamp: 0 }
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub(crate) fn into_cells(self) -> Vec<Cell> {
        self.cells
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn cell(&self, x: usize) -> Cell {
        self.cells.get(x).copied().unwrap_or_default()
    }

    pub fn is_wrapped(&self) -> bool {
        self.flags.contains(RowFlags::WRAPPED)
    }

    pub(crate) fn set_wrapped(&mut self, wrapped: bool) {
        self.flags.set(RowFlags::WRAPPED, wrapped);
    }

    /// Ends the row's soft wrap, along with any spacer head it left.
    pub(crate) fn unwrap(&mut self, columns: usize) {
        if self.is_wrapped() {
            self.set_wrapped(false);
            if self.cell(columns - 1).flags.contains(Flags::SPACER_HEAD) {
                *self.cell_mut(columns - 1) = Cell::BLANK;
            }
        }
    }

    /// Whether any cell holds something other than a blank.
    pub fn has_text(&self) -> bool {
        self.cells.iter().any(|cell| !cell.is_blank())
    }

    /// Length without trailing cells the program never wrote.
    pub fn written_len(&self) -> usize {
        let mut len = self.cells.iter().rposition(Cell::is_written).map_or(0, |x| x + 1);
        if self.cells.get(len).is_some_and(Cell::is_spacer) {
            len += 1;
        }
        len
    }

    pub(crate) fn cells_mut(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }

    pub(crate) fn ensure(&mut self, len: usize) {
        if self.cells.len() < len {
            self.cells.resize(len, Cell::BLANK);
        }
    }

    pub(crate) fn cell_mut(&mut self, x: usize) -> &mut Cell {
        self.ensure(x + 1);
        &mut self.cells[x]
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.cells.truncate(len);
    }

    pub(crate) fn clear(&mut self) {
        self.cells.clear();
        self.flags = RowFlags::empty();
        self.stamp = 0;
    }

    /// Fills `range` with `cell`, growing the row as needed.
    pub(crate) fn fill(&mut self, range: Range<usize>, cell: Cell) {
        if range.is_empty() {
            return;
        }
        self.ensure(range.end);
        self.cells[range].fill(cell);
    }

    /// Erases `range` to blanks with background `bg`. Erasing to the end of
    /// a row with the default background shortens the row instead.
    pub(crate) fn erase(&mut self, range: Range<usize>, columns: usize, bg: Color) {
        self.split_wide_edges(range.clone());
        if range.end >= columns && bg == Color::Default {
            self.truncate(range.start);
        } else {
            self.fill(range, Cell::erased(bg));
        }
    }

    /// Erases the unprotected cells of `range`.
    pub(crate) fn erase_unprotected(&mut self, range: Range<usize>, bg: Color) {
        let end = range.end.min(self.cells.len());
        for x in range.start..end {
            if !self.cells[x].flags.contains(Flags::PROTECTED) {
                self.split_wide_at(x);
                self.split_wide_at(x + 1);
                self.cells[x] = Cell::erased(bg);
            }
        }
    }

    /// Turns a wide character that straddles column `x` into blanks.
    pub(crate) fn split_wide_at(&mut self, x: usize) {
        if x > 0 && self.cells.get(x).is_some_and(Cell::is_spacer) {
            self.cells[x - 1].unwiden();
            self.cells[x].unwiden();
        }
    }

    /// Turns wide characters cut by either edge of `range` into blanks.
    pub(crate) fn split_wide_edges(&mut self, range: Range<usize>) {
        self.split_wide_at(range.start);
        self.split_wide_at(range.end);
    }
}

/// A row of the screen or the scrollback, borrowed.
#[derive(Debug, Clone, Copy)]
pub struct RowRef<'a> {
    cells: &'a [Cell],
    pub flags: RowFlags,
    /// A spacer head follows `cells` at the last column.
    spacer_head: bool,
}

impl<'a> RowRef<'a> {
    pub(crate) fn new(cells: &'a [Cell], flags: RowFlags, spacer_head: bool) -> Self {
        Self { cells, flags, spacer_head }
    }

    /// The row's cells, without a trailing spacer head.
    pub fn cells(&self) -> &'a [Cell] {
        self.cells
    }

    pub fn len(&self) -> usize {
        self.cells.len() + usize::from(self.spacer_head)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn cell(&self, x: usize) -> Cell {
        match self.cells.get(x) {
            Some(cell) => *cell,
            None if self.spacer_head && x == self.cells.len() => Cell { flags: Flags::SPACER_HEAD, ..Cell::BLANK },
            None => Cell::default(),
        }
    }

    pub fn is_wrapped(&self) -> bool {
        self.flags.contains(RowFlags::WRAPPED)
    }

    pub fn to_row(&self) -> Row {
        let mut cells = Vec::with_capacity(self.len());
        cells.extend_from_slice(self.cells);
        if self.spacer_head {
            cells.push(self.cell(self.cells.len()));
        }
        Row::from_cells(cells, self.flags)
    }
}

impl<'a> From<&'a Row> for RowRef<'a> {
    fn from(row: &'a Row) -> Self {
        Self::new(&row.cells, row.flags, false)
    }
}

/// The rows of one screen buffer: scrollback followed by the visible screen.
#[derive(Debug, Clone)]
pub struct Grid {
    pub(crate) history: History,
    screen: VecDeque<Row>,
    columns: usize,
    max_history: usize,
    trimmed: u64,
    spare: Vec<Row>,
    generation: u64,
}

impl Grid {
    pub fn new(lines: usize, columns: usize, max_history: usize) -> Self {
        Self {
            history: History::new(columns),
            screen: (0..lines).map(|_| Row::default()).collect(),
            columns,
            max_history,
            trimmed: 0,
            spare: Vec::new(),
            generation: 0,
        }
    }

    pub fn lines(&self) -> usize {
        self.screen.len()
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn history(&self) -> usize {
        self.history.rows()
    }

    pub fn max_history(&self) -> usize {
        self.max_history
    }

    /// Rows ever dropped from the top of the scrollback.
    pub fn trimmed(&self) -> u64 {
        self.trimmed
    }

    pub fn total(&self) -> usize {
        self.history() + self.lines()
    }

    /// Changes whenever scrollback rows change in place, as a resize
    /// rewraps them; rows pushed or trimmed do not change it.
    pub fn history_generation(&self) -> u64 {
        self.generation
    }

    /// A row by index into scrollback and screen together.
    pub fn line(&self, index: usize) -> RowRef<'_> {
        match index.checked_sub(self.history()) {
            Some(y) => (&self.screen[y]).into(),
            None => self.history.row(index),
        }
    }

    /// A screen row, counted from the top of the visible screen.
    pub fn row(&self, y: usize) -> &Row {
        &self.screen[y]
    }

    pub(crate) fn row_mut(&mut self, y: usize) -> &mut Row {
        let row = &mut self.screen[y];
        row.stamp = 0;
        row
    }

    /// Gives each screen row that changed since it was last stamped a new
    /// stamp from `next`, and writes every screen row's stamp to `stamps`.
    pub(crate) fn stamp_rows(&mut self, next: &mut u64, stamps: &mut Vec<u64>) {
        stamps.clear();
        for row in &mut self.screen {
            stamps.push(row.stamp(next));
        }
    }

    pub fn screen_rows(&self) -> impl ExactSizeIterator<Item = &Row> + DoubleEndedIterator {
        self.screen.iter()
    }

    /// Every cell of the scrollback and the screen.
    pub(crate) fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.history.cells().chain(self.screen.iter().flat_map(Row::cells))
    }

    pub(crate) fn remove_row_flags(&mut self, flags: RowFlags) {
        self.history.remove_flags(flags);
        self.generation += 1;
        for row in &mut self.screen {
            row.flags.remove(flags);
            row.stamp = 0;
        }
    }

    fn blank_row(&mut self, fill: Color) -> Row {
        let mut row = self.spare.pop().unwrap_or_else(|| {
            let cells = self.history.take_spare().unwrap_or_else(|| Vec::with_capacity(self.columns));
            Row::from_cells(cells, RowFlags::empty())
        });
        if fill != Color::Default {
            row.fill(0..self.columns, Cell::erased(fill));
        }
        row
    }

    fn recycle(&mut self, mut row: Row) {
        if self.spare.len() < 4 {
            row.clear();
            self.spare.push(row);
        }
    }

    /// Scrolls screen rows `0..=bottom` up by one, moving the top row into
    /// the scrollback. Returns the number of scrollback rows dropped.
    pub(crate) fn scroll_into_history(&mut self, bottom: usize, fill: Color) -> usize {
        let row = self.blank_row(fill);
        let top = self.screen.pop_front().expect("the screen has rows");
        self.screen.insert(bottom, row);
        self.history.push(top);
        self.trim_history()
    }

    /// Drops scrollback rows beyond the limit. Returns how many were dropped.
    pub(crate) fn trim_history(&mut self) -> usize {
        let dropped = self.history.limit(self.max_history);
        self.trimmed += dropped as u64;
        dropped
    }

    /// Scrolls screen rows `top..=bottom` up by `n`, filling at the bottom.
    pub(crate) fn scroll_up(&mut self, top: usize, bottom: usize, n: usize, fill: Color) {
        let n = n.min(bottom + 1 - top);
        for _ in 0..n {
            let removed = self.screen.remove(top).unwrap_or_default();
            self.recycle(removed);
            let row = self.blank_row(fill);
            self.screen.insert(bottom, row);
        }
    }

    /// Scrolls screen rows `top..=bottom` down by `n`, filling at the top.
    pub(crate) fn scroll_down(&mut self, top: usize, bottom: usize, n: usize, fill: Color) {
        let n = n.min(bottom + 1 - top);
        for _ in 0..n {
            let removed = self.screen.remove(bottom).unwrap_or_default();
            self.recycle(removed);
            let row = self.blank_row(fill);
            self.screen.insert(top, row);
        }
    }

    pub(crate) fn set_max_history(&mut self, max_history: usize) -> usize {
        self.max_history = max_history;
        self.trim_history()
    }

    pub(crate) fn clear_history(&mut self) -> usize {
        let rows = self.history.clear();
        self.trimmed += rows as u64;
        rows
    }

    /// Takes the rows from scrollback row `from`, the start of a line, through the screen.
    pub(crate) fn take_tail(&mut self, from: usize) -> Vec<Row> {
        let mut rows = self.history.split_off(from);
        rows.extend(self.screen.drain(..));
        rows
    }

    /// Ends a resize: all but the last `lines` of `rows` join the scrollback.
    /// Returns the number of scrollback rows dropped.
    pub(crate) fn put_tail(&mut self, mut rows: Vec<Row>, lines: usize, columns: usize) -> usize {
        debug_assert!(rows.len() >= lines);
        self.generation += 1;
        self.columns = columns;
        if self.history.rows() == 0 {
            self.history.set_columns(columns);
        }
        let mut screen = rows.split_off(rows.len() - lines);
        for row in rows {
            self.history.push(row);
        }
        for row in &mut screen {
            row.stamp = 0;
        }
        self.screen = screen.into();
        self.trim_history()
    }
}
