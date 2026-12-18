use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::cell::{Cell, Color, Content, ExtraId, Flags};
use crate::grid::{Row, RowFlags};
use crate::intern::{Extra, Hyperlink};
use crate::prompt::{Point, Prompts, Repl};
use crate::terminal::Terminal;

const MAGIC: &[u8; 4] = b"RTSB";
const VERSION: u8 = 1;
const MAX_COLUMNS: usize = 1 << 16;
const RECENT_STYLES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    NotASnapshot,
    UnsupportedVersion(u8),
    Corrupt,
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotASnapshot => f.write_str("not a terminal snapshot"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported terminal snapshot version {version}"),
            Self::Corrupt => f.write_str("corrupt terminal snapshot"),
        }
    }
}

impl std::error::Error for SnapshotError {}

#[derive(Serialize, Deserialize)]
struct Saved {
    columns: u32,
    styles: Vec<Style>,
    rows: Vec<SavedRow>,
}

#[derive(Serialize, Deserialize)]
struct Style {
    fg: Color,
    bg: Color,
    flags: u16,
    underline_color: Option<Color>,
    link: Option<Link>,
}

#[derive(Serialize, Deserialize)]
struct Link {
    uri: String,
    id: Option<String>,
}

/// One row: the text of its cells, runs of cells sharing a style, and the
/// cells holding more than one scalar value with their length.
#[derive(Serialize, Deserialize, Default)]
struct SavedRow {
    flags: u8,
    text: String,
    runs: Vec<(u32, u32)>,
    clusters: Vec<(u32, u32)>,
}

impl Terminal {
    /// Saves the primary screen and its scrollback, at most `max_rows` rows.
    /// At a shell prompt the rows end where the prompt starts, so the shell
    /// draws a new one after a restore; otherwise they end with the last
    /// written row below the cursor, or the row above the cursor unless a
    /// command is writing output on it.
    #[allow(clippy::missing_panics_doc)]
    pub fn snapshot(&self, max_rows: usize) -> Vec<u8> {
        let grid = &self.screens[0].grid;
        let (end, partial) = self.snapshot_end();
        let start = end.saturating_sub(max_rows);
        let mut styles = Vec::new();
        let mut style_ids = HashMap::new();
        let mut rows = Vec::with_capacity(end - start);
        let mut recent = Vec::with_capacity(RECENT_STYLES);
        for index in start..end {
            let line = grid.line(index);
            let mut flags = line.flags;
            let mut len = line.len();
            if index + 1 == end {
                flags.remove(RowFlags::WRAPPED);
                if let Some(columns) = partial {
                    len = len.min(columns);
                    if len > 0 && line.cell(len - 1).is_wide() {
                        len -= 1;
                    }
                    flags.remove(RowFlags::PROMPT_START | RowFlags::INPUT_START);
                }
                if len > 0 && line.cell(len - 1).flags.contains(Flags::SPACER_HEAD) {
                    len -= 1;
                }
            }
            if !flags.contains(RowFlags::WRAPPED) {
                let cells = &line.cells()[..len.min(line.cells().len())];
                len =
                    cells.iter().rposition(|cell| cell.is_written() || cell.bg != Color::Default).map_or(0, |x| x + 1);
            }
            let mut row = SavedRow { flags: flags.bits(), text: String::with_capacity(len), ..SavedRow::default() };
            let stored = len.min(line.cells().len());
            let spacer_head = (len > stored).then(|| line.cell(stored));
            for (x, cell) in line.cells()[..stored].iter().copied().chain(spacer_head).enumerate() {
                let key = (cell.fg, cell.bg, cell.flags, cell.extra);
                let style = if let Some(&(_, id)) = recent.iter().find(|(previous, _)| *previous == key) {
                    id
                } else {
                    let id = *style_ids.entry(key).or_insert_with(|| {
                        styles.push(self.saved_style(&cell));
                        (styles.len() - 1) as u32
                    });
                    if recent.len() == RECENT_STYLES {
                        recent.remove(0);
                    }
                    recent.push((key, id));
                    id
                };
                match row.runs.last_mut() {
                    Some((last, count)) if *last == style => *count += 1,
                    _ => row.runs.push((style, 1)),
                }
                if let Some(c) = cell.content.as_char() {
                    row.text.push(c);
                } else {
                    let cluster = self.cluster(cell.content).unwrap_or("\u{fffd}");
                    row.clusters.push((x as u32, cluster.chars().count() as u32));
                    row.text.push_str(cluster);
                }
            }
            rows.push(row);
        }
        let saved = Saved { columns: grid.columns() as u32, styles, rows };
        let mut bytes = MAGIC.to_vec();
        bytes.push(VERSION);
        postcard::to_extend(&saved, bytes).expect("a Vec grows as needed")
    }

    /// Replaces the primary screen and its scrollback with a snapshot and
    /// puts the cursor at the start of the row after it. The rows rewrap
    /// when the screen is narrower or wider than when they were saved.
    ///
    /// # Errors
    /// When `bytes` is not a snapshot this version reads; the screen is then
    /// left as it was.
    pub fn restore(&mut self, bytes: &[u8]) -> Result<(), SnapshotError> {
        let body = bytes.strip_prefix(MAGIC.as_slice()).ok_or(SnapshotError::NotASnapshot)?;
        let (&version, body) = body.split_first().ok_or(SnapshotError::NotASnapshot)?;
        if version != VERSION {
            return Err(SnapshotError::UnsupportedVersion(version));
        }
        let saved: Saved = postcard::from_bytes(body).map_err(|_| SnapshotError::Corrupt)?;
        let columns = saved.columns as usize;
        if !(1..=MAX_COLUMNS).contains(&columns) {
            return Err(SnapshotError::Corrupt);
        }
        for style in &saved.styles {
            let flags = Flags::from_bits_retain(style.flags);
            if flags.intersects(Flags::WIDE | Flags::SPACER)
                && (!flags.contains(Flags::WRITTEN)
                    || flags.contains(Flags::WIDE | Flags::SPACER)
                    || flags.contains(Flags::SPACER_HEAD))
            {
                return Err(SnapshotError::Corrupt);
            }
        }
        let styles: Vec<Cell> = saved.styles.iter().map(|style| self.restored_style(style)).collect();
        let mut rows =
            saved.rows.iter().map(|row| self.restored_row(row, &styles, columns)).collect::<Result<Vec<_>, _>>()?;
        if let Some(last) = rows.last_mut() {
            last.flags.remove(RowFlags::WRAPPED);
        }
        let (lines, current) = (self.lines(), self.columns());
        let on_screen = rows.len().min(lines - 1);
        let limit = self.screens[0].grid.max_history();
        if columns != current {
            self.screens[0].grid.set_max_history(limit.max(rows.len()));
            self.resize_screens(lines, columns, true);
        }
        let screen = &mut self.screens[0];
        screen.selection = None;
        screen.viewport = None;
        screen.prompts = Prompts::default();
        screen.grid.clear_history();
        screen.grid.take_tail(0);
        rows.resize_with(rows.len() + lines - on_screen, Row::default);
        screen.grid.put_tail(rows, lines, columns);
        screen.cursor.x = 0;
        screen.cursor.y = on_screen;
        screen.cursor.pending_wrap = false;
        if columns != current {
            self.resize_screens(lines, current, true);
            self.screens[0].grid.set_max_history(limit);
        }
        Ok(())
    }

    /// The end of the saved rows as a grid index, and the columns kept of
    /// the last one when a marked prompt starts within it. Input marked
    /// without a prompt drops its whole row.
    fn snapshot_end(&self) -> (usize, Option<usize>) {
        let screen = &self.screens[0];
        let grid = &screen.grid;
        let prompts = &screen.prompts;
        if prompts.at_prompt() {
            let start = prompts.prompt.unwrap_or(Point::new(prompts.start.row, 0));
            let Some(index) = start.row.checked_sub(grid.trimmed()) else { return (0, None) };
            let index = (index as usize).min(grid.total());
            return if start.column > 0 { (index + 1, Some(start.column)) } else { (index, None) };
        }
        let cursor = grid.history() + screen.cursor.y;
        let has_content =
            |index: usize| grid.line(index).cells().iter().any(|cell| !cell.is_blank() || cell.bg != Color::Default);
        if let Some(index) = (cursor + 1..grid.total()).rev().find(|&index| has_content(index)) {
            return (index + 1, None);
        }
        if prompts.mode == Repl::Output && has_content(cursor) { (cursor + 1, None) } else { (cursor, None) }
    }

    fn saved_style(&self, cell: &Cell) -> Style {
        let extra = self.extra(cell);
        Style {
            fg: cell.fg,
            bg: cell.bg,
            flags: cell.flags.bits(),
            underline_color: extra.and_then(|extra| extra.underline_color),
            link: extra
                .and_then(|extra| extra.link.as_ref())
                .map(|link| Link { uri: link.uri.to_string(), id: link.id.as_deref().map(str::to_owned) }),
        }
    }

    /// A blank cell with the saved style.
    fn restored_style(&mut self, style: &Style) -> Cell {
        let extra = Extra {
            underline_color: style.underline_color,
            link: style
                .link
                .as_ref()
                .map(|link| Hyperlink { uri: link.uri.as_str().into(), id: link.id.as_deref().map(Into::into) }),
        };
        let extra = if extra == Extra::default() {
            ExtraId::NONE
        } else {
            self.extras.intern(extra).map_or(ExtraId::NONE, |id| ExtraId(id as u16 + 1))
        };
        Cell { content: Content::BLANK, fg: style.fg, bg: style.bg, flags: Flags::from_bits_retain(style.flags), extra }
    }

    fn restored_row(&mut self, row: &SavedRow, styles: &[Cell], columns: usize) -> Result<Row, SnapshotError> {
        let mut text = row.text.chars();
        let mut clusters = row.clusters.iter().peekable();
        let mut cells = Vec::new();
        for &(style, count) in &row.runs {
            let template = *styles.get(style as usize).ok_or(SnapshotError::Corrupt)?;
            for _ in 0..count {
                if cells.len() == columns {
                    return Err(SnapshotError::Corrupt);
                }
                let content = match clusters.next_if(|&&(x, _)| x as usize == cells.len()) {
                    Some(&(_, len)) => {
                        let cluster: String = text.by_ref().take(len as usize).collect();
                        if len == 0 || cluster.chars().count() != len as usize {
                            return Err(SnapshotError::Corrupt);
                        }
                        self.graphemes.intern(cluster.into()).map_or(Content::char('\u{fffd}'), Content::grapheme)
                    }
                    None => Content::char(text.next().ok_or(SnapshotError::Corrupt)?),
                };
                cells.push(Cell { content, ..template });
            }
        }
        let wide_pairs = cells.iter().enumerate().all(|(x, cell)| {
            if cell.is_spacer() {
                x > 0 && cells[x - 1].is_wide() && !cells[x - 1].is_spacer()
            } else {
                !cell.is_wide() || cells.get(x + 1).is_some_and(Cell::is_spacer)
            }
        });
        if text.next().is_some() || clusters.next().is_some() || !wide_pairs {
            return Err(SnapshotError::Corrupt);
        }
        Ok(Row::from_cells(cells, RowFlags::from_bits_truncate(row.flags)))
    }
}
