//! Where the terminal sits in the window. The grid is laid out in virtual
//! pixels, a pixel font's own pixels, which the window shows `screen
//! scaling` times larger (and `font width` times wider). The captured area
//! is the window in virtual pixels, with the margin around the grid and the
//! rounding remainder above it.

use retty_config::ResolvedFont;
use retty_model::{Rect, Space};

/// The least size of a pane in virtual pixels.
const PANE_MINIMUM: f32 = 100.0;
/// The least space between a pane's text and a line beside it, in virtual
/// pixels.
const PANE_GAP: f32 = 4.0;

/// The geometry of one window's terminal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// The captured area in virtual pixels.
    pub virtual_size: (f32, f32),
    /// The capture texture's size.
    pub capture: (u32, u32),
    /// The texture a pixel font is drawn into at its own size, which is
    /// then scaled up into the capture.
    pub native: Option<(u32, u32)>,
    /// The burn-in texture's size.
    pub burn_in: (u32, u32),
    /// The grid's top left corner in the texture it is drawn into.
    pub origin: (u32, u32),
    /// The pixels the grid may fill.
    pub area: (u32, u32),
    /// Pixels of the texture the grid is drawn into per virtual pixel.
    pub unit: (f32, f32),
    /// The margin around the grid in virtual pixels, which also separates
    /// panes from the lines between them.
    pub margin: f32,
    /// The status bar's rectangle in the texture the grid is drawn into.
    pub bar: Option<[u32; 4]>,
    /// The menu bar's rectangle, above everything else at the top.
    pub menu: Option<[u32; 4]>,
}

/// Which edge of the capture the status bar takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarSide {
    Top,
    Bottom,
}

/// Where a pane is drawn, in pixels of the texture the grid is drawn into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The pane's part of the texture, its margins included.
    pub clip: [u32; 4],
    /// The grid's top left corner.
    pub origin: (u32, u32),
    pub size: (u32, u32),
    /// The lines and columns that fit.
    pub grid: (usize, usize),
}

/// Whether `font`'s virtual pixels cover whole device pixels at `scale`,
/// so the capture fits the window unscaled and can be drawn straight into it.
pub fn unscaled(font: &ResolvedFont, scale: f32) -> bool {
    let whole = |points: f32| (texture_scale(points, 1.0, scale) - points * scale).abs() < 1e-3;
    !font.low_resolution && whole(font.screen_scaling * font.font_width) && whole(font.screen_scaling)
}

/// How many texture pixels one virtual pixel covers along an axis.
fn texture_scale(points: f32, window_scaling: f32, scale: f32) -> f32 {
    (points * window_scaling * scale - 1e-9).ceil().max(1.0)
}

impl Layout {
    /// Lays out a window of `window` logical pixels at `scale` device
    /// pixels each, for `font`, enlarged where its textures would be wider
    /// or higher than `limit`, a margin of `margin` logical pixels, and
    /// the window scaling and burn-in quality, with a status bar along one
    /// edge as tall as a cell of the given height, and a menu bar at the top
    /// as tall as a cell of `menu` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        window: (f32, f32),
        scale: f32,
        limit: u32,
        font: &ResolvedFont,
        margin: f32,
        window_scaling: f32,
        burn_in_quality: f32,
        bar: Option<(BarSide, u32)>,
        menu: Option<u32>,
    ) -> Self {
        let screen = font.screen_scaling.max(1e-4);
        let wide = (font.screen_scaling * font.font_width).max(1e-4);
        let raster = if font.low_resolution { 1.0 } else { scale };
        let texture = (texture_scale(wide, window_scaling, scale), texture_scale(screen, window_scaling, scale));
        let fit = |points: f32, window: f32, texture: f32| points.max(window / (limit as f32 / texture).floor());
        let (wide, screen) = (fit(wide, window.0, texture.0), fit(screen, window.1, texture.1));
        let total_width = (window.0 / wide).floor();
        let unit = if font.low_resolution { 1.0 } else { texture.1 };
        let bar = bar.map(|(side, cell)| (side, cell as f32 / unit));
        let menu = menu.map(|cell| cell as f32 / unit);
        let menu_height = menu.unwrap_or(0.0);
        let bar_height = bar.map_or(0.0, |(_, height)| height) + menu_height;
        let total_height = ((window.1 - (bar_height * screen).round()) / screen).floor();
        let captured = total_height + bar_height;
        let margin = (margin / screen * raster - 1e-9).ceil() / raster;
        let remainder = ((window.1 / screen - captured) * raster).round() / raster;
        let remainder = remainder.min(limit as f32 / texture.1 - captured);
        let virtual_size = (total_width, captured + remainder);
        let above = menu_height + if let Some((BarSide::Top, height)) = bar { height } else { 0.0 };

        let capture = ((virtual_size.0 * texture.0).round() as u32, (virtual_size.1 * texture.1).round() as u32);
        let display = (total_width - 2.0 * margin.trunc(), total_height - 2.0 * margin.trunc());
        let (native, drawn) = if font.low_resolution {
            (Some((virtual_size.0 as u32, virtual_size.1 as u32)), (1.0, 1.0))
        } else {
            (None, texture)
        };
        let strip = |top: f32, height: f32| {
            [
                0,
                (top * drawn.1).round() as u32,
                (total_width * drawn.0).round() as u32,
                (height * drawn.1).round() as u32,
            ]
        };
        let resolution = if font.low_resolution {
            ((font.screen_scaling * window_scaling).floor() * burn_in_quality).trunc().max(1.0)
        } else {
            burn_in_quality
        };
        let burn_in = (
            ((virtual_size.0 * resolution).round() * scale).ceil() as u32,
            ((virtual_size.1 * resolution).round() * scale).ceil() as u32,
        );
        Self {
            virtual_size,
            capture: (capture.0.max(1), capture.1.max(1)),
            native,
            burn_in: (burn_in.0.clamp(1, limit), burn_in.1.clamp(1, limit)),
            origin: ((margin * drawn.0).round() as u32, ((margin + remainder + above) * drawn.1).round() as u32),
            area: ((display.0.max(0.0) * drawn.0) as u32, (display.1.max(0.0) * drawn.1) as u32),
            unit: drawn,
            margin: margin.trunc(),
            bar: bar.map(|(side, height)| {
                let top = match side {
                    BarSide::Top => menu_height,
                    BarSide::Bottom => total_height + remainder + menu_height,
                };
                strip(top, height)
            }),
            menu: menu.map(|height| strip(0.0, height)),
        }
    }

    /// The lines and columns of `cell` pixels that fit.
    pub fn grid(&self, cell: (u32, u32)) -> (usize, usize) {
        ((self.area.1 / cell.1.max(1)).max(1) as usize, (self.area.0 / cell.0.max(1)).max(1) as usize)
    }

    /// The size of the texture the grid is drawn into.
    pub fn drawn(&self) -> (u32, u32) {
        self.native.unwrap_or(self.capture)
    }

    /// The space panes share, in virtual pixels, for cells of `cell`
    /// pixels: a pane keeps room for a cell and its margins.
    pub fn space(&self, cell: (u32, u32)) -> Space {
        let minimum = |cell: u32, unit: f32| {
            PANE_MINIMUM.max(2.0 * self.margin.max(PANE_GAP) + (cell as f32 / unit).ceil()) as u32
        };
        Space {
            width: (self.area.0 as f32 / self.unit.0).round() as u32,
            height: (self.area.1 as f32 / self.unit.1).round() as u32,
            min_width: minimum(cell.0, self.unit.0),
            min_height: minimum(cell.1, self.unit.1),
        }
    }

    /// Where the pane at `rect` of `space` is drawn with cells of `cell`
    /// pixels. A pane alone fills the grid's area; beside other panes it
    /// keeps a margin from the lines between them, and its outer sides
    /// reach the texture's edges.
    pub fn place(&self, rect: Rect, space: Space, cell: (u32, u32)) -> Placement {
        let (start_x, end_x, clip_x, pad_x) = self.span(rect.x, rect.width, space.width, 0);
        let (start_y, end_y, clip_y, pad_y) = self.span(rect.y, rect.height, space.height, 1);
        let width = (end_x - pad_x.1).saturating_sub(start_x + pad_x.0);
        let height = (end_y - pad_y.1).saturating_sub(start_y + pad_y.0);
        Placement {
            clip: [clip_x.0, clip_y.0, clip_x.1 - clip_x.0, clip_y.1 - clip_y.0],
            origin: (start_x + pad_x.0, start_y + pad_y.0),
            size: (width, height),
            grid: ((height / cell.1.max(1)).max(1) as usize, (width / cell.0.max(1)).max(1) as usize),
        }
    }

    /// A line between panes at `rect` of `space`, reaching the texture's
    /// edges where it reaches the space's.
    pub fn line(&self, rect: Rect, space: Space) -> [u32; 4] {
        let (start_x, end_x, clip_x, _) = self.span(rect.x, rect.width, space.width, 0);
        let (start_y, end_y, clip_y, _) = self.span(rect.y, rect.height, space.height, 1);
        let (x, width) =
            if rect.width < space.width { (start_x, end_x - start_x) } else { (clip_x.0, clip_x.1 - clip_x.0) };
        let (y, height) =
            if rect.height < space.height { (start_y, end_y - start_y) } else { (clip_y.0, clip_y.1 - clip_y.0) };
        [x, y, width.max(1), height.max(1)]
    }

    /// The pane in virtual pixels at a point of the texture, if the point
    /// is in the space.
    pub fn to_space(&self, x: f32, y: f32) -> (i64, i64) {
        (
            ((x - self.origin.0 as f32) / self.unit.0).floor() as i64,
            ((y - self.origin.1 as f32) / self.unit.1).floor() as i64,
        )
    }

    /// Along `axis` (0 for x): where a span of `space` starts and ends in
    /// the texture, its clip, and the padding at each end.
    fn span(&self, start: u32, length: u32, space: u32, axis: usize) -> (u32, u32, (u32, u32), (u32, u32)) {
        let (origin, area, unit, edges) = if axis == 0 {
            (self.origin.0, self.area.0, self.unit.0, (0, self.drawn().0))
        } else {
            let edges = match self.bar {
                Some([_, top, _, height]) if top < self.origin.1 => (top + height, self.drawn().1),
                Some([_, top, ..]) => (0, top),
                None => (0, self.drawn().1),
            };
            (self.origin.1, self.area.1, self.unit.1, edges)
        };
        let at = |position: u32| {
            if position >= space { origin + area } else { origin + (position as f32 * unit).round() as u32 }
        };
        let (from, to) = (at(start), at(start + length));
        let margin = (self.margin.max(PANE_GAP) * unit).round() as u32;
        let first = start == 0;
        let last = start + length >= space;
        let clip = (if first { edges.0 } else { from }, if last { edges.1 } else { to });
        let pad = (if first { 0 } else { margin }, if last { 0 } else { margin });
        (from, to, clip, pad)
    }
}
