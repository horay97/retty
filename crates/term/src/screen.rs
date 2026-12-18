use std::sync::Arc;

use crate::cell::{Cell, Color, Content, ExtraId, Flags};
use crate::charset::Charsets;
use crate::graphics::{Placement, Placements};
use crate::grid::{Grid, Row, RowFlags};
use crate::intern::{Extra, Hyperlink, Interner};
use crate::prompt::Prompts;
use crate::selection::Selection;

/// The attributes newly written cells get.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pen {
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
    pub underline_color: Option<Color>,
    pub link: Option<Hyperlink>,
    pub(crate) extra: ExtraId,
}

impl Pen {
    pub(crate) fn cell(&self, content: Content) -> Cell {
        Cell { content, fg: self.fg, bg: self.bg, flags: self.flags | Flags::WRITTEN, extra: self.extra }
    }

    pub(crate) fn erased(&self) -> Cell {
        Cell::erased(self.bg)
    }

    pub(crate) fn extra(&self) -> Extra {
        Extra { underline_color: self.underline_color, link: self.link.clone() }
    }

    /// Re-interns the underline color and link after either changed.
    pub(crate) fn update_extra(&mut self, extras: &mut Interner<Extra>) {
        let extra = self.extra();
        self.extra = if extra == Extra::default() {
            ExtraId::NONE
        } else {
            extras.intern(extra).map_or(ExtraId::NONE, |id| ExtraId(id as u16 + 1))
        };
    }

    pub(crate) fn reset_style(&mut self, extras: &mut Interner<Extra>) {
        let protected = self.flags & Flags::PROTECTED;
        let link = self.link.take();
        *self = Self { flags: protected, link, ..Self::default() };
        self.update_extra(extras);
    }
}

#[derive(Debug, Clone, Default)]
pub struct Cursor {
    pub x: usize,
    pub y: usize,
    /// The last column was written; the next printable character wraps first.
    pub pending_wrap: bool,
    pub pen: Pen,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SavedCursor {
    pub x: usize,
    pub y: usize,
    pub pending_wrap: bool,
    pub pen: Pen,
    pub origin: bool,
    pub charsets: Charsets,
}

/// Which erase operations spare protected cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protection {
    #[default]
    Off,
    /// SPA/EPA: every erase spares protected cells.
    Iso,
    /// DECSCA: only selective erases spare them.
    Dec,
}

/// One of the two screen buffers with the state that belongs to it.
#[derive(Debug, Clone)]
pub struct Screen {
    pub grid: Grid,
    pub cursor: Cursor,
    pub(crate) saved: Option<SavedCursor>,
    pub(crate) charsets: Charsets,
    pub(crate) protection: Protection,
    pub(crate) prompts: Prompts,
    pub(crate) keyboard_flags: Vec<u8>,
    pub(crate) pointer_shapes: Vec<Arc<str>>,
    pub(crate) selection: Option<Selection>,
    pub(crate) placements: Placements,
    /// The absolute row at the top of a scrolled-back viewport.
    pub(crate) viewport: Option<u64>,
}

impl Screen {
    pub(crate) fn new(lines: usize, columns: usize, max_history: usize) -> Self {
        Self {
            grid: Grid::new(lines, columns, max_history),
            cursor: Cursor::default(),
            saved: None,
            charsets: Charsets::default(),
            protection: Protection::Off,
            prompts: Prompts::default(),
            keyboard_flags: vec![0],
            pointer_shapes: Vec::new(),
            selection: None,
            placements: Placements::default(),
            viewport: None,
        }
    }

    /// Images on this screen, lowest first.
    pub fn placements(&self) -> &[Placement] {
        self.placements.all()
    }

    /// The absolute index of the first screen row.
    pub fn top(&self) -> u64 {
        self.grid.trimmed() + self.grid.history() as u64
    }

    pub(crate) fn row(&self) -> &Row {
        self.grid.row(self.cursor.y)
    }

    pub(crate) fn row_mut(&mut self) -> &mut Row {
        self.grid.row_mut(self.cursor.y)
    }

    /// Columns available on screen row `y`: half for double-width rows.
    pub fn line_columns(&self, y: usize) -> usize {
        let columns = self.grid.columns();
        if self.grid.row(y).flags.intersects(RowFlags::DOUBLE) { (columns / 2).max(1) } else { columns }
    }

    /// Writes `cell` at column `x` of the cursor row, blanking the other half
    /// of any wide character it overwrites.
    pub(crate) fn write(&mut self, x: usize, cell: Cell) {
        let y = self.cursor.y;
        let columns = self.grid.columns();
        let old = self.grid.row(y).cell(x);
        let other = if old.is_wide() && !cell.is_wide() {
            (x + 1 < columns).then_some(x + 1)
        } else if old.is_spacer() && !cell.is_spacer() {
            x.checked_sub(1)
        } else {
            None
        };
        if let Some(other) = other {
            self.clear_half(x, other);
        }
        *self.grid.row_mut(y).cell_mut(x) = cell;
    }

    /// Blanks the half at `other` of a wide character that writing at `x`
    /// on the cursor row breaks.
    fn clear_half(&mut self, x: usize, other: usize) {
        let y = self.cursor.y;
        let columns = self.grid.columns();
        *self.grid.row_mut(y).cell_mut(other) = Cell::BLANK;
        if x <= 1 {
            self.drop_spacer_head_above(y, columns);
        }
    }

    fn drop_spacer_head_above(&mut self, y: usize, columns: usize) {
        if y > 0 && self.grid.row(y - 1).cell(columns - 1).flags.contains(Flags::SPACER_HEAD) {
            self.grid.row_mut(y - 1).cell_mut(columns - 1).flags.remove(Flags::SPACER_HEAD);
        }
    }

    /// Drops the spacer head above the cursor row once the wide character
    /// that wrapped from it is gone.
    pub(crate) fn release_spacer_head(&mut self) {
        let y = self.cursor.y;
        let columns = self.grid.columns();
        if !self.grid.row(y).cell(0).is_wide() {
            self.drop_spacer_head_above(y, columns);
        }
    }

    /// Prepares writing narrow cells over columns `range` of the cursor row.
    pub(crate) fn break_wide_edges(&mut self, range: std::ops::Range<usize>) {
        let spacer = |screen: &Self, x: usize| screen.grid.row(screen.cursor.y).cell(x).is_spacer();
        if range.start > 0 && spacer(self, range.start) {
            self.clear_half(range.start, range.start - 1);
        } else if range.start == 0 && self.grid.row(self.cursor.y).cell(0).is_wide() {
            self.drop_spacer_head_above(self.cursor.y, self.grid.columns());
        }
        if range.end < self.grid.columns() && spacer(self, range.end) {
            self.clear_half(range.end - 1, range.end);
        }
    }

    /// Erases columns `range` of the cursor row with the pen's background.
    pub(crate) fn clear(&mut self, range: std::ops::Range<usize>, protect: bool) {
        let bg = self.cursor.pen.bg;
        let columns = self.grid.columns();
        let row = self.grid.row_mut(self.cursor.y);
        if protect {
            row.erase_unprotected(range, bg);
        } else {
            row.erase(range, columns, bg);
        }
    }

    pub(crate) fn erase_rows(&mut self, rows: std::ops::Range<usize>, protect: bool) {
        if rows == (0..self.grid.lines()) {
            self.prompts.resize = None;
        }
        let bg = self.cursor.pen.bg;
        let columns = self.grid.columns();
        for y in rows {
            let row = self.grid.row_mut(y);
            if protect {
                row.erase_unprotected(0..columns, bg);
                row.flags.remove(RowFlags::WRAPPED);
            } else {
                row.clear();
                if bg != Color::Default {
                    row.fill(0..columns, Cell::erased(bg));
                }
            }
        }
    }

    pub(crate) fn save_cursor(&mut self, origin: bool) {
        self.saved = Some(SavedCursor {
            x: self.cursor.x,
            y: self.cursor.y,
            pending_wrap: self.cursor.pending_wrap,
            pen: self.cursor.pen.clone(),
            origin,
            charsets: self.charsets,
        });
    }

    /// Restores the saved cursor and returns its origin mode.
    pub(crate) fn restore_cursor(&mut self, extras: &mut Interner<Extra>) -> bool {
        let saved = self.saved.clone().unwrap_or_default();
        let link = self.cursor.pen.link.take();
        self.cursor.pen = Pen { link, ..saved.pen };
        self.cursor.pen.update_extra(extras);
        self.charsets = saved.charsets;
        self.cursor.y = saved.y.min(self.grid.lines() - 1);
        self.cursor.x = saved.x.min(self.line_columns(self.cursor.y) - 1);
        self.cursor.pending_wrap = saved.pending_wrap;
        saved.origin
    }
}
