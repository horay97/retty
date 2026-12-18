use std::collections::HashMap;

use retty_vt::Parser;

use crate::cell::{Cell, Content, Flags};
use crate::colors::{ColorStack, Colors};
use crate::event::Event;
use crate::grid::{Row, RowFlags};
use crate::intern::{Extra, Interner};
use crate::modes::{Modes, Mouse};
use crate::prompt::{Point, Repl};
use crate::report::Checksum;
use crate::resize::PromptRedraw;
use crate::screen::{Protection, Screen};
use crate::unicode::{self, WidthEffect};

const MAX_GRAPHEMES: usize = 1 << 20;
const MAX_EXTRAS: usize = u16::MAX as usize;
const MAX_CLUSTER: usize = 64;

/// The scrolling region. Rows `top..=bottom`, columns `left..=right`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Margins {
    pub top: usize,
    pub bottom: usize,
    pub left: usize,
    pub right: usize,
}

impl Margins {
    fn full(lines: usize, columns: usize) -> Self {
        Self { top: 0, bottom: lines - 1, left: 0, right: columns - 1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

/// DECSCUSR state; `None` defers to the user's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CursorStyle {
    pub shape: Option<CursorShape>,
    pub blink: Option<bool>,
}

/// How a click on the prompt line moves the shell's cursor (OSC 133 options).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PromptClick {
    #[default]
    None,
    /// `click_events=1`: an SGR mouse report with the screen position.
    Absolute,
    /// `click_events=2`: an SGR mouse report relative to the prompt.
    Relative,
    /// `cl=line` and similar: arrow keys.
    Line,
}

/// A terminal: two screens, the parser feeding them and everything the
/// program can set through control sequences. It does no I/O; replies and
/// requests queue up until the owner takes them.
#[derive(Debug, Clone)]
pub struct Terminal {
    pub(crate) parser: Parser,
    pub(crate) screens: [Screen; 2],
    pub(crate) alternate: bool,
    pub(crate) modes: Modes,
    pub(crate) mouse: Mouse,
    pub(crate) saved_modes: HashMap<u16, bool>,
    pub(crate) margins: Margins,
    pub(crate) tabs: Vec<bool>,
    pub(crate) graphemes: Interner<Box<str>>,
    pub(crate) extras: Interner<Extra>,
    pub(crate) colors: Colors,
    pub(crate) color_stack: ColorStack,
    pub(crate) working_directory: Option<String>,
    pub(crate) cursor_style: CursorStyle,
    pub(crate) title: String,
    pub(crate) title_stack: Vec<String>,
    pub(crate) last_printed: Option<char>,
    pub(crate) checksum: Checksum,
    pub(crate) default_checksum: Checksum,
    pub(crate) modify_other_keys: u8,
    pub(crate) prompt_input_to_eol: bool,
    pub(crate) prompt_redraw: PromptRedraw,
    pub(crate) prompt_click: PromptClick,
    pub(crate) dark_theme: bool,
    pub(crate) visible: bool,
    pub(crate) cell_pixels: (u32, u32),
    pub(crate) pixel_scale: f64,
    pub(crate) graphics: crate::graphics::Graphics,
    pub(crate) version: String,
    pub(crate) strings: crate::dispatch::Strings,
    pub(crate) notifications: crate::osc::Notifications,
    pub(crate) synchronized: bool,
    pub(crate) events: Vec<Event>,
    /// The last row stamp handed out.
    stamp: u64,
    pub(crate) replies: Vec<u8>,
}

impl Terminal {
    pub fn new(lines: usize, columns: usize, max_history: usize) -> Self {
        let lines = lines.max(1);
        let columns = columns.max(1);
        let mut terminal = Self {
            parser: Parser::new(),
            screens: [Screen::new(lines, columns, max_history), Screen::new(lines, columns, 0)],
            alternate: false,
            modes: Modes::default(),
            mouse: Mouse::default(),
            saved_modes: HashMap::new(),
            margins: Margins::full(lines, columns),
            tabs: Vec::new(),
            graphemes: Interner::new(MAX_GRAPHEMES),
            extras: Interner::new(MAX_EXTRAS),
            colors: Colors::default(),
            color_stack: ColorStack::default(),
            working_directory: None,
            cursor_style: CursorStyle::default(),
            title: String::new(),
            title_stack: Vec::new(),
            last_printed: None,
            checksum: Checksum::default(),
            default_checksum: Checksum::default(),
            modify_other_keys: 0,
            prompt_input_to_eol: false,
            prompt_redraw: PromptRedraw::All,
            prompt_click: PromptClick::None,
            dark_theme: true,
            visible: true,
            cell_pixels: (0, 0),
            pixel_scale: 1.0,
            graphics: crate::graphics::Graphics::default(),
            version: String::from(env!("CARGO_PKG_VERSION")),
            strings: crate::dispatch::Strings::default(),
            notifications: crate::osc::Notifications::default(),
            synchronized: false,
            events: Vec::new(),
            stamp: 0,
            replies: Vec::new(),
        };
        terminal.reset_tabs();
        terminal
    }

    /// Feeds program output through the parser.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::take(&mut self.parser);
        parser.advance(self, bytes);
        self.parser = parser;
        self.collect_garbage();
        for screen in &mut self.screens {
            let trimmed = screen.grid.trimmed();
            if let Some(selection) = &mut screen.selection {
                if selection.end.row < trimmed {
                    screen.selection = None;
                } else if selection.start.row < trimmed {
                    selection.start = Point::new(trimmed, 0);
                }
            }
        }
    }

    pub fn lines(&self) -> usize {
        self.screen().grid.lines()
    }

    pub fn columns(&self) -> usize {
        self.screen().grid.columns()
    }

    pub fn screen(&self) -> &Screen {
        &self.screens[usize::from(self.alternate)]
    }

    pub(crate) fn screen_mut(&mut self) -> &mut Screen {
        &mut self.screens[usize::from(self.alternate)]
    }

    pub fn primary(&self) -> &Screen {
        &self.screens[0]
    }

    pub fn is_alternate(&self) -> bool {
        self.alternate
    }

    pub fn modes(&self) -> Modes {
        self.modes
    }

    pub fn mouse(&self) -> Mouse {
        self.mouse
    }

    pub fn margins(&self) -> Margins {
        self.margins
    }

    /// Whether synchronized output (mode 2026) is holding frames back.
    pub fn is_synchronized(&self) -> bool {
        self.synchronized
    }

    pub fn colors(&self) -> &Colors {
        &self.colors
    }

    pub fn colors_mut(&mut self) -> &mut Colors {
        &mut self.colors
    }

    pub fn cursor_style(&self) -> CursorStyle {
        self.cursor_style
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn keyboard_flags(&self) -> u8 {
        self.screen().keyboard_flags.last().copied().unwrap_or(0)
    }

    pub fn modify_other_keys(&self) -> u8 {
        self.modify_other_keys
    }

    /// The last working directory a program reported, as a URL.
    pub fn working_directory(&self) -> Option<&str> {
        self.working_directory.as_deref()
    }

    pub fn pointer_shape(&self) -> Option<&str> {
        self.screen().pointer_shapes.last().map(|shape| &**shape)
    }

    /// Text of a grapheme cluster cell, or `None` for a single character.
    pub fn cluster(&self, content: Content) -> Option<&str> {
        content.grapheme_id().and_then(|id| self.graphemes.get(id)).map(|s| &**s)
    }

    /// Appends the text of `content` to `out`.
    pub fn push_content(&self, content: Content, out: &mut String) {
        match content.as_char() {
            Some(c) => out.push(c),
            None => out.push_str(self.cluster(content).unwrap_or("")),
        }
    }

    pub fn extra(&self, cell: &Cell) -> Option<&Extra> {
        if cell.extra.is_none() { None } else { self.extras.get(u32::from(cell.extra.0) - 1) }
    }

    /// Writes a stamp for each row of the current screen to `stamps`. A
    /// row keeps its stamp until it changes, and no two contents share one,
    /// so a renderer redraws only the rows whose stamp differs from the one
    /// it drew at that position. Scrollback rows change in place only when
    /// [`Grid::history_generation`](crate::Grid::history_generation) does.
    pub fn stamp_rows(&mut self, stamps: &mut Vec<u64>) {
        let index = usize::from(self.alternate);
        let screen = &mut self.screens[index];
        screen.grid.stamp_rows(&mut self.stamp, stamps);
        if let Some(prompt) = &mut screen.prompts.resize
            && screen.viewport.is_none()
        {
            for (i, row) in prompt.rows.iter_mut().enumerate() {
                if let Some(stamp) = stamps.get_mut((prompt.start + i as isize) as usize) {
                    *stamp = row.stamp(&mut self.stamp);
                }
            }
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    pub fn has_replies(&self) -> bool {
        !self.replies.is_empty()
    }

    pub fn cell_pixels(&self) -> (u32, u32) {
        self.cell_pixels
    }

    /// The cell size in pixels, which images are measured against.
    pub fn set_cell_pixels(&mut self, width: u32, height: u32) {
        if (width, height) == self.cell_pixels {
            return;
        }
        if width > 0 && height > 0 {
            for screen in &mut self.screens {
                screen.placements.rescale((width, height));
            }
        }
        self.cell_pixels = (width, height);
        if self.modes.contains(Modes::RESIZE_REPORTS) {
            self.report_size_in_band();
        }
    }

    /// Sets the DECRQCRA calculation resets return to, as XTCHECKSUM bits;
    /// xterm's `checksumExtension` resource.
    pub fn set_default_checksum(&mut self, bits: u8) {
        self.default_checksum = Checksum::from_bits_truncate(bits);
        self.checksum = self.default_checksum;
    }

    pub fn set_version(&mut self, version: impl Into<String>) {
        self.version = version.into();
    }

    pub fn set_max_history(&mut self, lines: usize) {
        let primary = &mut self.screens[0];
        primary.grid.set_max_history(lines);
        primary.placements.remove_above(primary.grid.trimmed() as i64);
        if primary.grid.history() == 0 {
            primary.viewport = None;
        }
    }

    pub fn clear_history(&mut self) {
        let primary = &mut self.screens[0];
        primary.grid.clear_history();
        primary.placements.remove_above(primary.grid.trimmed() as i64);
        primary.viewport = None;
        self.events.push(Event::HistoryCleared);
    }

    /// The Clear Buffer action. On the primary screen it drops the selection
    /// and history, then clears the screen at a prompt, or removes the rows
    /// above the cursor while a command runs. Returns whether the shell
    /// should receive a form feed to redraw its prompt.
    pub fn clear_buffer(&mut self) -> bool {
        if self.alternate {
            return false;
        }
        self.clear_selection();
        self.clear_history();
        let lines = self.lines();
        let prompt = self.cursor_at_prompt();
        if prompt {
            let protect = self.protects(false);
            self.erase_rows(0..lines, protect);
            self.screen_mut().cursor.pending_wrap = false;
        } else {
            let y = self.screen().cursor.y;
            if y > 0 {
                self.scroll_region_up(0, lines - 1, y, false);
                self.screen_mut().cursor.y = 0;
            }
        }
        let primary = &mut self.screens[0];
        let top = primary.top() as i64;
        primary.placements.remove_visible(top);
        prompt
    }

    pub(crate) fn cursor_point(&self) -> Point {
        let screen = self.screen();
        Point::new(screen.top() + screen.cursor.y as u64, screen.cursor.x)
    }

    pub(crate) fn reply(&mut self, bytes: impl AsRef<[u8]>) {
        self.replies.extend_from_slice(bytes.as_ref());
    }

    pub(crate) fn reset_tabs(&mut self) {
        let columns = self.columns();
        self.tabs = (0..columns).map(|x| x % 8 == 0 && x != 0).collect();
    }

    fn has_lr_margins(&self) -> bool {
        self.margins.left > 0 || self.margins.right < self.columns() - 1
    }

    fn full_width(&self) -> bool {
        !self.has_lr_margins()
    }

    /// The column after the last one printing may write on the cursor row.
    fn right_limit(&self) -> usize {
        let screen = self.screen();
        let line = screen.line_columns(screen.cursor.y);
        if screen.cursor.x > self.margins.right { line } else { (self.margins.right + 1).min(line) }
    }

    fn left_margin_for_cursor(&self) -> usize {
        if self.screen().cursor.x < self.margins.left { 0 } else { self.margins.left }
    }

    pub(crate) fn print_str(&mut self, text: &str) {
        let screen = self.screen();
        if !screen.charsets.is_identity() || self.modes.contains(Modes::INSERT) {
            for c in text.chars() {
                self.print(c);
            }
            return;
        }
        let mut bytes = text.as_bytes();
        while !bytes.is_empty() {
            self.wrap_beyond_row();
            if self.screen().cursor.pending_wrap {
                if self.modes.contains(Modes::WRAP) {
                    self.wrap();
                } else {
                    self.screen_mut().cursor.pending_wrap = false;
                }
            }
            let limit = self.right_limit();
            let screen = &mut self.screens[usize::from(self.alternate)];
            let x = screen.cursor.x;
            let n = bytes.len().min(limit - x);
            let template = screen.cursor.pen.cell(Content::BLANK);
            screen.break_wide_edges(x..x + n);
            let row = screen.grid.row_mut(screen.cursor.y);
            row.ensure(x + n);
            for (cell, &byte) in row.cells_mut()[x..x + n].iter_mut().zip(bytes) {
                *cell = Cell { content: Content::char(char::from(byte)), ..template };
            }
            if x + n == limit {
                screen.cursor.x = limit - 1;
                screen.cursor.pending_wrap = true;
            } else {
                screen.cursor.x = x + n;
            }
            let point = Point::new(screen.top() + screen.cursor.y as u64, x + n);
            screen.prompts.cursor_advanced(point);
            self.last_printed = Some(char::from(bytes[n - 1]));
            bytes = &bytes[n..];
        }
    }

    pub(crate) fn print(&mut self, original: char) {
        self.wrap_beyond_row();
        let c = self.screen_mut().charsets.map(original);
        let mut right_limit = self.right_limit();
        if c > '\u{ff}' && self.modes.contains(Modes::GRAPHEME_CLUSTERS) && self.join_cluster(c, right_limit) {
            return;
        }
        let width = if c <= '\u{ff}' { 1 } else { unicode::char_width(c).unwrap_or(1) };
        if width == 0 {
            if !self.modes.contains(Modes::GRAPHEME_CLUSTERS) {
                self.attach_zero_width(c);
            }
            return;
        }
        self.last_printed = Some(original);
        if self.screen().cursor.pending_wrap {
            if self.modes.contains(Modes::WRAP) {
                self.wrap();
                right_limit = self.margins.right + 1;
            } else {
                self.screen_mut().cursor.pending_wrap = false;
            }
        }
        if self.modes.contains(Modes::INSERT) && self.screen().cursor.x + usize::from(width) < self.columns() {
            self.insert_blanks(usize::from(width));
        }
        let pen_cell = self.screen().cursor.pen.cell(Content::char(c));
        if width == 2 {
            if right_limit.saturating_sub(self.margins.left) > 1 {
                if self.screen().cursor.x == right_limit - 1 {
                    if !self.modes.contains(Modes::WRAP) {
                        return;
                    }
                    let edge = right_limit == self.columns();
                    let screen = self.screen_mut();
                    let x = screen.cursor.x;
                    let head = if edge {
                        screen.row_mut().set_wrapped(true);
                        Cell { flags: Flags::SPACER_HEAD, ..Cell::BLANK }
                    } else {
                        Cell::BLANK
                    };
                    screen.write(x, head);
                    self.wrap();
                    right_limit = self.margins.right + 1;
                }
                let screen = self.screen_mut();
                let x = screen.cursor.x;
                screen.write(x, Cell { flags: pen_cell.flags | Flags::WIDE, ..pen_cell });
                screen.cursor.x += 1;
                screen
                    .write(x + 1, Cell { content: Content::BLANK, flags: pen_cell.flags | Flags::SPACER, ..pen_cell });
            } else {
                let screen = self.screen_mut();
                let x = screen.cursor.x;
                screen.write(x, Cell { content: Content::BLANK, ..pen_cell });
            }
        } else {
            let screen = self.screen_mut();
            let x = screen.cursor.x;
            screen.write(x, pen_cell);
        }
        let screen = self.screen_mut();
        if screen.cursor.x == right_limit - 1 {
            screen.cursor.pending_wrap = true;
        } else {
            screen.cursor.x += 1;
        }
        let point = self.cursor_point();
        let point = Point::new(point.row, point.column + usize::from(self.screen().cursor.pending_wrap));
        self.screen_mut().prompts.cursor_advanced(point);
    }

    /// The cell printing a character at the cursor would combine with.
    fn previous_cell_x(&self, right_limit: usize) -> Option<usize> {
        let screen = self.screen();
        let cursor = &screen.cursor;
        let left = if self.modes.contains(Modes::WRAP) {
            usize::from(!cursor.pending_wrap)
        } else if cursor.x != right_limit - 1 {
            1
        } else {
            usize::from(!screen.row().cell(cursor.x).is_written())
        };
        let mut x = cursor.x.checked_sub(left)?;
        if screen.row().cell(x).is_spacer() {
            x = x.checked_sub(1)?;
        }
        Some(x)
    }

    fn cluster_text(&self, cell: Cell) -> String {
        let mut text = String::new();
        self.push_content(cell.content, &mut text);
        text
    }

    /// Mode 2027: joins `c` to the cluster before the cursor when no
    /// grapheme boundary separates them.
    fn join_cluster(&mut self, c: char, right_limit: usize) -> bool {
        if self.screen().cursor.x == 0 && !self.screen().cursor.pending_wrap {
            return false;
        }
        let Some(px) = self.previous_cell_x(right_limit) else { return false };
        let prev = self.screen().row().cell(px);
        if !prev.is_written() {
            return false;
        }
        let cluster = self.cluster_text(prev);
        if unicode::is_cluster_boundary(&cluster, c) {
            return false;
        }
        let last = cluster.chars().next_back().unwrap_or(' ');
        let mut px = px;
        match unicode::width_effect(last, c) {
            WidthEffect::Ignore => return true,
            WidthEffect::Wide if !prev.is_wide() => match self.widen(px, right_limit) {
                Some(x) => px = x,
                None => return true,
            },
            WidthEffect::Narrow if prev.is_wide() => self.narrow(px, right_limit),
            _ => {}
        }
        if cluster.chars().count() < MAX_CLUSTER {
            self.append_to_cell(px, &cluster, c);
        }
        true
    }

    /// Turns the narrow cell at `px` into a wide one, wrapping it to the
    /// next row when it no longer fits. Returns where it ends up.
    fn widen(&mut self, px: usize, mut right_limit: usize) -> Option<usize> {
        let at_edge = px == right_limit - 1;
        if self.columns() < 2 || (at_edge && !self.modes.contains(Modes::WRAP)) {
            return None;
        }
        let columns = self.columns();
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        screen.cursor.x = px;
        let cell = screen.row().cell(px);
        let x = if at_edge {
            let edge = right_limit == columns;
            if edge {
                screen.row_mut().set_wrapped(true);
            }
            let head = if edge { Cell { flags: Flags::SPACER_HEAD, ..Cell::BLANK } } else { Cell::BLANK };
            screen.write(px, head);
            self.wrap();
            right_limit = self.right_limit();
            self.screen().cursor.x
        } else {
            px
        };
        let screen = self.screen_mut();
        screen.write(x, Cell { flags: cell.flags | Flags::WIDE, ..cell });
        let spacer = Cell { content: Content::BLANK, flags: cell.flags | Flags::SPACER, ..cell };
        screen.write(x + 1, spacer);
        if x + 1 == right_limit - 1 {
            screen.cursor.x = x + 1;
            screen.cursor.pending_wrap = true;
        } else {
            screen.cursor.x = x + 2;
        }
        Some(x)
    }

    fn narrow(&mut self, px: usize, right_limit: usize) {
        let screen = self.screen_mut();
        let row = screen.row_mut();
        row.cell_mut(px).flags.remove(Flags::WIDE);
        if row.cell(px + 1).is_spacer() {
            *row.cell_mut(px + 1) = Cell::BLANK;
        }
        screen.cursor.pending_wrap = false;
        screen.cursor.x = (px + 1).min(right_limit - 1);
    }

    fn append_to_cell(&mut self, x: usize, cluster: &str, c: char) {
        let mut text = String::with_capacity(cluster.len() + 4);
        text.push_str(cluster);
        text.push(c);
        let Some(id) = self.graphemes.intern(text.into_boxed_str()) else { return };
        self.screen_mut().row_mut().cell_mut(x).content = Content::grapheme(id);
    }

    /// Without mode 2027, zero-width characters join the previous cell.
    fn attach_zero_width(&mut self, c: char) {
        let wrap = self.modes.contains(Modes::WRAP);
        let screen = self.screen();
        let left = usize::from(!(wrap && screen.cursor.pending_wrap));
        let Some(mut x) = screen.cursor.x.checked_sub(left) else { return };
        if screen.row().cell(x).is_spacer() {
            let Some(before) = x.checked_sub(1) else { return };
            x = before;
        }
        let prev = screen.row().cell(x);
        if !prev.is_written() {
            return;
        }
        let cluster = self.cluster_text(prev);
        if (c == unicode::VS15 || c == unicode::VS16)
            && !cluster.chars().next().is_some_and(unicode::is_extended_pictographic)
        {
            return;
        }
        if cluster.chars().count() < MAX_CLUSTER {
            self.append_to_cell(x, &cluster, c);
        }
    }

    /// Moves to the start of the next row after the last column was written.
    pub(crate) fn wrap(&mut self) {
        let screen = self.screen_mut();
        let line = screen.line_columns(screen.cursor.y);
        if screen.cursor.x == line - 1 {
            screen.row_mut().set_wrapped(true);
        }
        self.index();
        let left = self.margins.left;
        let screen = self.screen_mut();
        screen.cursor.x = left.min(screen.line_columns(screen.cursor.y) - 1);
    }

    /// A double-width row scrolled under the cursor can leave it past the
    /// row's end; printing there continues as if the row were full.
    fn wrap_beyond_row(&mut self) {
        let screen = self.screen_mut();
        let line = screen.line_columns(screen.cursor.y);
        if screen.cursor.x >= line {
            screen.cursor.x = line - 1;
            screen.cursor.pending_wrap = true;
        }
    }

    pub(crate) fn carriage_return(&mut self) {
        let left = if self.modes.contains(Modes::ORIGIN) { self.margins.left } else { self.left_margin_for_cursor() };
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        screen.cursor.x = left;
    }

    pub(crate) fn linefeed(&mut self) {
        self.index();
        if self.modes.contains(Modes::LINEFEED) {
            self.carriage_return();
        }
    }

    pub(crate) fn index(&mut self) {
        let Margins { top, bottom, left, right } = self.margins;
        let lines = self.lines();
        let full_width = self.full_width();
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        let (x, y) = (screen.cursor.x, screen.cursor.y);
        if y < top || y > bottom {
            if y < lines - 1 {
                screen.cursor.y += 1;
                self.clamp_cursor_x();
            }
            return;
        }
        if y == bottom && (left..=right).contains(&x) {
            if top == 0 && full_width && screen.grid.max_history() > 0 {
                self.scroll_into_history(bottom);
            } else if full_width {
                self.scroll_region_up(top, bottom, 1, true);
            } else {
                self.scroll_rectangle(top, 1, false, true);
            }
            return;
        }
        if y < bottom {
            screen.cursor.y += 1;
            self.clamp_cursor_x();
        }
    }

    fn scroll_into_history(&mut self, bottom: usize) {
        let lines = self.lines();
        let screen = self.screen_mut();
        let bg = screen.cursor.pen.bg;
        let below = screen.top() + bottom as u64 + 1;
        let dropped = screen.grid.scroll_into_history(bottom, bg);
        screen.placements.shift_from(if bottom < lines - 1 { below as i64 } else { i64::MAX }, 1);
        if dropped > 0 {
            screen.placements.remove_above(screen.grid.trimmed() as i64);
        }
        if bottom < lines - 1 {
            for point in screen.prompts.points_mut() {
                if point.row >= below {
                    point.row += 1;
                }
            }
        }
    }

    /// Moves rows `top..=bottom` up by `n` within the full width. Kitty
    /// images stay put when `kitty` is false, as for line deletion.
    fn scroll_region_up(&mut self, top: usize, bottom: usize, n: usize, kitty: bool) {
        let columns = self.columns();
        let screen = self.screen_mut();
        let bg = screen.cursor.pen.bg;
        screen.grid.scroll_up(top, bottom, n, bg);
        self.scroll_placements((top, bottom), (0, columns - 1), n as i64, kitty);
        let screen = self.screen_mut();
        let base = screen.top();
        screen.prompts.lines_scrolled(base + top as u64, base + bottom as u64, n as i64, columns);
        if let Some(selection) = &mut screen.selection
            && bottom >= top + n
            && !selection.rows_moved(base + (top + n) as u64, base + bottom as u64, -(n as i64))
        {
            screen.selection = None;
        }
    }

    fn scroll_region_down(&mut self, top: usize, bottom: usize, n: usize, kitty: bool) {
        let columns = self.columns();
        let screen = self.screen_mut();
        let bg = screen.cursor.pen.bg;
        screen.grid.scroll_down(top, bottom, n, bg);
        self.scroll_placements((top, bottom), (0, columns - 1), -(n as i64), kitty);
        let screen = self.screen_mut();
        let base = screen.top();
        screen.prompts.lines_scrolled(base + top as u64, base + bottom as u64, -(n as i64), columns);
        if let Some(selection) = &mut screen.selection
            && bottom >= top + n
            && !selection.rows_moved(base + top as u64, base + (bottom - n) as u64, n as i64)
        {
            screen.selection = None;
        }
    }

    /// Scrolls the cells between the left and right margins of rows
    /// `from..=bottom` up by `count`, or down.
    fn scroll_rectangle(&mut self, from: usize, count: usize, down: bool, kitty: bool) {
        let Margins { bottom, left, right, .. } = self.margins;
        if from > bottom || count == 0 {
            return;
        }
        let count = count.min(bottom - from + 1);
        let columns = self.columns();
        let screen = self.screen_mut();
        let blank = screen.cursor.pen.erased();
        for y in from..=bottom {
            let row = screen.grid.row_mut(y);
            row.split_wide_at(left);
            row.split_wide_at(right + 1);
            row.ensure(columns);
        }
        for i in 0..=bottom - from {
            let y = if down { bottom - i } else { from + i };
            let source = if down { y.checked_sub(count) } else { Some(y + count) };
            let (cells, flags) = match source {
                Some(source) if (from..=bottom).contains(&source) => {
                    let row = screen.grid.row(source);
                    (row.cells()[left..=right].to_vec(), row.flags & RowFlags::SEMANTIC)
                }
                _ => (vec![blank; right - left + 1], RowFlags::empty()),
            };
            let row = screen.grid.row_mut(y);
            row.cells_mut()[left..=right].copy_from_slice(&cells);
            row.flags |= flags;
        }
        let base = screen.top();
        let n = if down { -(count as i64) } else { count as i64 };
        screen.prompts.rectangle_scrolled(base + from as u64, base + bottom as u64, left, right, n);
        self.scroll_placements((from, bottom), (left, right), n, kitty);
    }

    /// Moves the images in a scrolled area, or every image when the whole
    /// screen scrolled without adding to the scrollback.
    fn scroll_placements(&mut self, (top, bottom): (usize, usize), (left, right): (usize, usize), n: i64, kitty: bool) {
        let (lines, columns, cell) = (self.lines(), self.columns(), self.cell_pixels);
        let screen = self.screen_mut();
        if (top, bottom, left, right) == (0, lines - 1, 0, columns - 1) {
            let floor = screen.grid.trimmed() as i64;
            screen.placements.scroll(n, floor, kitty);
        } else {
            let base = screen.top() as i64;
            let rows = (base + top as i64, base + bottom as i64);
            screen.placements.scroll_region(n, rows, (left, right), columns, cell, kitty);
        }
    }

    pub(crate) fn reverse_index(&mut self) {
        let Margins { top, left, right, .. } = self.margins;
        let cursor = &self.screen().cursor;
        if cursor.y != top || cursor.x < left || cursor.x > right {
            self.cursor_up(1);
        } else {
            self.scroll_down(1);
            self.screen_mut().cursor.pending_wrap = false;
        }
    }

    fn clamp_cursor_x(&mut self) {
        let screen = self.screen_mut();
        let line = screen.line_columns(screen.cursor.y);
        screen.cursor.x = screen.cursor.x.min(line - 1);
    }

    pub(crate) fn cursor_up(&mut self, n: usize) {
        let top = self.margins.top;
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        let y = screen.cursor.y;
        let stop = if y >= top { top } else { 0 };
        screen.cursor.y = y - n.max(1).min(y - stop);
        self.clamp_cursor_x();
    }

    pub(crate) fn cursor_down(&mut self, n: usize) {
        let bottom = self.margins.bottom;
        let lines = self.lines();
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        let y = screen.cursor.y;
        let stop = if y <= bottom { bottom } else { lines - 1 };
        screen.cursor.y = y + n.max(1).min(stop - y);
        self.clamp_cursor_x();
    }

    pub(crate) fn cursor_right(&mut self, n: usize) {
        let right = self.margins.right;
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        let x = screen.cursor.x;
        let line = screen.line_columns(screen.cursor.y);
        let stop = if x <= right { right.min(line - 1) } else { line - 1 };
        screen.cursor.x = x + n.max(1).min(stop.saturating_sub(x));
    }

    pub(crate) fn cursor_left(&mut self, n: usize) {
        let n = n.max(1);
        let wrap = self.modes.contains(Modes::WRAP);
        let extended = wrap && self.modes.contains(Modes::REVERSE_WRAP_EXTENDED);
        let reverse = wrap && (extended || self.modes.contains(Modes::REVERSE_WRAP));
        let left = self.left_margin_for_cursor();
        if !reverse {
            let screen = self.screen_mut();
            let x = screen.cursor.x;
            screen.cursor.x = x - n.min(x.saturating_sub(left));
            screen.cursor.pending_wrap = false;
            return;
        }
        let Margins { top, bottom, right, .. } = self.margins;
        let screen = self.screen_mut();
        let mut count = n;
        if screen.cursor.pending_wrap {
            count -= 1;
            screen.cursor.pending_wrap = false;
            if count == 0 {
                return;
            }
        }
        if screen.cursor.x == left && !extended && screen.cursor.y <= top {
            screen.cursor.x = left;
            screen.cursor.y = top;
            return;
        }
        loop {
            let amount = count.min(screen.cursor.x.saturating_sub(left));
            count -= amount;
            screen.cursor.x -= amount;
            if count == 0 {
                break;
            }
            if screen.cursor.y == top {
                if !extended {
                    break;
                }
                screen.cursor.x = right;
                screen.cursor.y = bottom;
                count -= 1;
                continue;
            }
            if screen.cursor.y == 0 {
                break;
            }
            if !extended && !screen.grid.row(screen.cursor.y - 1).is_wrapped() {
                break;
            }
            screen.cursor.y -= 1;
            screen.cursor.x = right;
            count -= 1;
        }
    }

    /// CUP with 1-based coordinates, relative to the margins in origin mode.
    pub(crate) fn set_cursor(&mut self, row: usize, column: usize) {
        let (x_offset, y_offset, x_max, y_max) = if self.modes.contains(Modes::ORIGIN) {
            (self.margins.left, self.margins.top, self.margins.right + 1, self.margins.bottom + 1)
        } else {
            (0, 0, self.columns(), self.lines())
        };
        let x = x_max.min(column.max(1).saturating_add(x_offset)) - 1;
        let y = y_max.min(row.max(1).saturating_add(y_offset)) - 1;
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        screen.cursor.y = y;
        screen.cursor.x = x.min(screen.line_columns(y) - 1);
    }

    /// The cursor as CUP would set it: 1-based, relative in origin mode.
    pub(crate) fn cursor_position(&self) -> (usize, usize) {
        let cursor = &self.screen().cursor;
        let origin = self.modes.contains(Modes::ORIGIN);
        let row = cursor.y.saturating_sub(if origin { self.margins.top } else { 0 }) + 1;
        let column = cursor.x.saturating_sub(if origin { self.margins.left } else { 0 }) + 1;
        (row, column)
    }

    pub(crate) fn set_cursor_row(&mut self, row: usize) {
        let (_, column) = self.cursor_position();
        self.set_cursor(row, column);
    }

    pub(crate) fn set_cursor_column(&mut self, column: usize) {
        let (row, _) = self.cursor_position();
        self.set_cursor(row, column);
    }

    pub(crate) fn cursor_next_line(&mut self, n: usize) {
        self.cursor_down(n);
        self.carriage_return();
    }

    pub(crate) fn cursor_previous_line(&mut self, n: usize) {
        self.cursor_up(n);
        self.carriage_return();
    }

    pub(crate) fn set_top_bottom_margins(&mut self, top: usize, bottom: usize) {
        let lines = self.lines();
        let top = top.max(1);
        let bottom = if bottom == 0 { lines } else { bottom.min(lines) };
        if top >= bottom {
            return;
        }
        self.margins.top = top - 1;
        self.margins.bottom = bottom - 1;
        self.set_cursor(1, 1);
    }

    pub(crate) fn set_left_right_margins(&mut self, left: usize, right: usize) {
        if !self.modes.contains(Modes::LEFT_RIGHT_MARGINS) {
            return;
        }
        let columns = self.columns();
        let left = left.max(1);
        let right = if right == 0 { columns } else { right.min(columns) };
        if left >= right {
            return;
        }
        self.margins.left = left - 1;
        self.margins.right = right - 1;
        self.set_cursor(1, 1);
    }

    pub(crate) fn tab(&mut self, n: usize) {
        let right = self.margins.right;
        let columns = self.columns();
        for _ in 0..n.max(1) {
            let screen = &mut self.screens[usize::from(self.alternate)];
            let stop = if screen.cursor.x > right { columns - 1 } else { right };
            let stop = stop.min(screen.line_columns(screen.cursor.y) - 1);
            if screen.cursor.x >= stop {
                return;
            }
            while screen.cursor.x < stop {
                screen.cursor.x += 1;
                if self.tabs.get(screen.cursor.x).copied().unwrap_or(false) {
                    break;
                }
            }
        }
    }

    pub(crate) fn back_tab(&mut self, n: usize) {
        let stop = if self.modes.contains(Modes::ORIGIN) { self.margins.left } else { 0 };
        for _ in 0..n.max(1) {
            let screen = &mut self.screens[usize::from(self.alternate)];
            if screen.cursor.x <= stop {
                return;
            }
            while screen.cursor.x > stop {
                screen.cursor.x -= 1;
                if self.tabs.get(screen.cursor.x).copied().unwrap_or(false) {
                    break;
                }
            }
        }
    }

    pub(crate) fn set_tab(&mut self, on: bool) {
        let x = self.screen().cursor.x;
        if let Some(stop) = self.tabs.get_mut(x) {
            *stop = on;
        }
    }

    pub(crate) fn clear_tabs(&mut self) {
        self.tabs.fill(false);
    }

    fn cursor_in_region(&self) -> bool {
        let Margins { top, bottom, left, right } = self.margins;
        let cursor = &self.screen().cursor;
        (top..=bottom).contains(&cursor.y) && (left..=right).contains(&cursor.x)
    }

    pub(crate) fn scroll_up(&mut self, n: usize) {
        let Margins { top, bottom, .. } = self.margins;
        let lines = self.lines();
        let saved = self.screen().cursor.clone();
        if top == 0 && self.full_width() && (self.screen().grid.max_history() > 0 || bottom == lines - 1) {
            let n = n.max(1).min(bottom + 1);
            if self.screen().grid.max_history() > 0 {
                for _ in 0..n {
                    self.scroll_into_history(bottom);
                }
            } else {
                self.scroll_region_up(top, bottom, n, true);
            }
        } else {
            let left = self.margins.left;
            let screen = self.screen_mut();
            screen.cursor.x = left;
            screen.cursor.y = top;
            self.delete_lines(n.max(1), false);
        }
        let screen = self.screen_mut();
        screen.cursor.x = saved.x;
        screen.cursor.y = saved.y;
        screen.cursor.pending_wrap = saved.pending_wrap;
    }

    pub(crate) fn scroll_down(&mut self, n: usize) {
        let saved = self.screen().cursor.clone();
        let Margins { top, left, .. } = self.margins;
        let screen = self.screen_mut();
        screen.cursor.x = left;
        screen.cursor.y = top;
        self.insert_lines(n.max(1), false);
        let screen = self.screen_mut();
        screen.cursor.x = saved.x;
        screen.cursor.y = saved.y;
        screen.cursor.pending_wrap = saved.pending_wrap;
    }

    /// IL, or with `edit` false, the scrolling SD and RI do through it.
    pub(crate) fn insert_lines(&mut self, n: usize, edit: bool) {
        if n == 0 || !self.cursor_in_region() {
            return;
        }
        let Margins { bottom, left, .. } = self.margins;
        let y = self.screen().cursor.y;
        let count = n.min(bottom - y + 1);
        if self.full_width() {
            self.scroll_region_down(y, bottom, count, !edit);
            self.unwrap_rows([y.checked_sub(1), Some(bottom)]);
        } else {
            self.scroll_rectangle(y, count, true, !edit);
        }
        let screen = self.screen_mut();
        screen.cursor.x = left;
        screen.cursor.pending_wrap = false;
    }

    /// DL, or with `edit` false, the scrolling SU does through it.
    pub(crate) fn delete_lines(&mut self, n: usize, edit: bool) {
        if n == 0 || !self.cursor_in_region() {
            return;
        }
        let Margins { bottom, left, .. } = self.margins;
        let y = self.screen().cursor.y;
        let count = n.min(bottom - y + 1);
        if self.full_width() {
            self.scroll_region_up(y, bottom, count, !edit);
            self.unwrap_rows([y.checked_sub(1), (bottom >= y + count).then(|| bottom - count)]);
        } else {
            self.scroll_rectangle(y, count, false, !edit);
        }
        let screen = self.screen_mut();
        screen.cursor.x = left;
        screen.cursor.pending_wrap = false;
    }

    /// Unwraps the rows whose text a line insertion or deletion separated.
    fn unwrap_rows(&mut self, rows: [Option<usize>; 2]) {
        let columns = self.columns();
        for y in rows.into_iter().flatten() {
            if self.screen().grid.row(y).is_wrapped() {
                self.screen_mut().grid.row_mut(y).unwrap(columns);
            }
        }
    }

    /// The right edge of the cursor row's editable area, exclusive.
    fn edit_end(&self) -> usize {
        let screen = self.screen();
        (self.margins.right + 1).min(screen.line_columns(screen.cursor.y))
    }

    pub(crate) fn insert_blanks(&mut self, n: usize) {
        let left = self.margins.left;
        let right = self.margins.right;
        let end = self.edit_end();
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        let x = screen.cursor.x;
        if n == 0 || x < left || x > right || x >= end {
            return;
        }
        let blank = screen.cursor.pen.erased();
        let count = n.min(end - x);
        let row = screen.row_mut();
        if row.len() <= x && blank == Cell::BLANK {
            return;
        }
        row.split_wide_at(x);
        row.split_wide_at(end);
        if count < end - x {
            row.split_wide_at(end - count);
        }
        row.ensure(end);
        let cells = &mut row.cells_mut()[x..end];
        cells.rotate_right(count);
        cells[..count].fill(blank);
    }

    pub(crate) fn delete_chars(&mut self, n: usize) {
        let left = self.margins.left;
        let right = self.margins.right;
        let end = self.edit_end();
        let screen = self.screen_mut();
        let x = screen.cursor.x;
        if n == 0 || x < left || x > right || x >= end {
            return;
        }
        let blank = screen.cursor.pen.erased();
        let count = n.min(end - x);
        let row = screen.row_mut();
        row.split_wide_at(x);
        row.split_wide_at(x + count);
        row.split_wide_at(end);
        if row.len() > x || blank != Cell::BLANK {
            row.ensure(end);
            let cells = &mut row.cells_mut()[x..end];
            cells.rotate_left(count);
            let len = cells.len();
            cells[len - count..].fill(blank);
        }
        screen.release_spacer_head();
        self.reset_wrap();
    }

    pub(crate) fn insert_columns(&mut self, n: usize) {
        if !self.cursor_in_region() {
            return;
        }
        let saved = self.screen().cursor.clone();
        for y in self.margins.top..=self.margins.bottom {
            self.screen_mut().cursor.y = y;
            self.insert_blanks(n.max(1));
        }
        let screen = self.screen_mut();
        screen.cursor.y = saved.y;
        screen.cursor.x = saved.x;
    }

    pub(crate) fn delete_columns(&mut self, n: usize) {
        if !self.cursor_in_region() {
            return;
        }
        let saved = self.screen().cursor.clone();
        for y in self.margins.top..=self.margins.bottom {
            self.screen_mut().cursor.y = y;
            self.delete_chars(n.max(1));
        }
        let screen = self.screen_mut();
        screen.cursor.y = saved.y;
        screen.cursor.x = saved.x;
    }

    pub(crate) fn back_index(&mut self) {
        self.screen_mut().cursor.pending_wrap = false;
        if self.screen().cursor.x == self.margins.left {
            self.insert_columns(1);
        } else if self.screen().cursor.x > 0 {
            self.screen_mut().cursor.x -= 1;
        }
    }

    pub(crate) fn forward_index(&mut self) {
        self.screen_mut().cursor.pending_wrap = false;
        let x = self.screen().cursor.x;
        if x == self.margins.right {
            self.screen_mut().cursor.x = self.margins.left;
            self.delete_columns(1);
            self.screen_mut().cursor.x = x;
        } else if x + 1 < self.screen().line_columns(self.screen().cursor.y) {
            self.screen_mut().cursor.x += 1;
        }
    }

    /// Clears the pending wrap and unwraps the cursor row.
    fn reset_wrap(&mut self) {
        let columns = self.columns();
        let screen = self.screen_mut();
        screen.cursor.pending_wrap = false;
        screen.row_mut().unwrap(columns);
    }

    fn protects(&self, selective: bool) -> bool {
        selective || self.screen().protection == Protection::Iso
    }

    pub(crate) fn erase_chars(&mut self, n: usize) {
        let columns = self.columns();
        let x = self.screen().cursor.x;
        let remaining = columns - x;
        let mut count = remaining.min(n.max(1));
        if count != remaining && self.screen().row().cell(x + count - 1).is_wide() {
            count += 1;
        }
        self.reset_wrap();
        let protect = self.protects(false);
        self.erase_cells(x..x + count, protect);
    }

    fn erase_cells(&mut self, range: std::ops::Range<usize>, protect: bool) {
        let point = self.cursor_point();
        let screen = self.screen_mut();
        let from = Point::new(point.row, range.start);
        let to = Point::new(point.row, range.end);
        screen.clear(range, protect);
        screen.release_spacer_head();
        screen.prompts.erased(from, to);
    }

    pub(crate) fn erase_line(&mut self, mode: u16, selective: bool) {
        let columns = self.columns();
        let protect = self.protects(selective);
        let x = self.screen().cursor.x;
        match mode {
            0 => {
                self.reset_wrap();
                self.erase_cells(x..columns, protect);
            }
            1 => {
                let end = if self.screen().row().cell(x).is_wide() { x + 2 } else { x + 1 };
                self.screen_mut().cursor.pending_wrap = false;
                self.erase_cells(0..end.min(columns), protect);
            }
            2 => {
                self.reset_wrap();
                self.erase_cells(0..columns, protect);
            }
            _ => {}
        }
    }

    pub(crate) fn erase_display(&mut self, mode: u16, selective: bool) {
        let protect = self.protects(selective);
        let lines = self.lines();
        match mode {
            0 => {
                let from = self.cursor_point();
                self.erase_line(0, selective);
                let y = self.screen().cursor.y;
                self.erase_rows(y + 1..lines, protect);
                let screen = self.screen_mut();
                let to = Point::new(screen.top() + lines as u64, 0);
                screen.prompts.erased(from, to);
            }
            1 => {
                self.erase_line(1, selective);
                let y = self.screen().cursor.y;
                self.erase_rows(0..y, protect);
            }
            2 | 22 => {
                if !self.alternate && (mode == 22 || self.prompt_is_last_text()) {
                    self.scroll_screen_into_history();
                }
                self.erase_rows(0..lines, protect);
                let screen = self.screen_mut();
                screen.cursor.pending_wrap = false;
                let top = screen.top() as i64;
                screen.placements.remove_visible(top);
            }
            3 => self.clear_history(),
            _ => {}
        }
    }

    fn erase_rows(&mut self, rows: std::ops::Range<usize>, protect: bool) {
        if rows.is_empty() {
            return;
        }
        let screen = self.screen_mut();
        let base = screen.top();
        let from = Point::new(base + rows.start as u64, 0);
        let to = Point::new(base + rows.end as u64, 0);
        screen.erase_rows(rows, protect);
        screen.prompts.erased(from, to);
    }

    /// Moves every row up to the last one with text into the scrollback.
    pub(crate) fn scroll_screen_into_history(&mut self) {
        if self.margins != Margins::full(self.lines(), self.columns()) {
            return;
        }
        let screen = self.screen();
        let count = screen.grid.screen_rows().rposition(|row| row != &Row::default()).map_or(0, |y| y + 1);
        let saved = screen.cursor.clone();
        let bottom = self.margins.bottom;
        for _ in 0..count {
            self.scroll_into_history(bottom);
        }
        let screen = self.screen_mut();
        screen.cursor.x = saved.x;
        screen.cursor.y = saved.y;
    }

    pub(crate) fn screen_alignment(&mut self) {
        let (lines, columns) = (self.lines(), self.columns());
        self.margins = Margins::full(lines, columns);
        self.modes.remove(Modes::ORIGIN);
        let screen = self.screen_mut();
        let pen = &screen.cursor.pen;
        let cell = Cell { content: Content::char('E'), fg: pen.fg, bg: pen.bg, flags: Flags::WRITTEN, ..Cell::BLANK };
        for y in 0..lines {
            let row = screen.grid.row_mut(y);
            row.clear();
            row.fill(0..columns, cell);
        }
        self.set_cursor(1, 1);
    }

    pub(crate) fn save_cursor(&mut self) {
        let origin = self.modes.contains(Modes::ORIGIN);
        self.screen_mut().save_cursor(origin);
    }

    pub(crate) fn restore_cursor(&mut self) {
        let screen = &mut self.screens[usize::from(self.alternate)];
        let origin = screen.restore_cursor(&mut self.extras);
        self.modes.set(Modes::ORIGIN, origin);
    }

    pub(crate) fn set_line_size(&mut self, flags: RowFlags) {
        if self.modes.contains(Modes::LEFT_RIGHT_MARGINS) {
            return;
        }
        let screen = self.screen_mut();
        let row = screen.row_mut();
        row.flags.remove(RowFlags::DOUBLE);
        row.flags.insert(flags);
        self.clamp_cursor_x();
    }

    pub(crate) fn repeat_last(&mut self, n: usize) {
        let Some(c) = self.last_printed else { return };
        for _ in 0..n.max(1) {
            self.print(c);
        }
    }

    /// Switches between the primary and alternate screen, carrying the
    /// cursor over.
    pub(crate) fn switch_screen(&mut self, alternate: bool) {
        if self.alternate == alternate {
            return;
        }
        let cursor = self.screen().cursor.clone();
        let repl = self.screen().prompts.mode;
        self.screen_mut().prompts.resize = None;
        self.alternate = alternate;
        self.screen_mut().selection = None;
        if alternate {
            self.screens[1].placements.clear();
        }
        self.modes.set(Modes::ALTERNATE_SCREEN, alternate);
        let screen = self.screen_mut();
        screen.cursor = cursor;
        let line = screen.line_columns(screen.cursor.y.min(screen.grid.lines() - 1));
        screen.cursor.y = screen.cursor.y.min(screen.grid.lines() - 1);
        screen.cursor.x = screen.cursor.x.min(line - 1);
        let point = self.cursor_point();
        self.screen_mut().prompts.set_mode(repl, point);
        self.events.push(Event::ScreenSwitched { alternate });
    }

    pub(crate) fn set_repl(&mut self, mode: Repl, mark: bool) {
        let point = self.cursor_point();
        let screen = self.screen_mut();
        screen.prompts.set_mode(mode, point);
        if mode == Repl::Prompt && mark {
            screen.prompts.prompt = Some(point);
        }
        if mode != Repl::None && mark {
            let flag = match mode {
                Repl::Prompt => RowFlags::PROMPT_START,
                Repl::Input => RowFlags::INPUT_START,
                _ => RowFlags::OUTPUT_START,
            };
            let starts_output = mode == Repl::Prompt && screen.prompts.last_output.is_some_and(|(s, _)| s == point);
            let row = screen.row_mut();
            row.flags.insert(flag);
            if starts_output {
                row.flags.remove(RowFlags::OUTPUT_START);
            }
        }
    }

    /// Whether the shell's prompt or input holds the last text on screen.
    pub(crate) fn prompt_is_last_text(&self) -> bool {
        let screen = self.screen();
        if !screen.prompts.at_prompt() {
            return false;
        }
        let mut top = screen.prompts.start.row;
        if let Some(prompt) = screen.prompts.prompt {
            top = top.min(prompt.row);
        }
        let base = screen.top();
        screen
            .grid
            .screen_rows()
            .rposition(|row| row.cells().iter().any(|c| c.content != Content::BLANK))
            .is_some_and(|y| base + y as u64 >= top)
    }

    /// Whether the cursor sits at a shell prompt or its input.
    pub fn cursor_at_prompt(&self) -> bool {
        let screen = self.screen();
        screen.prompts.at_prompt() || screen.row().flags.intersects(RowFlags::PROMPT_START | RowFlags::INPUT_START)
    }

    /// Reclaims interned graphemes and extras no cell refers to anymore.
    fn collect_garbage(&mut self) {
        if self.graphemes.wants_collection() {
            let screens = &self.screens;
            self.graphemes.collect(|mark| {
                for cell in screens.iter().flat_map(Screen::cells) {
                    if let Some(id) = cell.content.grapheme_id() {
                        mark(id);
                    }
                }
            });
        }
        if self.extras.wants_collection() {
            let screens = &self.screens;
            self.extras.collect(|mark| {
                for screen in screens {
                    let pens = std::iter::once(&screen.cursor.pen).chain(screen.saved.iter().map(|s| &s.pen));
                    for pen in pens {
                        if !pen.extra.is_none() {
                            mark(u32::from(pen.extra.0) - 1);
                        }
                    }
                    for cell in screen.cells() {
                        if !cell.extra.is_none() {
                            mark(u32::from(cell.extra.0) - 1);
                        }
                    }
                }
            });
        }
    }
}
