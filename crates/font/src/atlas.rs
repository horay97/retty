use crate::{Bitmap, ColorBitmap};

/// Glyph slots an atlas starts with room for.
const TARGET_SLOTS: f64 = 1024.0;
const MIN_SIDE: u32 = 1024;
const SOFT_MAX_SIDE: u32 = 4096;
const MAX_SIDE: u32 = 8192;
const MIN_COLOR_SIDE: u32 = 256;

/// A rectangle of an atlas, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    fn union(self, other: Region) -> Region {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Region { x, y, width: right - x, height: bottom - y }
    }
}

/// Where a glyph is: its coverage slot, and its color pixels if it has any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub mask: Region,
    pub color: Option<Region>,
    /// Whether the coverage slot holds anything to draw.
    pub has_mask: bool,
}

#[derive(Debug, Default)]
struct Plane {
    side: u32,
    channels: u32,
    pixels: Vec<u8>,
    next: (u32, u32),
    dirty: Option<Region>,
}

impl Plane {
    fn new(side: u32, channels: u32) -> Self {
        Self { side, channels, pixels: vec![0; (side * side * channels) as usize], next: (0, 0), dirty: None }
    }

    /// Where the next slot of `width` × `height` goes on the current shelf
    /// or the one below, if it fits.
    fn place(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        let (mut x, mut y) = self.next;
        if x + width > self.side {
            (x, y) = (0, y + height);
        }
        (width <= self.side && y + height <= self.side).then_some((x, y))
    }

    fn write(&mut self, region: Region, data: &[u8]) {
        let row = (region.width * self.channels) as usize;
        for (k, line) in data.chunks_exact(row).take(region.height as usize).enumerate() {
            let start = (((region.y as usize + k) * self.side as usize) + region.x as usize) * self.channels as usize;
            self.pixels[start..start + row].copy_from_slice(line);
        }
        self.next = (region.x + region.width, region.y);
        self.dirty = Some(self.dirty.map_or(region, |dirty| dirty.union(region)));
    }
}

/// Packs glyph bitmaps into a coverage texture and, once a color glyph
/// arrives, a color texture. Slots are one cell high and as wide as the
/// glyph's columns plus a third of a cell for overhang, on shelves. A full
/// atlas grows by half up to 4096 pixels a side, or 8192 once large
/// atlases are allowed; past that an insert fails and the caller resets.
#[derive(Debug)]
pub struct Atlas {
    cell: (u32, u32),
    allow_large: bool,
    mask: Plane,
    color: Plane,
    entries: Vec<Entry>,
}

impl Atlas {
    pub fn new(cell_width: u32, cell_height: u32) -> Self {
        let cell = (cell_width.max(1), cell_height.max(1));
        let slot = f64::from(cell.0 + cell.0 / 3) * f64::from(cell.1);
        let side = ((TARGET_SLOTS * slot).sqrt().ceil() as u32).clamp(MIN_SIDE, MAX_SIDE);
        Self { cell, allow_large: false, mask: Plane::new(side, 1), color: Plane::default(), entries: Vec::new() }
    }

    pub fn cell(&self) -> (u32, u32) {
        self.cell
    }

    /// The size of the slot for a glyph `columns` cells wide.
    pub fn slot(&self, columns: u8) -> (u32, u32) {
        (u32::from(columns.max(1)) * self.cell.0 + self.cell.0 / 3, self.cell.1)
    }

    pub fn allow_large(&self) -> bool {
        self.allow_large
    }

    pub fn set_allow_large(&mut self, allow: bool) {
        self.allow_large = allow;
    }

    fn limit(&self) -> u32 {
        if self.allow_large { MAX_SIDE } else { SOFT_MAX_SIDE }
    }

    /// The side of the coverage texture, one byte per pixel.
    pub fn size(&self) -> u32 {
        self.mask.side
    }

    pub fn pixels(&self) -> &[u8] {
        &self.mask.pixels
    }

    /// The side of the color texture, premultiplied RGBA; 0 until a color
    /// glyph is stored.
    pub fn color_size(&self) -> u32 {
        self.color.side
    }

    pub fn color_pixels(&self) -> &[u8] {
        &self.color.pixels
    }

    /// The part of the coverage texture changed since the last call.
    pub fn take_dirty(&mut self) -> Option<Region> {
        self.mask.dirty.take()
    }

    pub fn take_color_dirty(&mut self) -> Option<Region> {
        self.color.dirty.take()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry(&self, index: usize) -> Entry {
        self.entries[index]
    }

    /// Stores a glyph: `mask` is its coverage, a slot in size, and `color`
    /// its color pixels in the same size. Returns its index, or None when
    /// the atlas is full.
    pub fn insert(&mut self, mask: &Bitmap, color: Option<&ColorBitmap>, has_mask: bool) -> Option<usize> {
        let (width, height) = (mask.width, mask.height);
        let (x, y) = loop {
            if let Some(place) = self.mask.place(width, height) {
                break place;
            }
            if !self.grow() {
                return None;
            }
        };
        let color = match color {
            Some(color) => Some(self.insert_color(color)?),
            None => None,
        };
        let region = Region { x, y, width, height };
        self.mask.write(region, &mask.data);
        self.entries.push(Entry { mask: region, color, has_mask });
        Some(self.entries.len() - 1)
    }

    /// Moves every slot, in order, into a texture half as large again.
    fn grow(&mut self) -> bool {
        let limit = self.limit();
        if self.mask.side >= limit {
            return false;
        }
        let side = limit.min((self.mask.side * 3 / 2).max(2 * self.cell.0 + self.cell.0 / 3));
        let old = std::mem::replace(&mut self.mask, Plane::new(side, 1));
        let mut moved = Vec::new();
        for entry in &mut self.entries {
            let (width, height) = (entry.mask.width, entry.mask.height);
            let (x, y) = self.mask.place(width, height).expect("a larger atlas holds every slot");
            moved.clear();
            for k in 0..height {
                let start = ((entry.mask.y + k) * old.side + entry.mask.x) as usize;
                moved.extend_from_slice(&old.pixels[start..start + width as usize]);
            }
            entry.mask = Region { x, y, width, height };
            self.mask.write(entry.mask, &moved);
        }
        self.mask.dirty = Some(Region { x: 0, y: 0, width: side, height: side });
        true
    }

    fn insert_color(&mut self, image: &ColorBitmap) -> Option<Region> {
        let (width, height) = (image.width, image.height);
        let (mut x, mut y) = self.color.next;
        if self.color.side > 0 && x + width > self.color.side {
            (x, y) = (0, y + height);
        }
        let mut side = self.color.side.max(MIN_COLOR_SIDE);
        while side < width || side < y + height {
            if side >= self.limit() {
                return None;
            }
            side = self.limit().min(side * 2);
        }
        if side != self.color.side {
            let old = std::mem::replace(&mut self.color, Plane::new(side, 4));
            let row = (old.side * 4) as usize;
            for k in 0..old.side as usize {
                let start = k * side as usize * 4;
                self.color.pixels[start..start + row].copy_from_slice(&old.pixels[k * row..(k + 1) * row]);
            }
            self.color.dirty = Some(Region { x: 0, y: 0, width: side, height: side });
        }
        let region = Region { x, y, width, height };
        self.color.write(region, &image.data);
        Some(region)
    }
}
