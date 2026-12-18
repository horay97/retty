use std::fmt::Display;

use retty_terminal::{Cell, Color, Content, Flags, Placement, Point, RowFlags, Source, Terminal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wide {
    Narrow,
    Wide,
    SpacerTail,
}

/// A terminal with the probes the terminal tests use. Columns come first.
#[derive(Debug, Clone)]
pub struct T {
    pub term: Terminal,
}

pub fn trim_lines(text: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').map(|line| line.trim_end_matches(' ')).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

impl T {
    pub fn new(columns: usize, rows: usize) -> Self {
        Self { term: Terminal::new(rows, columns, 100) }
    }

    pub fn feed(&mut self, bytes: impl AsRef<[u8]>) {
        self.term.advance(bytes.as_ref());
    }

    /// Feeds each code point on its own.
    pub fn print(&mut self, points: &[u32]) {
        for &point in points {
            let c = char::from_u32(point).expect("valid code point");
            self.feed(c.to_string());
        }
    }

    pub fn print_string(&mut self, text: impl AsRef<str>) {
        self.feed(text.as_ref().replace('\n', "\r\n"));
    }

    pub fn csi(&mut self, sequence: impl AsRef<[u8]>) {
        self.feed([b"\x1b[".as_slice(), sequence.as_ref()].concat());
    }

    pub fn set(&mut self, mode: u32, on: bool) {
        self.csi(format!("?{mode}{}", if on { 'h' } else { 'l' }));
    }

    pub fn set_ansi(&mut self, mode: u32, on: bool) {
        self.csi(format!("{mode}{}", if on { 'h' } else { 'l' }));
    }

    pub fn set_cursor_pos(&mut self, row: impl Display, column: impl Display) {
        self.csi(format!("{row};{column}H"));
    }

    pub fn set_top_and_bottom_margin(&mut self, top: impl Display, bottom: impl Display) {
        self.csi(format!("{top};{bottom}r"));
    }

    pub fn set_left_and_right_margin(&mut self, left: impl Display, right: impl Display) {
        self.csi(format!("{left};{right}s"));
    }

    pub fn start_hyperlink(&mut self, uri: &str) {
        self.feed(format!("\x1b]8;;{uri}\x1b\\"));
    }

    pub fn end_hyperlink(&mut self) {
        self.feed("\x1b]8;;\x1b\\");
    }

    pub fn cursor_absolute(&mut self, column: usize, row: usize) {
        self.set_cursor_pos(row + 1, column + 1);
    }

    pub fn resize(&mut self, columns: usize, rows: usize) {
        self.term.resize(rows, columns);
    }

    pub fn resize_without_reflow(&mut self, columns: usize, rows: usize) {
        self.set(7, false);
        self.resize(columns, rows);
        self.set(7, true);
    }

    pub fn set_history(&mut self, lines: usize) {
        self.term.set_max_history(lines);
    }

    pub fn x(&self) -> usize {
        self.term.screen().cursor.x
    }

    pub fn y(&self) -> usize {
        self.term.screen().cursor.y
    }

    pub fn pending_wrap(&self) -> bool {
        self.term.screen().cursor.pending_wrap
    }

    pub fn columns(&self) -> usize {
        self.term.columns()
    }

    pub fn lines(&self) -> usize {
        self.term.lines()
    }

    pub fn history(&self) -> usize {
        self.term.screen().grid.history()
    }

    /// The index of screen row `row` among history and screen rows.
    pub fn line(&self, row: usize) -> usize {
        self.history() + row
    }

    /// The selection point of `column` on screen row `row`.
    pub fn point(&self, column: usize, row: usize) -> Point {
        Point::new(self.term.screen().top() + row as u64, column)
    }

    pub fn row_flags(&self, row: usize) -> RowFlags {
        self.term.screen().grid.line(self.line(row)).flags
    }

    pub fn absolute_cell(&self, column: usize, line: usize) -> Cell {
        self.term.screen().grid.line(line).cell(column)
    }

    pub fn at(&self, column: usize, row: usize) -> Cell {
        self.absolute_cell(column, self.line(row))
    }

    /// Cell at `row` (counted over history and screen) and `column`.
    pub fn cell(&self, row: usize, column: usize) -> Cell {
        self.absolute_cell(column, row)
    }

    pub fn text(&self, cell: Cell) -> String {
        if cell.is_spacer() {
            return String::new();
        }
        let mut text = String::new();
        self.term.push_content(cell.content, &mut text);
        text
    }

    pub fn wide(&self, column: usize, row: usize) -> Wide {
        let cell = self.at(column, row);
        if cell.is_spacer() {
            Wide::SpacerTail
        } else if cell.is_wide() {
            Wide::Wide
        } else {
            Wide::Narrow
        }
    }

    pub fn codepoint_of(&self, cell: Cell) -> u32 {
        if cell.is_spacer() {
            return 0;
        }
        self.text(cell).chars().next().map_or(0, u32::from)
    }

    pub fn codepoint(&self, column: usize, row: usize) -> u32 {
        self.codepoint_of(self.at(column, row))
    }

    pub fn grapheme(&self, column: usize, row: usize) -> Vec<u32> {
        self.text(self.at(column, row)).chars().skip(1).map(u32::from).collect()
    }

    pub fn blank(&self, column: usize, row: usize) -> bool {
        self.wide(column, row) == Wide::Narrow && self.text(self.at(column, row)) == " "
    }

    pub fn wrapped_line(&self, line: usize) -> bool {
        self.term.screen().grid.line(line).is_wrapped()
    }

    pub fn wrapped(&self, row: usize) -> bool {
        self.wrapped_line(self.line(row))
    }

    pub fn link(&self, column: usize, row: usize) -> String {
        let cell = self.at(column, row);
        self.term
            .extra(&cell)
            .and_then(|extra| extra.link.as_ref())
            .map(|link| link.uri.to_string())
            .unwrap_or_default()
    }

    /// The text of row `line` over history and screen, one string per cell.
    pub fn row_text(&self, line: usize) -> String {
        (0..self.columns()).map(|column| self.text(self.absolute_cell(column, line))).collect()
    }

    /// History and screen as text, rows joined where they did not wrap.
    pub fn contents(&self) -> String {
        let mut text = String::new();
        for line in 0..self.history() + self.lines() {
            text.push_str(self.row_text(line).trim());
            if !self.wrapped_line(line) {
                text.push('\n');
            }
        }
        text.trim().to_owned()
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.x(), self.y())
    }

    pub fn lines_string(&self, first: usize, count: usize) -> String {
        let columns = self.columns();
        let lines: Vec<String> = (first..first + count)
            .map(|line| (0..columns).map(|column| self.text(self.absolute_cell(column, line))).collect())
            .collect();
        trim_lines(&lines.join("\n"))
    }

    pub fn plain_string(&self) -> String {
        self.lines_string(self.line(0), self.lines())
    }

    pub fn screen_string(&self) -> String {
        self.lines_string(0, self.history() + self.lines())
    }

    pub fn plain_string_unwrapped(&mut self) -> String {
        let top = self.term.screen().top();
        let (columns, lines) = (self.columns(), self.lines() as u64);
        self.term.start_selection(Point::new(top, 0), false);
        self.term.extend_selection(Point::new(top + lines - 1, columns - 1), false);
        let text = self.term.selected_text(true);
        self.term.clear_selection();
        trim_lines(&text)
    }

    pub fn query(&mut self, bytes: impl AsRef<[u8]>) -> String {
        self.term.take_replies();
        self.feed(bytes);
        String::from_utf8_lossy(&self.term.take_replies()).into_owned()
    }

    pub fn replies(&mut self) -> String {
        String::from_utf8_lossy(&self.term.take_replies()).into_owned()
    }

    fn mode_state(&mut self, mode: u32, ansi: bool) -> bool {
        let reply = self.query(format!("\x1b[{}{mode}$p", if ansi { "" } else { "?" }));
        reply.contains(";1$y") || reply.contains(";3$y")
    }

    pub fn mode(&mut self, mode: u32) -> bool {
        self.mode_state(mode, false)
    }

    pub fn ansi_mode(&mut self, mode: u32) -> bool {
        self.mode_state(mode, true)
    }

    fn survives(&self, erase: &[u8]) -> bool {
        let mut probe = self.clone();
        let (x, y) = (probe.x(), probe.y());
        probe.feed([b"\xee\x80\x80".as_slice(), erase].concat());
        probe.text(probe.at(x, y)) == "\u{e000}"
    }

    pub fn protected_pen(&self) -> bool {
        self.survives(b"\x1b[2J") || self.survives(b"\x1b[?2J")
    }

    pub fn red_background(&self, column: usize, row: usize) -> bool {
        self.at(column, row).bg == Color::Rgb(0xff, 0, 0)
    }

    pub fn bold(&self, column: usize, row: usize) -> bool {
        self.at(column, row).flags.contains(Flags::BOLD)
    }

    pub fn is_blank_content(cell: Cell) -> bool {
        cell.content == Content::BLANK
    }

    /// Sends a Kitty graphics command and returns the replies.
    pub fn apc(&mut self, body: impl AsRef<str>) -> String {
        self.query(format!("\x1b_G{}\x1b\\", body.as_ref()))
    }

    /// A placement's row on the screen, above zero when scrolled into history.
    pub fn screen_row(&self, placement: &Placement) -> i64 {
        placement.row - self.term.screen().top() as i64
    }

    pub fn placements(&self) -> &[Placement] {
        self.term.screen().placements()
    }

    pub fn count(&self, source: Source) -> usize {
        self.placements().iter().filter(|p| p.source == source).count()
    }

    pub fn placement(&self, source: Source, id: u32, placement: Option<u32>) -> Option<&Placement> {
        self.placements()
            .iter()
            .find(|p| p.source == source && p.id == id && (placement.is_none() || p.placement_id == placement))
    }

    /// Decodes every queued inline image, as the session's workers would.
    pub fn decode(&mut self) -> usize {
        let mut decoded = 0;
        while let Some(job) = self.term.next_decode_job() {
            let image = job.decode();
            self.term.finish_decode(job.id(), image);
            decoded += 1;
        }
        decoded
    }
}

/// The top-left pixel of a placement's image.
pub fn pixel(placement: &Placement) -> [u8; 4] {
    placement.image.pixel(0, 0)
}
