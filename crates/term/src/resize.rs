use crate::cell::{Cell, Color, Content, Flags};
use crate::event::Event;
use crate::grid::{Row, RowFlags};
use crate::history::History;
use crate::modes::Modes;
use crate::prompt::{Point, ResizePrompt};
use crate::screen::Screen;
use crate::terminal::{Margins, Terminal};

/// Which prompt rows a shell redraws after a resize, so they are cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PromptRedraw {
    Off,
    /// The prompt and everything below it.
    #[default]
    All,
    /// Only the row of the cursor.
    Last,
}

/// A position that follows its cell through a resize: a row index into
/// scrollback and screen together, and a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pin {
    row: usize,
    x: usize,
}

const CURSOR: usize = 0;

/// The rows of one screen while it is resized, from the start of the line
/// that continues onto it, with the pins that follow them. The cursor is
/// `pins[CURSOR]`.
struct Layout {
    rows: Vec<Row>,
    lines: usize,
    columns: usize,
    pins: Vec<Pin>,
    /// The leading pins that are cursors.
    cursors: usize,
}

/// The rows from `start` the shell will redraw, which reflow as one blank row each.
#[derive(Clone, Copy)]
struct Blank {
    pin: usize,
    to_bottom: bool,
}

impl Terminal {
    /// Resizes both screens. With wraparound on, the primary screen reflows
    /// soft-wrapped lines to the new width. An empty size is ignored.
    pub fn resize(&mut self, lines: usize, columns: usize) {
        let reflow = self.modes.contains(Modes::WRAP);
        self.resize_screens(lines, columns, reflow);
    }

    pub(crate) fn resize_screens(&mut self, lines: usize, columns: usize, reflow: bool) {
        if lines == 0 || columns == 0 {
            return;
        }
        if self.synchronized {
            self.synchronized = false;
            self.events.push(Event::SynchronizedOutput(false));
        }
        if lines == self.lines() && columns == self.columns() {
            return;
        }
        let redraw = self.prompt_redraw;
        let [primary, alternate] = &mut self.screens;
        primary.resize(lines, columns, reflow, redraw);
        alternate.resize(lines, columns, false, PromptRedraw::Off);
        self.margins = Margins { top: 0, bottom: lines - 1, left: 0, right: columns - 1 };
        self.tabs.truncate(columns);
        let kept = self.tabs.len();
        self.tabs.extend((kept..columns).map(|x| x % 8 == 0 && x != 0));
        if self.modes.contains(Modes::RESIZE_REPORTS) {
            self.report_size_in_band();
        }
    }
}

impl Screen {
    fn resize(&mut self, lines: usize, columns: usize, reflow: bool, redraw: PromptRedraw) {
        self.selection = None;
        let old_columns = self.grid.columns();
        let old_lines = self.grid.lines();
        let trimmed = self.grid.trimmed();
        let (cursor_pin, cursor_after) = self.cursor_pin(self.cursor.x, self.cursor.y, self.cursor.pending_wrap);
        let mut pins = vec![cursor_pin];
        let saved_after = self.saved.as_ref().map(|saved| {
            let (pin, after) = self.cursor_pin(saved.x, saved.y, saved.pending_wrap);
            pins.push(pin);
            after
        });
        let first_prompt_pin = pins.len();
        let mut prompt_points = Vec::new();
        for point in self.prompts.points_mut() {
            let Some(row) = point.row.checked_sub(trimmed) else { continue };
            let after = point.column > 0;
            prompt_points.push(after);
            pins.push(Pin { row: row as usize, x: (point.column - usize::from(after)).min(old_columns - 1) });
        }
        let first_placement_pin = pins.len();
        let old_top = self.top() as i64;
        let rows = self.grid.total() as i64;
        let mut pinned = Vec::with_capacity(self.placements.all().len());
        for placement in self.placements.all() {
            let row = placement.row - trimmed as i64;
            let pin = placement.scrolling && (0..rows).contains(&row);
            if pin {
                pins.push(Pin { row: row as usize, x: placement.column.min(old_columns - 1) });
            }
            pinned.push(pin);
        }
        let blank = self.redraw_start(redraw).map(|row| {
            if self.prompts.resize.is_none() {
                let start = row.saturating_sub(self.grid.history());
                let end = if redraw == PromptRedraw::Last {
                    start
                } else {
                    let input = self.prompts.end.row.saturating_sub(self.top()) as usize;
                    self.cursor.y.max(input).min(old_lines - 1)
                };
                let rows = (start..=end).map(|y| self.grid.row(y).clone()).collect();
                self.prompts.resize = Some(Box::new(ResizePrompt { start: start as isize, rows }));
            }
            pins.push(Pin { row, x: 0 });
            pins.len() - 1
        });
        let viewport = self.viewport.map(|row| {
            let row = (row.saturating_sub(trimmed) as usize).min(self.grid.total() - 1);
            pins.push(Pin { row, x: 0 });
            pins.len() - 1
        });

        let rewrap = reflow && columns != old_columns;
        let history = &self.grid.history;
        let history_rows = history.rows();
        let mut tail = if columns != old_columns && !reflow { 0 } else { history.open_start().unwrap_or(history_rows) };
        if let Some(blank) = blank
            && pins[blank].row < tail
        {
            tail = history.line_start(pins[blank].row);
        }
        let cursor_at_bottom = pins[CURSOR].row + 1 >= history_rows + old_lines;
        let missing = lines.saturating_sub(history_rows + old_lines - tail);
        if rewrap && columns < old_columns && cursor_at_bottom && missing > 0 && tail > 0 {
            tail = history.line_start(tail.saturating_sub(missing));
        }
        let positions: Vec<_> =
            pins.iter().map(|pin| (pin.row < tail).then(|| history.position(pin.row, pin.x))).collect();
        let tail_pins =
            pins.iter().filter(|pin| pin.row >= tail).map(|pin| Pin { row: pin.row - tail, ..*pin }).collect();
        let blank = blank.map(|pin| Blank {
            pin: pin - positions[..pin].iter().flatten().count(),
            to_bottom: redraw == PromptRedraw::All,
        });

        let mut layout = Layout {
            rows: self.grid.take_tail(tail),
            lines: old_lines,
            columns: old_columns,
            pins: tail_pins,
            cursors: first_prompt_pin,
        };
        let history = &mut self.grid.history;
        if rewrap {
            history.reflow(columns);
        }
        let located: Vec<_> =
            positions.iter().map(|position| position.and_then(|position| history.locate(position))).collect();
        if !rewrap {
            layout.resize_lines(lines, history);
            layout.cut_columns(columns);
        } else if columns > old_columns {
            layout.reflow(columns, blank, history);
            layout.resize_lines(lines, history);
        } else {
            layout.resize_lines(lines, history);
            layout.reflow(columns, blank, history);
        }
        let base = history.rows();
        if let Some(blank) = blank {
            layout.blank(blank);
        } else {
            self.prompts.resize = None;
        }
        let Layout { rows, pins: tail_pins, .. } = layout;
        let dropped = self.grid.put_tail(rows, lines, columns);
        let mut tail_pins = tail_pins.into_iter();
        let pins: Vec<Option<Pin>> = located
            .into_iter()
            .zip(&positions)
            .map(|(located, position)| match position {
                Some(_) => located.map(|(row, x)| Pin { row, x: x.min(columns - 1) }),
                None => tail_pins.next().map(|pin| Pin { row: base + pin.row, ..pin }),
            })
            .map(|pin| pin.and_then(|pin| pin.row.checked_sub(dropped).map(|row| Pin { row, ..pin })))
            .collect();
        let at_top = Pin { row: 0, x: 0 };

        let history = self.grid.history();
        let active = |pin: Pin| pin.row.checked_sub(history).filter(|&y| y < lines);
        let cursor = pins[CURSOR].unwrap_or(at_top);
        let y = active(cursor).unwrap_or(if cursor.row < history { 0 } else { lines - 1 });
        if let Some(prompt) = &mut self.prompts.resize {
            prompt.start += y as isize - self.cursor.y as isize;
        }
        (self.cursor.x, self.cursor.pending_wrap) = place(cursor.x, cursor_after, columns);
        self.cursor.y = y;
        self.cursor.x = self.cursor.x.min(self.line_columns(y) - 1);
        if let (Some(saved), Some(after)) = (&mut self.saved, saved_after) {
            let (y, x, after) = match pins[CURSOR + 1].and_then(|pin| active(pin).map(|y| (y, pin))) {
                Some((y, pin)) => (y, pin.x, after),
                None => (0, 0, false),
            };
            (saved.x, saved.pending_wrap) = place(x, after, columns);
            saved.y = y;
        }

        let new_top = self.top() as i64;
        let new_trimmed = self.grid.trimmed() as i64;
        let mut placement_pins = pins[first_placement_pin..].iter();
        let mut pinned = pinned.into_iter();
        self.placements.retain(|placement| {
            if pinned.next() == Some(true) {
                let Some(Some(pin)) = placement_pins.next() else { return false };
                placement.row = new_trimmed + pin.row as i64;
                true
            } else if !placement.scrolling {
                placement.row = new_top + placement.row - old_top;
                true
            } else {
                false
            }
        });

        let trimmed_now = self.grid.trimmed();
        self.viewport = viewport
            .map(|pin| pins[pin].map_or(trimmed_now, |pin| trimmed_now + pin.row as u64))
            .filter(|&row| row < self.top());

        let mut prompt_pins = pins[first_prompt_pin..].iter().zip(&prompt_points);
        for point in self.prompts.points_mut() {
            if point.row < trimmed {
                continue;
            }
            let Some((pin, &after)) = prompt_pins.next() else { break };
            *point = match pin {
                Some(pin) => Point::new(self.grid.trimmed() + pin.row as u64, pin.x + usize::from(after)),
                None => Point::new(self.grid.trimmed(), 0),
            };
        }
    }

    /// Pins a cursor that sits just past text, or waits to wrap, to that
    /// text's last cell, so a reflow keeps it beside the text instead of
    /// pushing it onto a row of its own.
    fn cursor_pin(&self, x: usize, y: usize, pending_wrap: bool) -> (Pin, bool) {
        let row = self.grid.row(y);
        let after_text = x > 0 && row.cell(x - 1).is_written() && !row.cell(x).is_written();
        let after = pending_wrap || after_text;
        (Pin { row: self.grid.history() + y, x: if after && !pending_wrap { x - 1 } else { x } }, after)
    }

    /// The row index of where the prompt the shell redraws begins.
    fn redraw_start(&self, redraw: PromptRedraw) -> Option<usize> {
        if !self.prompts.at_prompt() {
            return None;
        }
        let row = self.grid.history() + self.cursor.y;
        match redraw {
            PromptRedraw::Off => None,
            PromptRedraw::Last => Some(row),
            PromptRedraw::All => {
                (0..=row).rev().find(|&index| self.grid.line(index).flags.contains(RowFlags::PROMPT_START))
            }
        }
    }
}

fn is_empty(cell: &Cell) -> bool {
    !cell.is_written() && cell.bg == Color::Default
}

fn has_text(row: &Row) -> bool {
    row.cells().iter().any(Cell::is_written)
}

impl Layout {
    fn history(&self) -> usize {
        self.rows.len() - self.lines
    }

    fn has_pin(&self, row: usize) -> bool {
        self.pins.iter().any(|pin| pin.row == row)
    }

    /// Changes the number of screen rows. Fewer rows drop blank rows from
    /// the bottom first; more rows come back from the scrollback when the
    /// cursor sits on the last row, and are blank otherwise.
    fn resize_lines(&mut self, lines: usize, history: &mut History) {
        if lines < self.lines {
            let mut excess = self.lines - lines;
            while excess > 0 {
                let last = self.rows.len() - 1;
                if has_text(&self.rows[last]) || self.has_pin(last) {
                    break;
                }
                self.rows.pop();
                excess -= 1;
            }
        } else if lines > self.lines {
            let cursor_at_bottom = self.pins[CURSOR].row + 1 >= self.rows.len();
            if cursor_at_bottom {
                self.pull(lines, history);
            }
            let wanted = if cursor_at_bottom { lines } else { self.rows.len() + lines - self.lines };
            self.rows.resize_with(wanted.max(self.rows.len()).max(lines), Row::default);
        }
        self.lines = lines;
    }

    /// Changes the width without reflowing: rows are cut at the new edge.
    fn cut_columns(&mut self, columns: usize) {
        if columns < self.columns {
            for row in &mut self.rows {
                let start = if row.cell(columns - 1).is_wide() { columns - 1 } else { columns };
                row.truncate(start);
            }
            for pin in &mut self.pins {
                pin.x = pin.x.min(columns - 1);
            }
        }
        self.columns = columns;
    }

    /// Takes rows back from the end of the scrollback until there are `lines`.
    fn pull(&mut self, lines: usize, history: &mut History) {
        let pulled: Vec<Row> =
            std::iter::from_fn(|| history.pop()).take(lines.saturating_sub(self.rows.len())).collect();
        for pin in &mut self.pins {
            pin.row += pulled.len();
        }
        self.rows.splice(0..0, pulled.into_iter().rev());
    }

    /// Clears the rows the shell will redraw.
    fn blank(&mut self, blank: Blank) {
        let start = self.pins[blank.pin].row;
        let end = if blank.to_bottom { self.rows.len() } else { (start + 1).min(self.rows.len()) };
        for row in &mut self.rows[start..end] {
            let flags = row.flags & !RowFlags::WRAPPED;
            row.clear();
            row.flags = flags;
        }
    }

    /// Rows of wrapped continuations from the screen top down to `row`.
    fn continuations_above(&self, row: usize) -> usize {
        let top = self.history();
        (top.max(1)..=row).filter(|&index| self.rows[index - 1].is_wrapped()).count()
    }

    /// Rewraps every line to `columns`, keeping the rows below the cursor.
    fn reflow(&mut self, columns: usize, blank: Option<Blank>, history: &mut History) {
        let cursor = self.pins[CURSOR];
        let preserved = (cursor.row >= self.history())
            .then(|| (self.lines - (cursor.row - self.history() + 1), self.continuations_above(cursor.row)));
        let rows = std::mem::take(&mut self.rows);
        let blank_from = blank.map(|blank| (self.pins[blank.pin].row, blank.to_bottom));
        let mut writer = Reflow::new(columns, self.columns, std::mem::take(&mut self.pins), self.cursors);
        for (index, row) in rows.iter().enumerate() {
            let continuation = index > 0 && rows[index - 1].is_wrapped();
            let blanking = blank_from.is_some_and(|(start, to_bottom)| index == start || (to_bottom && index > start));
            if blanking {
                writer.blank_row(row, index);
            } else {
                writer.row(row, index, continuation);
            }
        }
        (self.rows, self.pins) = writer.finish();
        self.columns = columns;
        self.pull(self.lines, history);
        if self.rows.len() < self.lines {
            self.rows.resize_with(self.lines, Row::default);
        }
        let Some((remaining, wrapped)) = preserved else { return };
        let cursor = self.pins[CURSOR].row;
        let Some(y) = cursor.checked_sub(self.history()) else { return };
        let below = self.lines - (y + 1);
        let added_wraps = self.continuations_above(cursor).saturating_sub(wrapped);
        let missing = remaining.saturating_sub(added_wraps).saturating_sub(below);
        self.rows.resize_with(self.rows.len() + missing, Row::default);
    }
}

/// Writes reflowed rows, as printing their text at the new width would.
/// Pins are read in the old rows and land in `moved`, in the new ones.
struct Reflow {
    columns: usize,
    old_columns: usize,
    rows: Vec<Row>,
    x: usize,
    pending_wrap: bool,
    deferred: usize,
    pins: Vec<Pin>,
    /// The leading pins that are cursors, which keep the cells up to them.
    cursors: usize,
    moved: Vec<Option<Pin>>,
}

impl Reflow {
    fn new(columns: usize, old_columns: usize, pins: Vec<Pin>, cursors: usize) -> Self {
        let moved = vec![None; pins.len()];
        Self {
            columns,
            old_columns,
            rows: vec![Row::default()],
            x: 0,
            pending_wrap: false,
            deferred: 0,
            pins,
            cursors,
            moved,
        }
    }

    fn current(&mut self) -> &mut Row {
        self.rows.last_mut().expect("reflow always has a row")
    }

    fn new_row(&mut self) {
        self.rows.push(Row::default());
        self.x = 0;
        self.pending_wrap = false;
    }

    fn flush_deferred(&mut self) {
        for _ in 0..std::mem::take(&mut self.deferred) {
            self.new_row();
        }
    }

    fn forward(&mut self) {
        if self.x == self.columns - 1 {
            self.pending_wrap = true;
        } else {
            self.x += 1;
        }
    }

    fn write(&mut self, cell: Cell) {
        let x = self.x;
        *self.current().cell_mut(x) = cell;
        self.forward();
    }

    fn take_metadata(&mut self, row: &Row) {
        let current = self.current();
        current.flags = (current.flags & RowFlags::WRAPPED) | (row.flags & !RowFlags::WRAPPED);
    }

    fn move_pins(&mut self, index: usize, x: usize) {
        let target = Pin { row: self.rows.len() - 1, x: self.x };
        for (pin, moved) in self.pins.iter().zip(&mut self.moved) {
            if moved.is_none() && pin.row == index && pin.x == x {
                *moved = Some(target);
            }
        }
    }

    fn row(&mut self, row: &Row, index: usize, continuation: bool) {
        let cells = row.cells();
        let mut len = if row.is_wrapped() {
            self.old_columns
        } else {
            let len = cells.iter().rposition(|cell| !is_empty(cell)).map_or(0, |x| x + 1);
            if len == 0 && row.flags.intersects(RowFlags::SEMANTIC) { 1 } else { len }
        };
        let destination_x = if self.deferred > 0 || self.pending_wrap { 0 } else { self.x };
        let trimmed = len;
        let mut has_pins = false;
        for (number, pin) in self.pins.iter_mut().enumerate().filter(|(_, pin)| pin.row == index) {
            has_pins = true;
            if number < self.cursors {
                if number != CURSOR && pin.x >= trimmed {
                    pin.x = pin.x.min(self.columns - 1 - destination_x);
                }
                len = len.max(pin.x + 1);
            }
        }
        if len == 0 {
            if has_pins && !continuation {
                self.blank_row(row, index);
            } else {
                self.deferred += 1;
            }
            return;
        }
        if has_pins {
            for pin in self.pins[self.cursors..].iter_mut().filter(|pin| pin.row == index) {
                pin.x = pin.x.min(len - 1);
            }
        }
        self.flush_deferred();
        let marked = self.current().flags.intersects(RowFlags::SEMANTIC);
        if !continuation || (!self.pending_wrap && (self.x == 0 || !marked)) {
            self.take_metadata(row);
        }
        let mut x = 0;
        while x < len {
            if self.pending_wrap {
                self.current().set_wrapped(true);
                self.new_row();
                self.take_metadata(row);
                self.current().flags.remove(RowFlags::SEMANTIC);
            }
            if has_pins {
                self.move_pins(index, x);
            }
            let cell = row.cell(x);
            if cell.flags.contains(Flags::SPACER_HEAD) {
                x += 1;
            } else if cell.is_wide() && self.columns == 1 {
                self.write(Cell { content: Content::BLANK, flags: cell.flags - Flags::WIDE - Flags::WRITTEN, ..cell });
                if has_pins {
                    self.move_pins(index, x + 1);
                }
                x += 2;
            } else if cell.is_wide() && self.x == self.columns - 1 {
                self.write(Cell { flags: Flags::SPACER_HEAD, ..Cell::BLANK });
            } else if cell.is_spacer() && self.columns == 1 {
                x += 1;
            } else {
                self.write(cell);
                x += 1;
            }
        }
        if !row.is_wrapped() {
            self.deferred += 1;
        }
    }

    fn blank_row(&mut self, row: &Row, index: usize) {
        if self.deferred == 0 && (self.x > 0 || self.pending_wrap) {
            self.deferred = 1;
        }
        let keep = row.flags.intersects(RowFlags::SEMANTIC) || self.pins.iter().any(|pin| pin.row == index);
        if keep {
            self.flush_deferred();
            self.take_metadata(row);
            let target = self.rows.len() - 1;
            for (pin, moved) in self.pins.iter().zip(&mut self.moved) {
                if moved.is_none() && pin.row == index {
                    *moved = Some(Pin { row: target, x: pin.x.min(self.columns - 1) });
                }
            }
        }
        self.deferred += 1;
    }

    fn finish(self) -> (Vec<Row>, Vec<Pin>) {
        let last = Pin { row: self.rows.len() - 1, x: 0 };
        (self.rows, self.moved.into_iter().map(|pin| pin.unwrap_or(last)).collect())
    }
}

/// The column and pending wrap of a cursor at column `x`, or just past it
/// when `after`.
fn place(x: usize, after: bool, columns: usize) -> (usize, bool) {
    let pending_wrap = after && x + 1 >= columns;
    (if after && !pending_wrap { x + 1 } else { x.min(columns - 1) }, pending_wrap)
}
