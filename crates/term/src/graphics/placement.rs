use super::image::Image;

/// The protocol an image came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Sixel,
    ITerm,
    Kitty,
}

/// An image shown on a screen, anchored to a cell.
#[derive(Debug, Clone)]
pub struct Placement {
    pub source: Source,
    pub image: Image,
    /// The Kitty image id, or the decode id of an iTerm image.
    pub id: u32,
    /// The Kitty placement id.
    pub placement_id: Option<u32>,
    /// The absolute row of the top-left cell, as in [`Point::row`]. Below
    /// zero only on a screen without scrollback.
    ///
    /// [`Point::row`]: crate::Point::row
    pub row: i64,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
    /// Pixel offset inside the top-left cell.
    pub offset: (u32, u32),
    /// Kitty's requested columns and rows; zero follows the image.
    pub cells: (u32, u32),
    /// Below zero draws under the text.
    pub z: i32,
    pub opacity: u8,
    /// Moves with the text; sixel display mode places images that don't.
    pub scrolling: bool,
    pub(crate) pending: Option<(u32, u32)>,
    pub(crate) created: u64,
}

impl Placement {
    pub(crate) fn new(source: Source, image: Image) -> Self {
        Self {
            source,
            image,
            id: 0,
            placement_id: None,
            row: 0,
            column: 0,
            rows: 0,
            columns: 0,
            offset: (0, 0),
            cells: (0, 0),
            z: -1000,
            opacity: u8::MAX,
            scrolling: true,
            pending: None,
            created: 0,
        }
    }

    /// The size the image is drawn at, in pixels.
    pub fn size(&self, cell: (u32, u32)) -> (f64, f64) {
        let (cell_width, cell_height) = (f64::from(cell.0), f64::from(cell.1));
        let (image_width, image_height) = (f64::from(self.image.width()), f64::from(self.image.height()));
        let (columns, rows) = (f64::from(self.cells.0), f64::from(self.cells.1));
        let width = if self.cells.0 > 0 {
            columns * cell_width - f64::from(self.offset.0.min(cell.0.saturating_sub(1)))
        } else {
            image_width
        };
        let height = if self.cells.1 > 0 {
            rows * cell_height - f64::from(self.offset.1.min(cell.1.saturating_sub(1)))
        } else {
            image_height
        };
        match self.cells {
            (1.., 0) => (width, width * image_height / image_width.max(1.0)),
            (0, 1..) => (height * image_width / image_height.max(1.0), height),
            _ => (width, height),
        }
    }

    /// Whether an iTerm image is still being decoded.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn bottom(&self) -> i64 {
        self.row.saturating_add(self.rows as i64)
    }

    pub(crate) fn fit_cells(&mut self, cell: (u32, u32)) {
        self.offset = (self.offset.0.min(cell.0 - 1), self.offset.1.min(cell.1 - 1));
        let (width, height) = self.size(cell);
        self.columns = ((width + f64::from(self.offset.0)) / f64::from(cell.0)).ceil() as usize;
        self.rows = ((height + f64::from(self.offset.1)) / f64::from(cell.1)).ceil() as usize;
    }

    /// Crops the rows scrolled past either edge of a region out of a
    /// Kitty image. False when the image can't be cropped.
    #[allow(clippy::cast_precision_loss)]
    fn clip_rows(&mut self, top: usize, bottom: usize, cell: (u32, u32)) -> bool {
        let count = top + bottom;
        let shown = self.size(cell).1;
        if self.source != Source::Kitty || count >= self.rows || shown <= 0.0 {
            return false;
        }
        let cell_height = f64::from(cell.1);
        let offset = f64::from(self.offset.1);
        let crop = if top > 0 {
            count as f64 * cell_height - offset
        } else {
            shown - shown.min((self.rows - count) as f64 * cell_height - offset)
        };
        let height = self.image.height();
        let source_crop = (f64::from(height) * crop / shown) as u32;
        if source_crop >= height {
            return false;
        }
        let y = if top > 0 { source_crop } else { 0 };
        self.image = self.image.crop(0, y, self.image.width(), height - source_crop);
        self.rows -= count;
        self.row += top as i64;
        if self.cells.1 > 0 {
            self.cells.1 = self.cells.1.saturating_sub(count as u32);
        }
        if top > 0 {
            self.offset.1 = 0;
        }
        true
    }
}

/// Which Kitty placements a delete command removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selector {
    /// Those on or below the screen's top row.
    Visible(i64),
    Image {
        id: u32,
        placement: Option<u32>,
    },
    Cell {
        column: usize,
        row: i64,
        z: Option<i32>,
    },
    Column(usize),
    Row(i64),
    Z(i32),
}

/// A screen's placements, lowest first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Placements {
    list: Vec<Placement>,
    created: u64,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Rect {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn united(self, other: Self) -> Self {
        if other.is_empty() {
            return self;
        }
        if self.is_empty() {
            return other;
        }
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// The parts of `self` outside `cut`.
    fn subtract(self, cut: Self, out: &mut Vec<Self>) {
        if cut.left >= self.right || cut.right <= self.left || cut.top >= self.bottom || cut.bottom <= self.top {
            out.push(self);
            return;
        }
        let top = cut.top.max(self.top);
        let bottom = cut.bottom.min(self.bottom);
        let pieces = [
            Self { bottom: top, ..self },
            Self { top: bottom, ..self },
            Self { top, bottom, right: cut.left.max(self.left), ..self },
            Self { top, bottom, left: cut.right.min(self.right), ..self },
        ];
        out.extend(pieces.into_iter().filter(|piece| !piece.is_empty()));
    }
}

fn covered(target: Rect, cover: &[Rect]) -> bool {
    let mut left = vec![target];
    let mut next = Vec::new();
    for &cut in cover {
        for piece in left.drain(..) {
            piece.subtract(cut, &mut next);
        }
        std::mem::swap(&mut left, &mut next);
        if left.is_empty() {
            return true;
        }
    }
    left.is_empty()
}

impl Placements {
    pub(crate) fn all(&self) -> &[Placement] {
        &self.list
    }

    pub(crate) fn contains(&self, source: Source, id: u32) -> bool {
        self.list.iter().any(|p| p.source == source && p.id == id)
    }

    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }

    /// Adds a placement above those it doesn't sort below. A Kitty
    /// placement replaces the one with its image and placement id, keeping
    /// that one's place among equals.
    pub(crate) fn add(&mut self, mut placement: Placement, cell: (u32, u32)) {
        self.created += 1;
        placement.created = self.created;
        if placement.source == Source::Kitty
            && placement.placement_id.is_some()
            && let Some(index) = self.list.iter().position(|p| {
                p.source == Source::Kitty && p.id == placement.id && p.placement_id == placement.placement_id
            })
        {
            placement.created = self.list.remove(index).created;
        }
        let kitty = placement.source == Source::Kitty;
        let index = self
            .list
            .iter()
            .position(|p| {
                placement.z < p.z
                    || (placement.z == p.z
                        && kitty
                        && p.source == Source::Kitty
                        && (placement.id, placement.created) < (p.id, p.created))
            })
            .unwrap_or(self.list.len());
        self.list.insert(index, placement);
        self.remove_covered(cell);
    }

    /// Drops sixel and iTerm images hidden under opaque ones drawn above them.
    fn remove_covered(&mut self, cell: (u32, u32)) {
        let mut cover = Vec::new();
        let mut index = self.list.len();
        while index > 0 {
            index -= 1;
            let p = &self.list[index];
            if p.source == Source::Kitty {
                continue;
            }
            let left = p.column as i64 * i64::from(cell.0);
            let top = p.row.saturating_mul(i64::from(cell.1));
            let rect = |(width, height): (u32, u32)| Rect {
                left,
                top,
                right: left + i64::from(width),
                bottom: top + i64::from(height),
            };
            let drawn = rect((p.image.width(), p.image.height()));
            let occupied = drawn.united(rect(p.pending.unwrap_or((0, 0))));
            if covered(occupied, &cover) {
                self.list.remove(index);
            } else if p.image.is_opaque() {
                cover.push(drawn);
            }
        }
    }

    /// Kitty placement spans and offsets for a new cell size.
    pub(crate) fn rescale(&mut self, cell: (u32, u32)) {
        for p in &mut self.list {
            if p.source == Source::Kitty {
                p.fit_cells(cell);
            }
        }
    }

    /// Shows a decoded iTerm image, or drops its placement.
    pub(crate) fn finish_decode(&mut self, id: u32, image: Option<Image>, cell: (u32, u32)) {
        let Some(index) = self.list.iter().position(|p| p.source == Source::ITerm && p.id == id) else {
            return;
        };
        match image {
            Some(image) => {
                self.list[index].image = image;
                self.list[index].pending = None;
                self.remove_covered(cell);
            }
            None => {
                self.list.remove(index);
            }
        }
    }

    pub(crate) fn remove_iterm(&mut self, id: u32) {
        self.list.retain(|p| p.source != Source::ITerm || p.id != id);
    }

    /// The whole screen scrolled by `n` rows, up when positive: every
    /// placement that moves with the text moves, and those scrolled past
    /// `floor` go away.
    pub(crate) fn scroll(&mut self, n: i64, floor: i64, kitty: bool) {
        self.list.retain_mut(|p| {
            if p.scrolling && (kitty || p.source != Source::Kitty) {
                p.row -= n;
                return p.bottom() > floor;
            }
            true
        });
    }

    /// Rows `top..=bottom` and columns `left..=right` scrolled by `n` rows,
    /// up when positive. Placements inside move, losing the rows scrolled
    /// out of the region, or go away when they can't be cropped.
    pub(crate) fn scroll_region(
        &mut self,
        n: i64,
        (top, bottom): (i64, i64),
        (left, right): (usize, usize),
        columns: usize,
        cell: (u32, u32),
        kitty: bool,
    ) {
        self.list.retain_mut(|p| {
            let inside = p.scrolling
                && (kitty || p.source != Source::Kitty)
                && p.row >= top
                && p.bottom() - 1 <= bottom
                && p.column >= left
                && (p.column + p.columns).min(columns).saturating_sub(1) <= right;
            if !inside {
                return true;
            }
            p.row -= n;
            let above = (top - p.row).max(0) as usize;
            let below = (p.bottom() - 1 - bottom).max(0) as usize;
            above + below == 0 || p.clip_rows(above, below, cell)
        });
    }

    /// Moves the placements starting at or below `row` down by `n` rows.
    pub(crate) fn shift_from(&mut self, row: i64, n: i64) {
        for p in &mut self.list {
            if p.row >= row || !p.scrolling {
                p.row += n;
            }
        }
    }

    /// Drops one scrolled-out placement to free memory: every one of image
    /// `kitty`, or else the one scrolled furthest. False when none was.
    pub(crate) fn remove_scrolled_out(&mut self, kitty: Option<u32>, top: i64) -> bool {
        let before = self.list.len();
        let gone = |p: &Placement| p.scrolling && p.bottom() <= top;
        match kitty {
            Some(id) => self.list.retain(|p| !(p.source == Source::Kitty && p.id == id && gone(p))),
            None => {
                if let Some(index) =
                    self.list.iter().enumerate().filter(|(_, p)| gone(p)).min_by_key(|(_, p)| p.row).map(|(i, _)| i)
                {
                    self.list.remove(index);
                }
            }
        }
        self.list.len() != before
    }

    pub(crate) fn remove(&mut self, selector: Selector) {
        self.list.retain(|p| {
            if p.source != Source::Kitty {
                return true;
            }
            let in_column = |column: usize| p.column <= column && column < p.column.saturating_add(p.columns);
            let in_row = |row: i64| p.row <= row && row < p.bottom();
            !match selector {
                Selector::Visible(top) => p.bottom() > top,
                Selector::Image { id, placement } => p.id == id && (placement.is_none() || p.placement_id == placement),
                Selector::Cell { column, row, z } => in_column(column) && in_row(row) && z.is_none_or(|z| p.z == z),
                Selector::Column(column) => in_column(column),
                Selector::Row(row) => in_row(row),
                Selector::Z(z) => p.z == z,
            }
        });
    }

    /// Drops the Kitty placements of `id`.
    pub(crate) fn remove_image(&mut self, id: u32) {
        self.remove(Selector::Image { id, placement: None });
    }

    /// Drops the placements entirely above `floor`.
    pub(crate) fn remove_above(&mut self, floor: i64) {
        self.list.retain(|p| p.bottom() > floor);
    }

    /// Drops the placements on or below row `top`.
    pub(crate) fn remove_visible(&mut self, top: i64) {
        self.list.retain(|p| p.bottom() <= top);
    }

    pub(crate) fn remove_newest(&mut self) {
        let newest = self.created;
        self.list.retain(|p| p.created != newest);
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&mut Placement) -> bool) {
        self.list.retain_mut(keep);
    }
}
