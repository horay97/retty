use crate::grid::RowRef;
use crate::terminal::Terminal;

impl Terminal {
    /// The absolute row shown at the top of the viewport. It stays on the
    /// same row as output arrives, moves to the oldest row left when that
    /// row is trimmed, and follows the screen when not scrolled back.
    pub fn viewport_top(&self) -> u64 {
        let screen = self.screen();
        screen.viewport.map_or(screen.top(), |row| row.clamp(screen.grid.trimmed(), screen.top()))
    }

    /// Whether the viewport shows the screen rather than scrollback.
    pub fn is_viewport_at_bottom(&self) -> bool {
        self.viewport_top() == self.screen().top()
    }

    /// Scrolls the viewport by `rows`; negative scrolls back into history.
    pub fn scroll_viewport(&mut self, rows: i64) {
        self.scroll_viewport_to(self.viewport_top().saturating_add_signed(rows));
    }

    /// Puts absolute row `row` at the top of the viewport, as far as the
    /// scrollback allows.
    pub fn scroll_viewport_to(&mut self, row: u64) {
        let screen = self.screen_mut();
        let row = row.max(screen.grid.trimmed());
        screen.viewport = (row < screen.top()).then_some(row);
    }

    pub fn scroll_viewport_to_bottom(&mut self) {
        self.screen_mut().viewport = None;
    }

    /// Row `y` of the viewport.
    pub fn viewport_row(&self, y: usize) -> RowRef<'_> {
        let grid = &self.screen().grid;
        grid.line((self.viewport_top() - grid.trimmed()) as usize + y)
    }
}
