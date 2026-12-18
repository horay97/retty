mod image;
mod kitty;
mod placement;
mod sixel;

use std::collections::{HashSet, VecDeque};

use retty_vt::Params;

pub use image::{DecodeJob, Image};
pub(crate) use placement::Placements;
pub use placement::{Placement, Source};
pub(crate) use sixel::Sixel;

use crate::cell::Color;
use crate::codec::base64_decode;
use crate::modes::Modes;
use crate::osc::number;
use crate::terminal::{Margins, Terminal};

const QUOTA: u64 = 320 * 1024 * 1024;
const MAX_QUEUED_DECODES: usize = 128;
const MAX_DECODE_BYTES: usize = 64 * 1024 * 1024;
const MAX_INLINE_SIDE: u32 = 4096;
const MAX_INLINE_PIXELS: u64 = 4 * 1024 * 1024;

/// Where the cursor goes after an image is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    None,
    /// Past the image's right edge on its last row, or to the next line.
    After,
    /// To the start of the line below the image.
    NextLine,
}

/// Image data and decoding that outlive a single placement.
#[derive(Debug, Clone, Default)]
pub(crate) struct Graphics {
    pub(crate) kitty: kitty::Store,
    queue: VecDeque<DecodeJob>,
    decoding: Vec<(u32, usize)>,
    decode_bytes: usize,
    next_decode: u32,
}

impl Terminal {
    pub(crate) fn begin_sixel(&mut self, params: &Params) {
        self.strings.sixel = Some(Box::new(Sixel::new(params.get(1) == 1)));
    }

    pub(crate) fn put_sixel(&mut self, data: &[u8]) {
        if let Some(sixel) = self.strings.sixel.as_deref_mut() {
            for &byte in data.iter().filter(|&&byte| byte >= 0x21) {
                sixel.put(byte);
            }
        }
    }

    pub(crate) fn end_sixel(&mut self) {
        let Some(image) = self.strings.sixel.take().and_then(|sixel| sixel.finish()) else { return };
        let scrolling = !self.modes.contains(Modes::SIXEL_DISPLAY);
        let mut placement = Placement::new(Source::Sixel, image);
        placement.scrolling = scrolling;
        let (origin, motion) = if scrolling { (None, Motion::NextLine) } else { (Some((0, 0)), Motion::None) };
        if self.place(placement, origin, motion, true) && !self.enforce_quota() {
            self.screen_mut().placements.remove_newest();
        }
    }

    /// OSC 1337 `File=` and `ReportCellSize`.
    pub(crate) fn iterm_image(&mut self, value: &str) {
        let (cell_width, cell_height) = self.cell_pixels;
        if cell_width == 0 || cell_height == 0 {
            return;
        }
        if value == "ReportCellSize" {
            let scale = self.pixel_scale;
            let (height, width) = (f64::from(cell_height) / scale, f64::from(cell_width) / scale);
            self.reply(format!("\x1b]1337;ReportCellSize={height:.2};{width:.2};{scale:.2}\x07"));
            return;
        }
        let Some((arguments, payload)) = value.strip_prefix("File=").and_then(|rest| rest.split_once(':')) else {
            return;
        };
        let (mut inline, mut keep_aspect, mut move_cursor) = (false, true, true);
        let (mut width, mut height) = (0, 0);
        for argument in arguments.split(';') {
            let Some((key, value)) = argument.split_once('=') else { continue };
            match key {
                "inline" => inline = value == "1",
                "preserveAspectRatio" => keep_aspect = value != "0",
                "doNotMoveCursor" => move_cursor = value != "1",
                "width" | "height" if value != "auto" => {
                    let horizontal = key == "width";
                    let (cell, count) =
                        if horizontal { (cell_width, self.columns()) } else { (cell_height, self.lines()) };
                    let (amount, unit) = match (value.strip_suffix('%'), value.strip_suffix("px")) {
                        (Some(amount), _) => (amount, u64::from(cell) * count as u64),
                        (None, Some(amount)) => (amount, 100),
                        (None, None) => (value, u64::from(cell) * 100),
                    };
                    let Some(amount) = number(amount, MAX_INLINE_SIDE).filter(|&amount| amount > 0) else { return };
                    let size = u64::from(amount) * unit / 100;
                    if !(1..=u64::from(MAX_INLINE_SIDE)).contains(&size) {
                        return;
                    }
                    *if horizontal { &mut width } else { &mut height } = size as u32;
                }
                _ => {}
            }
        }
        if !inline {
            return;
        }
        let Some(data) = base64_decode(payload.as_bytes()).filter(|data| !data.is_empty()) else { return };
        self.place_inline(data, (width, height), keep_aspect, move_cursor);
    }

    fn place_inline(&mut self, data: Vec<u8>, (width, height): (u32, u32), keep_aspect: bool, move_cursor: bool) {
        let graphics = &self.graphics;
        if graphics.queue.len() >= MAX_QUEUED_DECODES || graphics.decode_bytes + data.len() > MAX_DECODE_BYTES {
            return;
        }
        let Some((original_width, original_height)) = image::image_size(&data) else { return };
        if !image::fits(original_width, original_height) {
            return;
        }
        let (original_width, original_height) = (u64::from(original_width), u64::from(original_height));
        let (requested_width, requested_height) = (u64::from(width), u64::from(height));
        let mut size = (
            if width > 0 { requested_width } else { original_width },
            if height > 0 { requested_height } else { original_height },
        );
        if keep_aspect {
            match (width > 0, height > 0) {
                (true, true) => {
                    let scaled_width = requested_height * original_width / original_height;
                    size = if scaled_width <= requested_width {
                        (scaled_width, requested_height)
                    } else {
                        (requested_width, requested_width * original_height / original_width)
                    };
                }
                (true, false) => {
                    size.1 = rounded(original_height * requested_width, original_width);
                }
                (false, true) => {
                    size.0 = rounded(original_width * requested_height, original_height);
                }
                (false, false) => {}
            }
        }
        if size.0 == 0
            || size.1 == 0
            || size.0 > u64::from(MAX_INLINE_SIDE)
            || size.1 > u64::from(MAX_INLINE_SIDE)
            || size.0 * size.1 > MAX_INLINE_PIXELS
        {
            return;
        }
        let size = (size.0 as u32, size.1 as u32);
        self.graphics.next_decode = self.graphics.next_decode.wrapping_add(1);
        let id = self.graphics.next_decode;
        let mut placement = Placement::new(Source::ITerm, Image::new(1, 1, vec![0; 4]));
        placement.id = id;
        placement.pending = Some(size);
        let motion = if move_cursor { Motion::After } else { Motion::None };
        if !self.place(placement, None, motion, true) {
            return;
        }
        self.graphics.decode_bytes += data.len();
        self.graphics.queue.push_back(DecodeJob { id, data: data.into(), width: size.0, height: size.1 });
    }

    /// The next inline image to decode, off the terminal's thread. Hand
    /// the result to [`Terminal::finish_decode`].
    pub fn next_decode_job(&mut self) -> Option<DecodeJob> {
        while let Some(job) = self.graphics.queue.pop_front() {
            if self.screens.iter().any(|screen| screen.placements.contains(Source::ITerm, job.id)) {
                self.graphics.decoding.push((job.id, job.data.len()));
                return Some(job);
            }
            self.graphics.decode_bytes -= job.data.len();
        }
        None
    }

    /// Shows a decoded inline image, or drops its placement when decoding
    /// failed or the image doesn't fit in the memory left for images.
    pub fn finish_decode(&mut self, id: u32, image: Option<Image>) {
        if let Some(index) = self.graphics.decoding.iter().position(|&(job, _)| job == id) {
            self.graphics.decode_bytes -= self.graphics.decoding.swap_remove(index).1;
        }
        let Some(screen) = (0..2).find(|&index| self.screens[index].placements.contains(Source::ITerm, id)) else {
            return;
        };
        let cell = self.cell_pixels;
        self.screens[screen].placements.finish_decode(id, image, cell);
        if !self.enforce_quota() {
            self.screens[screen].placements.remove_iterm(id);
        }
    }

    /// Places an image at `origin`, a screen row and column, or at the
    /// cursor. False when the cell size is still unknown.
    pub(crate) fn place(
        &mut self,
        mut placement: Placement,
        origin: Option<(usize, usize)>,
        motion: Motion,
        erase: bool,
    ) -> bool {
        let cell = self.cell_pixels;
        if cell.0 == 0 || cell.1 == 0 {
            return false;
        }
        let screen = self.screen();
        let cursor = &screen.cursor;
        let (y, x) = origin.unwrap_or((cursor.y, cursor.x + usize::from(cursor.pending_wrap)));
        placement.row = screen.top() as i64 + y as i64;
        placement.column = x;
        match placement.pending {
            Some((width, height)) => {
                placement.columns = width.div_ceil(cell.0) as usize;
                placement.rows = height.div_ceil(cell.1) as usize;
            }
            None => placement.fit_cells(cell),
        }
        let (rows, columns, scrolling) = (placement.rows, placement.columns, placement.scrolling);
        if erase {
            self.erase_block(y, x, rows, columns);
        }
        self.screen_mut().placements.add(placement, cell);
        if motion != Motion::None && scrolling {
            self.move_past_image(x, rows, columns, motion == Motion::NextLine);
        }
        true
    }

    fn erase_block(&mut self, y: usize, x: usize, rows: usize, columns: usize) {
        let (lines, width) = (self.lines(), self.columns());
        let end = x.saturating_add(columns).min(width);
        if x >= end {
            return;
        }
        let grid = &mut self.screen_mut().grid;
        for row in y..y.saturating_add(rows).min(lines) {
            grid.row_mut(row).erase(x..end, width, Color::Default);
        }
    }

    /// Moves the cursor past an image, scrolling at most one screen
    /// beyond the bottom of the scroll region however tall it claims to be.
    fn move_past_image(&mut self, x: usize, rows: usize, columns: usize, next_line: bool) {
        let (lines, width) = (self.lines(), self.columns());
        let target = x.saturating_add(columns);
        let wraps = next_line || target >= width;
        let requested = rows.saturating_sub(1).saturating_add(usize::from(wraps));
        let Margins { top, bottom, left, right } = self.margins;
        let cursor = &self.screen().cursor;
        let to_bottom = if (top..=bottom).contains(&cursor.y) && (left..=right).contains(&cursor.x) {
            bottom - cursor.y
        } else {
            0
        };
        for _ in 0..requested.min(to_bottom + lines) {
            self.index();
        }
        let cursor = &mut self.screen_mut().cursor;
        cursor.pending_wrap = false;
        cursor.x = if wraps { 0 } else { target.min(width - 1) };
    }

    /// Frees image memory until what images hold fits the quota: the oldest
    /// stored Kitty images first, then images scrolled out of view. False
    /// when only visible images are left and they still don't fit.
    pub(crate) fn enforce_quota(&mut self) -> bool {
        while self.held_bytes() > QUOTA {
            if let Some((screen, id)) = self.graphics.kitty.evict_oldest() {
                let top = self.screens[screen].top() as i64;
                self.screens[screen].placements.remove_scrolled_out(Some(id), top);
            } else if !self.screens.iter_mut().any(|screen| {
                let top = screen.top() as i64;
                screen.placements.remove_scrolled_out(None, top)
            }) {
                return false;
            }
        }
        true
    }

    fn held_bytes(&self) -> u64 {
        let mut seen = HashSet::new();
        let placed = self.screens.iter().flat_map(|screen| screen.placements.all()).map(|p| &p.image);
        self.graphics.kitty.images().chain(placed).filter(|image| seen.insert(image.key())).map(Image::bytes).sum()
    }

    /// Forgets the Kitty images of a screen that no placement shows.
    pub(crate) fn free_unplaced_images(&mut self, screen: usize) {
        let unplaced: Vec<u32> = self
            .graphics
            .kitty
            .ids(screen)
            .filter(|&id| !self.screens[screen].placements.contains(Source::Kitty, id))
            .collect();
        for id in unplaced {
            self.graphics.kitty.free(screen, id);
        }
    }

    /// Sets the device pixels per logical pixel that `ReportCellSize`
    /// divides the cell size by.
    pub fn set_pixel_scale(&mut self, scale: f64) {
        if scale > 0.0 {
            self.pixel_scale = scale;
        }
    }

    pub(crate) fn report_graphics_attribute(&mut self, item: u16, action: u16) {
        if action != 1 && action != 4 {
            return;
        }
        match item {
            1 => self.reply(format!("\x1b[?1;0;{}S", sixel::MAX_COLORS)),
            2 => self.reply(format!("\x1b[?2;0;{0};{0}S", sixel::MAX_SIZE)),
            _ => {}
        }
    }
}

/// `numerator / denominator` rounded to the nearest whole number, at least 1.
fn rounded(numerator: u64, denominator: u64) -> u64 {
    ((2 * numerator + denominator) / (2 * denominator)).max(1)
}
