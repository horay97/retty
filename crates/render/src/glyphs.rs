use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use retty_font::{Atlas, Bitmap, Decorations, Fonts, Line, Shaped, Sprite, Variant, draw_decorations, draw_sprite};
use retty_terminal::Underline;

use crate::{FrameCell, ShapedCell, Style, Text};

/// The atlas has no room left for another glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

/// The atlas entries that draw a cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CellGlyphs {
    /// The text and its lines, drawn in the cell's foreground.
    pub text: Option<usize>,
    /// An underline in its own color, drawn under the text.
    pub underline: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    text: Text,
    variant: Variant,
    decorations: Decorations,
    columns: u8,
}

type Runs = HashMap<Box<str>, Vec<Option<ShapedCell>>, foldhash::fast::FixedState>;

/// The runs kept for a variant before they are dropped to start again.
const RUNS: usize = 4096;

/// Which procedurally drawn characters replace the font's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprites {
    pub geometric: bool,
    pub powerline: bool,
}

impl Default for Sprites {
    fn default() -> Self {
        Self { geometric: true, powerline: true }
    }
}

/// The glyphs of a terminal's cells, drawn once each into an atlas.
#[derive(Debug)]
pub struct Glyphs {
    fonts: Fonts,
    atlas: Atlas,
    entries: HashMap<Key, Option<usize>, foldhash::fast::FixedState>,
    /// Runs shaped so far, by variant and labelling, then text.
    runs: HashMap<(Variant, bool), Runs, foldhash::fast::FixedState>,
    /// One of each cell runs have shaped, shared by the runs that draw it.
    shaped: HashSet<Arc<Shaped>, foldhash::fast::FixedState>,
    antialias: bool,
    variants: bool,
    sprites: Sprites,
    generation: u64,
}

fn next_generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Glyphs {
    pub fn new(fonts: Fonts, antialias: bool, sprites: Sprites) -> Self {
        let metrics = fonts.metrics();
        let atlas = Atlas::new(metrics.cell_width, metrics.cell_height);
        Self {
            fonts,
            atlas,
            entries: HashMap::default(),
            runs: HashMap::default(),
            shaped: HashSet::default(),
            antialias,
            variants: true,
            sprites,
            generation: next_generation(),
        }
    }

    /// Draws bold and italic text with the bold and italic faces, or with
    /// the regular face when not `enabled`, as pixel fonts are.
    pub fn set_variants(&mut self, enabled: bool) {
        if self.variants != enabled {
            self.variants = enabled;
            self.reset(self.atlas.allow_large());
        }
    }

    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// Shapes the runs of text in `row` together, so that the cells a
    /// font's ligature or contextual alternate covers draw it. Runs break
    /// where the glyphs' look changes, but not their background, at the
    /// `cursor` and between letters that would join as prose does. Every
    /// cell of a run becomes a `label`, drawn thinner, for the status bar.
    pub(crate) fn shape_row(&mut self, row: &mut [FrameCell], cursor: Option<usize>, label: bool) {
        if !self.antialias {
            return;
        }
        let shapes =
            |cell: &FrameCell| cell.width == 1 && matches!(cell.text, Text::Char(c) if Sprite::of(c).is_none());
        let joins = |a: &FrameCell, b: &FrameCell| {
            shapes(b)
                && (a.fg, a.style, a.underline, a.underline_color) == (b.fg, b.style, b.underline, b.underline_color)
                && !matches!(
                    (&a.text, &b.text),
                    (Text::Char('f'), Text::Char('i' | 'l')) | (Text::Char('s'), Text::Char('t'))
                )
        };
        let mut text = String::new();
        let mut start = 0;
        while start < row.len() {
            if !shapes(&row[start]) {
                start += 1;
                continue;
            }
            let mut end = start + 1;
            while end < row.len() && cursor != Some(end) && cursor != Some(start) && joins(&row[end - 1], &row[end]) {
                end += 1;
            }
            let run = &mut row[start..end];
            start = end;
            if run.len() == 1 && !label {
                continue;
            }
            text.clear();
            text.extend(run.iter().filter_map(|cell| if let Text::Char(c) = cell.text { Some(c) } else { None }));
            let variant = self.variant(run[0].style);
            let runs = self.runs.entry((variant, label)).or_default();
            if !runs.contains_key(text.as_str()) {
                if runs.len() >= RUNS {
                    runs.clear();
                }
                let shared = &mut self.shaped;
                let cells = self.fonts.shape_run(&text, variant, label).into_iter().map(|cell| {
                    cell.map(|cell| {
                        ShapedCell(shared.get(&cell).cloned().unwrap_or_else(|| {
                            let cell = Arc::new(cell);
                            shared.insert(Arc::clone(&cell));
                            cell
                        }))
                    })
                });
                runs.insert(text.as_str().into(), cells.collect());
            }
            for (cell, shaped) in run.iter_mut().zip(&runs[text.as_str()]) {
                if let Some(shaped) = shaped {
                    cell.text = Text::Shaped(shaped.clone());
                }
            }
        }
    }

    fn variant(&self, style: Style) -> Variant {
        Variant {
            bold: self.variants && style.contains(Style::BOLD),
            italic: self.variants && style.contains(Style::ITALIC),
        }
    }

    pub fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    pub fn atlas_mut(&mut self) -> &mut Atlas {
        &mut self.atlas
    }

    /// Starts again with an empty atlas, which may grow past its usual
    /// limit when `allow_large`.
    pub fn reset(&mut self, allow_large: bool) {
        let metrics = self.fonts.metrics();
        self.atlas = Atlas::new(metrics.cell_width, metrics.cell_height);
        self.atlas.set_allow_large(allow_large);
        self.entries.clear();
        self.generation = next_generation();
    }

    /// Identifies the atlas: it changes whenever entries are dropped, so
    /// anything that kept an entry index must look it up again.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Finds or draws the glyphs of `cell`.
    ///
    /// # Errors
    ///
    /// Returns [`Full`] when a glyph does not fit in the atlas.
    pub fn cell(&mut self, cell: &FrameCell) -> Result<CellGlyphs, Full> {
        if cell.width == 0 {
            return Ok(CellGlyphs::default());
        }
        let variant = self.variant(cell.style);
        let underline = line(cell.underline);
        let apart = underline != Line::None && cell.underline_color != cell.fg;
        let decorations = Decorations {
            underline: if apart { Line::None } else { underline },
            strike: cell.style.contains(Style::STRIKE),
            overline: cell.style.contains(Style::OVERLINE),
        };
        let columns = cell.width;
        let text = self.entry(Key { text: cell.text.clone(), variant, decorations, columns })?;
        let underline = if apart {
            let decorations = Decorations { underline, ..Decorations::default() };
            self.entry(Key { text: Text::None, variant: Variant::default(), decorations, columns })?
        } else {
            None
        };
        Ok(CellGlyphs { text, underline })
    }

    fn entry(&mut self, key: Key) -> Result<Option<usize>, Full> {
        if key.text == Text::None && key.decorations.is_empty() {
            return Ok(None);
        }
        if let Some(&entry) = self.entries.get(&key) {
            return Ok(entry);
        }
        let entry = self.draw(&key)?;
        self.entries.insert(key, entry);
        Ok(entry)
    }

    fn draw(&mut self, key: &Key) -> Result<Option<usize>, Full> {
        let metrics = self.fonts.metrics();
        let (width, height) = self.atlas.slot(key.columns);
        let glyph_width = metrics.cell_width * u32::from(key.columns);
        let sprite = match key.text {
            Text::Char(c) => self.sprite(c, glyph_width, metrics.cell_height, key.variant.bold),
            _ => None,
        };
        let (mut mask, color, has_mask) = match (&key.text, sprite) {
            (_, Some(sprite)) => (into_slot(&sprite, width, height), None, true),
            (Text::None, None) => (Bitmap::new(width, height), None, false),
            (Text::Char(c), None) => self.text(c.encode_utf8(&mut [0; 4]), key.variant, width, height),
            (Text::Cluster(text), None) => self.text(text, key.variant, width, height),
            (Text::Shaped(shaped), None) => match self.fonts.render_shaped(shaped, self.antialias, width, height) {
                Some(rendered) => (rendered.mask, rendered.color, rendered.has_mask),
                None => (Bitmap::new(width, height), None, false),
            },
        };
        if !key.decorations.is_empty() {
            draw_decorations(&mut mask, glyph_width, &metrics, key.decorations, self.antialias);
        }
        let has_mask = has_mask || !key.decorations.is_empty();
        self.atlas.insert(&mask, color.as_ref(), has_mask).map(Some).ok_or(Full)
    }

    fn sprite(&self, c: char, width: u32, height: u32, bold: bool) -> Option<Bitmap> {
        let enabled = match Sprite::of(c)? {
            Sprite::Geometric => self.sprites.geometric,
            Sprite::Braille => true,
            Sprite::Powerline => self.sprites.powerline,
        };
        enabled.then(|| draw_sprite(c, width, height, bold, self.antialias)).flatten()
    }

    fn text(
        &mut self,
        text: &str,
        variant: Variant,
        width: u32,
        height: u32,
    ) -> (Bitmap, Option<retty_font::ColorBitmap>, bool) {
        match self.fonts.render(text, variant, self.antialias, width, height) {
            Some(rendered) => (rendered.mask, rendered.color, rendered.has_mask),
            None => (Bitmap::new(width, height), None, false),
        }
    }
}

fn line(underline: Underline) -> Line {
    match underline {
        Underline::None => Line::None,
        Underline::Single => Line::Single,
        Underline::Double => Line::Double,
        Underline::Curly => Line::Curly,
        Underline::Dotted => Line::Dotted,
        Underline::Dashed => Line::Dashed,
    }
}

fn into_slot(bitmap: &Bitmap, width: u32, height: u32) -> Bitmap {
    let mut slot = Bitmap::new(width, height);
    let columns = bitmap.width.min(width) as usize;
    for y in 0..bitmap.height.min(height) as usize {
        let from = y * bitmap.width as usize;
        let to = y * width as usize;
        slot.data[to..to + columns].copy_from_slice(&bitmap.data[from..from + columns]);
    }
    slot
}
