//! A pane's scrollbar: a thumb at its right edge that shows and drags the
//! viewport's place in the scrollback.

use std::time::{Duration, Instant};

use retty_config::ScrollbarVisibility;
use retty_terminal::Terminal;

use crate::layout::Placement;

/// How long the thumb stays after the viewport moves before it fades.
const SHOWN: Duration = Duration::from_secs(1);
const FADE: Duration = Duration::from_millis(250);
const OPACITY: u8 = 150;
const HOVER_OPACITY: u8 = 200;

#[derive(Debug, Default)]
pub struct Scrollbar {
    /// The thumb's rect: x, y, width and height.
    thumb: [u32; 4],
    /// Where the track starts, and how far the thumb's top moves along it.
    top: u32,
    travel: u32,
    /// The viewport's top row, or `None` at the bottom.
    viewport: Option<u64>,
    /// When the thumb starts to fade.
    fade_at: Option<Instant>,
    always: bool,
}

impl Scrollbar {
    pub fn update(
        &mut self,
        terminal: &Terminal,
        pane: Placement,
        cell: (u32, u32),
        visibility: ScrollbarVisibility,
        now: Instant,
    ) {
        let grid = &terminal.screen().grid;
        let (width, height) = pane.size;
        if visibility == ScrollbarVisibility::Hidden
            || terminal.is_alternate()
            || grid.history() == 0
            || width < 3
            || height < 2
        {
            *self = Self::default();
            return;
        }
        let row = terminal.viewport_top();
        let viewport = (!terminal.is_viewport_at_bottom()).then_some(row);
        self.always = visibility == ScrollbarVisibility::Always;
        if self.always {
            self.fade_at = None;
        } else if self.viewport != viewport {
            self.fade_at = Some(now + SHOWN);
        }
        self.viewport = viewport;
        let thumb_width = cell.0.div_ceil(2).clamp(3, width);
        let proportional = (height as f32 * grid.lines() as f32 / grid.total() as f32).round() as u32;
        let thumb_height = proportional.clamp(cell.1.min(height / 2), height - 1);
        self.top = pane.origin.1;
        self.travel = height - thumb_height;
        let offset = (row - grid.trimmed()) as f32 / grid.history() as f32;
        let y = self.top + (offset * self.travel as f32).round() as u32;
        self.thumb = [pane.origin.0 + width - thumb_width, y, thumb_width, thumb_height];
    }

    /// Whether a point in this pane is over the track.
    pub fn at_edge(&self, x: f32, y: f32) -> bool {
        let [left, _, _, height] = self.thumb;
        x >= left as f32 && y >= self.top as f32 && y < (self.top + self.travel + height) as f32
    }

    /// How far below the thumb's top a point grabs it, if it is over it.
    pub fn grab(&self, x: f32, y: f32) -> Option<u32> {
        let [_, top, _, height] = self.thumb;
        let offset = y - top as f32;
        (self.at_edge(x, y) && offset >= 0.0 && offset < height as f32).then_some(offset as u32)
    }

    /// Scrolls to where the thumb, held `grab` below its top, follows the
    /// pointer to `y`. The viewport stays while the thumb does not move,
    /// as each thumb position covers many rows.
    pub fn drag(&self, terminal: &mut Terminal, y: f32, grab: u32) {
        if self.travel == 0 || terminal.is_alternate() {
            return;
        }
        let [_, thumb_top, _, _] = self.thumb;
        let top = (y as u32).saturating_sub(grab);
        let viewport = (!terminal.is_viewport_at_bottom()).then(|| terminal.viewport_top());
        if top == thumb_top && viewport == self.viewport {
            return;
        }
        let grid = &terminal.screen().grid;
        let offset = top.saturating_sub(self.top).min(self.travel);
        let row = grid.trimmed() + (f64::from(offset) * grid.history() as f64 / f64::from(self.travel)).round() as u64;
        terminal.scroll_viewport_to(row);
    }

    /// The thumb's rect and opacity, if it shows, and when it next changes.
    pub fn draw(&self, now: Instant, hovered: bool) -> Option<([u32; 4], u8, Option<Instant>)> {
        if hovered && self.travel > 0 {
            return Some((self.thumb, HOVER_OPACITY, None));
        }
        let (alpha, next) = if self.always {
            (OPACITY, None)
        } else {
            let fade = self.fade_at?;
            let elapsed = now.saturating_duration_since(fade);
            if elapsed >= FADE {
                return None;
            }
            let alpha = f32::from(OPACITY) * (1.0 - elapsed.as_secs_f32() / FADE.as_secs_f32());
            (alpha.round() as u8, Some(fade.max(now + crate::FRAME)))
        };
        let mut rect = self.thumb;
        let inset = rect[2] / 4;
        rect[0] += inset;
        rect[2] -= 2 * inset;
        Some((rect, alpha, next))
    }
}
