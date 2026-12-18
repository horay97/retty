use std::ops::Range;

use crate::cell::{Cell, Flags};
use crate::grid::{Row, RowFlags, RowRef};
use crate::modes::Modes;
use crate::screen::Screen;
use crate::terminal::{PromptClick, Terminal};

/// A cell position: an absolute row, counting rows ever dropped from the
/// scrollback, and a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Point {
    pub row: u64,
    pub column: usize,
}

impl Point {
    pub fn new(row: u64, column: usize) -> Self {
        Self { row, column }
    }
}

/// What the shell said it is doing, through OSC 133.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repl {
    #[default]
    None,
    Prompt,
    Input,
    Output,
}

/// The current prompt, input or output region and the last command output.
#[derive(Debug, Clone, Default)]
pub(crate) struct Prompts {
    pub mode: Repl,
    pub marked: bool,
    pub start: Point,
    pub end: Point,
    pub last_output: Option<(Point, Point)>,
    pub prompt: Option<Point>,
    pub resize: Option<Box<ResizePrompt>>,
}

#[derive(Debug, Clone)]
pub(crate) struct ResizePrompt {
    pub start: isize,
    pub rows: Vec<Row>,
}

impl Prompts {
    pub(crate) fn set_mode(&mut self, mode: Repl, cursor: Point) {
        if self.mode != mode {
            if self.mode == Repl::Output {
                self.last_output = Some((self.start, self.end.min(cursor)));
            }
            self.mode = mode;
            self.start = cursor;
            self.end = cursor;
        }
        if matches!(mode, Repl::Output | Repl::None) {
            self.prompt = None;
            self.resize = None;
        }
        if mode != Repl::None {
            self.marked = true;
        }
    }

    pub(crate) fn at_prompt(&self) -> bool {
        matches!(self.mode, Repl::Prompt | Repl::Input)
    }

    pub(crate) fn cursor_advanced(&mut self, cursor: Point) {
        self.resize = None;
        if self.mode != Repl::None && cursor >= self.end {
            self.end = cursor;
        }
    }

    pub(crate) fn erased(&mut self, from: Point, to: Point) {
        if self.mode != Repl::None && from <= self.end && to >= self.end {
            self.end = from;
        }
    }

    pub(crate) fn points_mut(&mut self) -> impl Iterator<Item = &mut Point> {
        let (output_start, output_end) = match &mut self.last_output {
            Some((start, end)) => (Some(start), Some(end)),
            None => (None, None),
        };
        [Some(&mut self.start), Some(&mut self.end), output_start, output_end, self.prompt.as_mut()]
            .into_iter()
            .flatten()
    }

    /// Rows `top..=bottom` moved up by `n` (down when negative) within the
    /// region; points pushed out of it stick to its edge.
    pub(crate) fn lines_scrolled(&mut self, top: u64, bottom: u64, n: i64, columns: usize) {
        for point in self.points_mut() {
            if point.row < top || point.row > bottom {
                continue;
            }
            let row = point.row as i64 - n;
            if row < top as i64 {
                *point = Point::new(top, 0);
            } else if row > bottom as i64 {
                *point = Point::new(bottom, columns);
            } else {
                point.row = row as u64;
            }
        }
    }

    /// Columns `left..=right` of rows `top..=bottom` moved up by `n`.
    pub(crate) fn rectangle_scrolled(&mut self, top: u64, bottom: u64, left: usize, right: usize, n: i64) {
        let pairs = [Some((&mut self.start, &mut self.end)), self.last_output.as_mut().map(|(s, e)| (s, e))];
        for (start, end) in pairs.into_iter().flatten() {
            if start.row != end.row
                || start.row < top
                || start.row > bottom
                || start.column < left
                || end.column > right + 1
            {
                continue;
            }
            let row = start.row as i64 - n;
            if row < top as i64 || row > bottom as i64 {
                let row = row.clamp(top as i64, bottom as i64) as u64;
                *start = Point::new(row, left);
                *end = *start;
            } else {
                start.row = row as u64;
                end.row = row as u64;
            }
        }
    }

    /// The region text copying falls back to without a selection.
    pub(crate) fn copy_range(&self) -> Option<(Point, Point)> {
        if !self.marked {
            return None;
        }
        let (start, end) = match self.last_output {
            Some(output) if self.mode == Repl::Input && self.start >= self.end => output,
            _ => (self.start, self.end),
        };
        (end > start).then_some((start, end))
    }
}

impl Screen {
    pub(crate) fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.grid.cells().chain(self.prompts.resize.iter().flat_map(|prompt| prompt.rows.iter().flat_map(Row::cells)))
    }

    /// Rows in `rows` that hold any of `flags`, oldest first.
    fn rows_with(&self, flags: RowFlags, rows: Range<u64>) -> impl DoubleEndedIterator<Item = u64> + '_ {
        let first = self.grid.trimmed();
        let end = first + self.grid.total() as u64;
        (rows.start.max(first)..rows.end.min(end))
            .filter(move |&row| self.grid.line((row - first) as usize).flags.intersects(flags))
    }
}

impl Terminal {
    pub fn display_row(&self, y: usize) -> RowRef<'_> {
        let screen = self.screen();
        if let Some(prompt) = &screen.prompts.resize
            && self.is_viewport_at_bottom()
            && let Some(row) = prompt.rows.get((y as isize - prompt.start) as usize)
        {
            let mut end = row.len().min(self.columns());
            if end > 0 && row.cell(end - 1).is_wide() {
                end -= 1;
            }
            return RowRef::new(&row.cells()[..end], row.flags, false);
        }
        self.viewport_row(y)
    }

    /// Where the shell is in its prompt, input and output cycle, as OSC 133
    /// last marked it on the current screen.
    pub fn repl(&self) -> Repl {
        self.screen().prompts.mode
    }

    /// The last row before `before` where a prompt starts, on the primary
    /// screen.
    pub fn previous_prompt(&self, before: u64) -> Option<u64> {
        self.primary().rows_with(RowFlags::PROMPT_START, 0..before).next_back()
    }

    /// The first row from `from` on where a prompt starts, on the primary
    /// screen.
    pub fn next_prompt(&self, from: u64) -> Option<u64> {
        self.primary().rows_with(RowFlags::PROMPT_START, from..u64::MAX).next()
    }

    /// The first and last rows of the last command output on the primary
    /// screen; output still running ends at the cursor.
    pub fn last_output_rows(&self) -> Option<(u64, u64)> {
        let screen = self.primary();
        let start = screen.rows_with(RowFlags::OUTPUT_START, 0..u64::MAX).next_back()?;
        let end = self.next_prompt(start + 1).map_or(screen.top() + screen.cursor.y as u64, |prompt| prompt - 1);
        Some((start, end))
    }

    /// What to send the shell for a click at `point`, as the current prompt
    /// asked through OSC 133 `cl` or `click_events`.
    pub fn prompt_click_input(&self, point: Point) -> Vec<u8> {
        if self.prompt_click == PromptClick::None || self.alternate {
            return Vec::new();
        }
        let Some(prompt) = self.prompt_start_row().filter(|&prompt| point.row >= prompt) else { return Vec::new() };
        let origin = match self.prompt_click {
            PromptClick::Relative => prompt,
            PromptClick::Absolute => self.screen().top(),
            _ => {
                let arrows = self.prompt_click_arrows(point);
                let application = self.modes.contains(Modes::CURSOR_KEYS);
                let arrow: &[u8] = match (arrows < 0, application) {
                    (true, false) => b"\x1b[D",
                    (true, true) => b"\x1bOD",
                    (false, false) => b"\x1b[C",
                    (false, true) => b"\x1bOC",
                };
                return arrow.repeat(arrows.unsigned_abs());
            }
        };
        let Some(row) = point.row.checked_sub(origin) else { return Vec::new() };
        format!("\x1b[<0;{};{}M", point.column + 1, row + 1).into_bytes()
    }

    fn prompt_start_row(&self) -> Option<u64> {
        let screen = self.screen();
        if !screen.prompts.at_prompt() {
            return None;
        }
        let start = screen.prompts.start.row;
        let row = screen.rows_with(RowFlags::PROMPT_START | RowFlags::OUTPUT_START, 0..start + 1).next_back()?;
        screen.rows_with(RowFlags::PROMPT_START, row..row + 1).next()
    }

    /// Cursor key presses that move the cursor through the input to the
    /// cell clicked, negative to the left.
    fn prompt_click_arrows(&self, point: Point) -> isize {
        let screen = self.screen();
        if screen.prompts.mode != Repl::Input {
            return 0;
        }
        let columns = self.columns();
        let grid = &screen.grid;
        let y = screen.cursor.y;
        let mut first = y;
        while first > 0 && grid.row(first - 1).is_wrapped() {
            first -= 1;
        }
        let mut last = y;
        while last < grid.lines() - 1 && grid.row(last).is_wrapped() {
            last += 1;
        }
        let position = |row: usize, column: usize| (row - first) * columns + column;
        let cell_at = |index: usize| {
            let row = grid.row(first + index / columns);
            let x = index % columns;
            (first + index / columns <= last && x < row.written_len()).then(|| row.cell(x))
        };
        let top = screen.top();
        let input = screen.prompts.start;
        let cursor = position(y, screen.cursor.x);
        let input_start = match input.row.checked_sub(top) {
            Some(row) if row as usize >= first => cursor.min(position(row as usize, input.column)),
            _ => 0,
        };
        let input_end = cursor.max(position(last, grid.row(last).written_len().min(columns)));
        let mut target = match point.row.checked_sub(top).map(|row| row as usize) {
            Some(row) if row >= first && row <= last => position(row, point.column).clamp(input_start, input_end),
            Some(row) if row > last => input_end,
            _ => input_start,
        };
        if target > input_start && cell_at(target).is_some_and(|cell| cell.flags.contains(Flags::SPACER)) {
            target -= 1;
        }
        let arrows = (cursor.min(target)..cursor.max(target))
            .filter(|&index| cell_at(index).is_some_and(|cell| !cell.flags.contains(Flags::SPACER)))
            .count() as isize;
        if target < cursor { -arrows } else { arrows }
    }
}
