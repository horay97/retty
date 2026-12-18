use std::collections::HashMap;
use std::sync::Arc;

use bitflags::bitflags;
use retty_terminal::{
    Cell, Color, ColorSlot, Colors, Content, ExtraId, Flags, Modes, Placement, RowRef, SearchMatch, Terminal, Underline,
};

use retty_terminal::Rgb;

/// What a cell shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Text {
    #[default]
    None,
    Char(char),
    /// A character drawn as the run of text around it shapes it.
    Shaped(ShapedCell),
    Cluster(Arc<str>),
}

/// A cell of a shaped run, shared by every cell that draws the same, so
/// that it compares and hashes by identity.
#[derive(Debug, Clone)]
pub struct ShapedCell(pub(crate) Arc<retty_font::Shaped>);

impl std::ops::Deref for ShapedCell {
    type Target = retty_font::Shaped;

    fn deref(&self) -> &retty_font::Shaped {
        &self.0
    }
}

impl PartialEq for ShapedCell {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ShapedCell {}

impl std::hash::Hash for ShapedCell {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

bitflags! {
    /// Text attributes, at the bit positions of the cell flags they come from.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct Style: u8 {
        const BOLD = Flags::BOLD.bits() as u8;
        /// Drawn at half strength: `fg` is already mixed with `bg`, and
        /// color glyphs take half opacity.
        const FAINT = Flags::FAINT.bits() as u8;
        const ITALIC = Flags::ITALIC.bits() as u8;
        const STRIKE = Flags::STRIKE.bits() as u8;
        const OVERLINE = Flags::OVERLINE.bits() as u8;
    }
}

/// A cell as it is drawn, with its colors resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameCell {
    pub text: Text,
    pub fg: Rgb,
    pub bg: Rgb,
    pub style: Style,
    /// Columns the text covers: 2 for a wide character, 0 for its second half.
    pub width: u8,
    pub underline: Underline,
    pub underline_color: Rgb,
}

/// The cells the cursor covers on a row of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub x: usize,
    pub y: usize,
    pub width: usize,
}

/// An image on the viewport.
#[derive(Debug, Clone)]
pub struct FrameImage {
    pub placement: Placement,
    /// The viewport row of its top-left cell, negative above the viewport.
    pub line: i64,
}

/// The display settings and state a frame is built with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    /// Whether bold and italic text use bold and italic faces.
    pub bold: bool,
    pub italic: bool,
    /// The phase of blinking text (SGR 5 and 6).
    pub blink_visible: bool,
    /// Whether the cursor is drawn now: focus and cursor blink phase.
    pub cursor_visible: bool,
    /// Keeps the frame as it is, while synchronized output holds it.
    pub frozen: bool,
    /// The current search match, highlighted like a selection.
    pub search: Option<SearchMatch>,
}

impl Default for View {
    fn default() -> Self {
        Self { bold: true, italic: true, blink_visible: true, cursor_visible: true, frozen: false, search: None }
    }
}

/// The viewport of a terminal, resolved to colors and text and rebuilt a
/// row at a time: only rows whose content, highlights or blink phase
/// changed since the last update are rebuilt and marked dirty.
#[derive(Debug, Default)]
pub struct Frame {
    lines: usize,
    columns: usize,
    cells: Vec<FrameCell>,
    dirty: Vec<bool>,
    cursor: Option<Cursor>,
    background: Rgb,
    images: Vec<FrameImage>,
    rows: Vec<RowState>,
    stamps: Vec<u64>,
    colors: u64,
    reverse: bool,
    faces: (bool, bool),
    blink_visible: bool,
    ligatures: bool,
    /// The cursor ligatures broke at in the rows last built.
    breaks: Option<Cursor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Screen(u64),
    History { row: u64, generation: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowKey {
    source: Source,
    selection: Option<(usize, usize)>,
    search: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy)]
struct RowState {
    key: RowKey,
    blinks: bool,
}

impl Frame {
    pub fn lines(&self) -> usize {
        self.lines
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn cells(&self) -> &[FrameCell] {
        &self.cells
    }

    pub fn row(&self, y: usize) -> &[FrameCell] {
        &self.cells[y * self.columns..(y + 1) * self.columns]
    }

    /// The rows the last update rebuilt.
    pub fn dirty(&self) -> &[bool] {
        &self.dirty
    }

    /// Whether a row shown holds blinking text.
    pub fn blinks(&self) -> bool {
        self.rows.iter().any(|row| row.blinks)
    }

    pub fn cursor(&self) -> Option<Cursor> {
        self.cursor
    }

    /// The background of a cell with default colors.
    pub fn background(&self) -> Rgb {
        self.background
    }

    /// The images on the viewport's rows, lowest first.
    pub fn images(&self) -> &[FrameImage] {
        &self.images
    }

    /// Brings the frame up to date as a status bar, its text shaped and
    /// drawn as labels.
    pub fn update_labels(&mut self, terminal: &mut Terminal, glyphs: &mut crate::Glyphs) {
        self.build(terminal, &View::default(), false);
        for (row, &dirty) in self.cells.chunks_mut(self.columns).zip(&self.dirty) {
            if dirty {
                glyphs.shape_row(row, None, true);
            }
        }
    }

    /// Brings the frame up to date with `terminal`'s viewport, its text
    /// shaped in runs so that a font's ligatures join cells, apart at the
    /// cursor.
    pub fn update_ligatures(&mut self, terminal: &mut Terminal, view: &View, glyphs: &mut crate::Glyphs) {
        let cursor = self.build(terminal, view, true);
        for (y, (row, &dirty)) in self.cells.chunks_mut(self.columns).zip(&self.dirty).enumerate() {
            if dirty {
                glyphs.shape_row(row, cursor.filter(|cursor| cursor.y == y).map(|cursor| cursor.x), false);
            }
        }
    }

    /// Brings the frame up to date with `terminal`'s viewport.
    pub fn update(&mut self, terminal: &mut Terminal, view: &View) {
        self.build(terminal, view, false);
    }

    /// Rebuilds the rows that changed, and returns where ligatures break
    /// for the cursor when `ligatures`.
    fn build(&mut self, terminal: &mut Terminal, view: &View, ligatures: bool) -> Option<Cursor> {
        let (lines, columns) = (terminal.lines(), terminal.columns());
        let resized = (lines, columns) != (self.lines, self.columns);
        self.dirty.clear();
        self.dirty.resize(lines, false);
        let breaks = ligatures.then(|| placed_cursor(terminal)).flatten();
        if view.frozen && !resized {
            return breaks;
        }
        let last = std::mem::replace(&mut self.breaks, breaks);
        let moved = if breaks == last { [None; 2] } else { [breaks, last].map(|cursor| cursor.map(|cursor| cursor.y)) };
        let reverse = terminal.modes().contains(Modes::REVERSE_VIDEO);
        let faces = (view.bold, view.italic);
        let full = resized
            || self.colors != terminal.colors().generation()
            || self.reverse != reverse
            || self.faces != faces
            || self.ligatures != ligatures;
        let blink_flipped = self.blink_visible != view.blink_visible;
        (self.lines, self.columns) = (lines, columns);
        self.colors = terminal.colors().generation();
        self.reverse = reverse;
        self.faces = faces;
        self.blink_visible = view.blink_visible;
        self.ligatures = ligatures;
        if resized {
            self.cells.clear();
            self.cells.resize(lines * columns, FrameCell::default());
            self.rows.clear();
        }

        terminal.stamp_rows(&mut self.stamps);
        let top = terminal.viewport_top();
        let screen = terminal.screen();
        let (screen_top, generation) = (screen.top(), screen.grid.history_generation());
        let mut builder = RowBuilder {
            terminal,
            colors: terminal.colors(),
            view,
            reverse,
            styles: styles(view),
            clusters: HashMap::new(),
            last: None,
        };
        self.background = builder.colors(&Cell::BLANK).1;
        for y in 0..lines {
            let row = top + y as u64;
            let source = match row.checked_sub(screen_top) {
                Some(index) => Source::Screen(self.stamps[index as usize]),
                None => Source::History { row, generation },
            };
            let key = RowKey {
                source,
                selection: terminal.selection().and_then(|selection| selection.columns_in(row, columns)),
                search: view.search.and_then(|found| match_columns(found, row, columns)),
            };
            if !full
                && let Some(state) = self.rows.get(y)
                && state.key == key
                && !(blink_flipped && state.blinks)
                && !moved.contains(&Some(y))
            {
                continue;
            }
            let cells = &mut self.cells[y * columns..(y + 1) * columns];
            let blinks = builder.build(terminal.display_row(y), key, cells);
            let state = RowState { key, blinks };
            match self.rows.get_mut(y) {
                Some(slot) => *slot = state,
                None => self.rows.push(state),
            }
            self.dirty[y] = true;
        }
        self.cursor = cursor(terminal, view);
        let top = terminal.viewport_top();
        self.images.clear();
        self.images.extend(terminal.screen().placements().iter().filter_map(|placement| {
            let line = placement.row - i64::try_from(top).unwrap_or(i64::MAX);
            let rows = i64::try_from(placement.rows.max(1)).unwrap_or(i64::MAX);
            (line + rows > 0 && line < lines as i64).then(|| FrameImage { placement: placement.clone(), line })
        }));
        breaks
    }
}

fn cursor(terminal: &Terminal, view: &View) -> Option<Cursor> {
    view.cursor_visible.then(|| placed_cursor(terminal)).flatten()
}

/// The cells the cursor covers when the terminal shows it, whether or not
/// it is drawn now.
fn placed_cursor(terminal: &Terminal) -> Option<Cursor> {
    if !terminal.modes().contains(Modes::CURSOR_VISIBLE) || !terminal.is_viewport_at_bottom() {
        return None;
    }
    let screen = terminal.screen();
    let (mut x, y) = (screen.cursor.x.min(terminal.columns() - 1), screen.cursor.y);
    let row = screen.grid.row(y);
    if x > 0 && row.cell(x).is_spacer() {
        x -= 1;
    }
    let width = if row.cell(x).is_wide() && x + 1 < terminal.columns() { 2 } else { 1 };
    Some(Cursor { x, y, width })
}

/// The columns of `row` that `found` covers, inclusive.
fn match_columns(found: SearchMatch, row: u64, columns: usize) -> Option<(usize, usize)> {
    if row < found.start.row || row > found.end.row {
        return None;
    }
    let first = if row == found.start.row { found.start.column } else { 0 };
    let last = if row == found.end.row { found.end.column } else { columns - 1 };
    (first <= last && first < columns).then_some((first, last.min(columns - 1)))
}

struct RowBuilder<'a> {
    terminal: &'a Terminal,
    colors: &'a Colors,
    view: &'a View,
    reverse: bool,
    /// The styles drawn: bold and italic only when their faces are on.
    styles: Style,
    clusters: HashMap<Content, Arc<str>>,
    /// The attributes of the last cell resolved, and its fg, bg and
    /// underline color.
    last: Option<(Attributes, [Rgb; 3])>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Attributes {
    fg: Color,
    bg: Color,
    flags: Flags,
    extra: ExtraId,
}

const COLOR_FLAGS: Flags = Flags::BOLD.union(Flags::FAINT).union(Flags::INVERSE);

impl RowBuilder<'_> {
    /// Fills `out` from `row`; returns whether the row has blinking text.
    fn build(&mut self, row: RowRef<'_>, key: RowKey, out: &mut [FrameCell]) -> bool {
        let mut blinks = false;
        let stored = row.cells();
        for (x, out) in out.iter_mut().enumerate() {
            let cell = stored.get(x).copied().unwrap_or(Cell::BLANK);
            let selected = key.selection.is_some_and(|(first, last)| (first..=last).contains(&x));
            let matched = key.search.is_some_and(|(first, last)| (first..=last).contains(&x));
            blinks |= cell.flags.contains(Flags::BLINK);
            *out = self.cell(&cell, selected, matched);
        }
        blinks
    }

    fn cell(&mut self, cell: &Cell, selected: bool, matched: bool) -> FrameCell {
        let flags = cell.flags;
        let [mut fg, mut bg, underline_color] = self.resolved(cell);
        if selected != matched {
            let selection = |slot| if selected { self.colors.get(slot) } else { None };
            (fg, bg) = (
                selection(ColorSlot::SelectionForeground).unwrap_or(bg),
                selection(ColorSlot::SelectionBackground).unwrap_or(fg),
            );
        }
        let width = if cell.is_spacer() {
            0
        } else if cell.is_wide() {
            2
        } else {
            1
        };
        let mut out = FrameCell { fg, bg, width, underline_color, ..FrameCell::default() };
        let hidden = flags.contains(Flags::INVISIBLE) || (flags.contains(Flags::BLINK) && !self.view.blink_visible);
        if cell.is_spacer() || hidden {
            return out;
        }
        out.text = self.text(cell.content);
        out.underline = flags.underline();
        out.style = Style::from_bits_truncate(flags.bits() as u8) & self.styles;
        out
    }

    fn resolved(&mut self, cell: &Cell) -> [Rgb; 3] {
        let attributes = Attributes { fg: cell.fg, bg: cell.bg, flags: cell.flags & COLOR_FLAGS, extra: cell.extra };
        if let Some((last, colors)) = self.last
            && last == attributes
        {
            return colors;
        }
        let faint = cell.flags.contains(Flags::FAINT);
        let (mut fg, bg) = self.colors(cell);
        if faint {
            fg = mix(fg, bg);
        }
        let underline = match self.terminal.extra(cell).and_then(|extra| extra.underline_color) {
            Some(color) if faint => mix(self.resolve(color, ColorSlot::Foreground), bg),
            Some(color) => self.resolve(color, ColorSlot::Foreground),
            None => fg,
        };
        let colors = [fg, bg, underline];
        self.last = Some((attributes, colors));
        colors
    }

    /// The foreground and background of `cell`. Bold text takes the bold
    /// color (OSC 5;0) over the default foreground, and the bright version
    /// of the first eight named colors.
    fn colors(&self, cell: &Cell) -> (Rgb, Rgb) {
        let bold = cell.flags.contains(Flags::BOLD);
        let fg = match cell.fg {
            Color::Default if bold => self
                .colors
                .get(ColorSlot::Special(0))
                .unwrap_or_else(|| self.resolve(Color::Default, ColorSlot::Foreground)),
            Color::Named(index) if bold && index < 8 => self.resolve(Color::Named(index + 8), ColorSlot::Foreground),
            color => self.resolve(color, ColorSlot::Foreground),
        };
        let bg = self.resolve(cell.bg, ColorSlot::Background);
        if cell.flags.contains(Flags::INVERSE) == self.reverse { (fg, bg) } else { (bg, fg) }
    }

    fn resolve(&self, color: Color, default: ColorSlot) -> Rgb {
        let slot = match color {
            Color::Default => default,
            Color::Named(index) | Color::Indexed(index) => ColorSlot::Indexed(index),
            Color::Rgb(r, g, b) => return Rgb::new(r, g, b),
        };
        self.colors.get(slot).unwrap_or_default()
    }

    fn text(&mut self, content: Content) -> Text {
        match content.as_char() {
            Some(' ') => Text::None,
            Some(c) => Text::Char(c),
            None => {
                let terminal = self.terminal;
                match self.clusters.get(&content) {
                    Some(text) => Text::Cluster(Arc::clone(text)),
                    None => terminal.cluster(content).map_or(Text::None, |text| {
                        let text: Arc<str> = text.into();
                        self.clusters.insert(content, Arc::clone(&text));
                        Text::Cluster(text)
                    }),
                }
            }
        }
    }
}

fn styles(view: &View) -> Style {
    let mut styles = Style::all();
    styles.set(Style::BOLD, view.bold);
    styles.set(Style::ITALIC, view.italic);
    styles
}

fn mix(a: Rgb, b: Rgb) -> Rgb {
    let half = u8::midpoint;
    Rgb::new(half(a.r, b.r), half(a.g, b.g), half(a.b, b.b))
}
