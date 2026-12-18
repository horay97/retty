use harfrust::{Buffer, Direction, GlyphId, ShapeOptions, ShapePlan, ShaperFont};
use read_fonts::model::glyph::bitmap::{BitmapSource, Pixels};
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use tiny_skia::{FillRule, FilterQuality, IntSize, Mask, PathBuilder, Pixmap, PixmapPaint, Transform};
use zeno::{Point, Verb};

use crate::fonts::{Face, Fonts, Variant};
use crate::{Bitmap, ColorBitmap};

/// A grapheme cluster drawn into an atlas slot: coverage for text drawn in
/// the cell's color, and the pixels of color glyphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub mask: Bitmap,
    pub color: Option<ColorBitmap>,
    /// False when only color glyphs were drawn.
    pub has_mask: bool,
}

struct Placed {
    glyph: GlyphId,
    x: f32,
    y: f32,
    /// The byte its cluster starts at in the text shaped.
    cluster: u32,
    /// Its x from where its cluster's pen started.
    dx: f32,
}

impl Placed {
    fn at(glyph: GlyphId, x: f32, y: f32) -> Self {
        Self { glyph, x, y, cluster: 0, dx: 0.0 }
    }
}

/// What a cell of a shaped run draws: its character's own glyph where
/// shaping left it alone, and the glyphs shaping changed that reach into
/// the cell, clipped to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Shaped {
    /// The character the cell holds.
    pub text: char,
    face: usize,
    label: bool,
    nominal: Option<GlyphId>,
    /// Glyphs with their pens in 1/64 pixels: x from the cell's left edge,
    /// y up from the baseline.
    changed: Vec<(GlyphId, i32, i32)>,
}

impl Fonts {
    /// Shapes `text`, a character a cell, in the primary face of `variant`,
    /// and returns what each cell draws: `None` for a cell that draws as
    /// its character alone does. Every cell is returned for a status bar
    /// `label`, which draws thinner. Empty when the face lacks a character
    /// or has color glyphs.
    pub fn shape_run(&mut self, text: &str, variant: Variant, label: bool) -> Vec<Option<Shaped>> {
        let Some(face) = self.primary(variant) else { return Vec::new() };
        if self.faces[face].color || !self.faces[face].covers_all(text) {
            return Vec::new();
        }
        let glyphs = self.shape(face, text, &mut 0.0);
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let cell_of = |cluster: u32| chars.partition_point(|&(offset, _)| offset <= cluster as usize).saturating_sub(1);
        let mut own: Vec<Vec<&Placed>> = vec![Vec::new(); chars.len()];
        for placed in &glyphs {
            own[cell_of(placed.cluster)].push(placed);
        }
        let face_ref = &self.faces[face];
        let font = &face_ref.font;
        let metrics = font.glyph_metrics();
        let scale = self.size() / f32::from(font.units_per_em().max(1));
        let width = self.metrics().cell_width as f32;
        let pad = 1.0 + self.metrics().line_width + face_ref.skew.abs() * self.metrics().cell_height as f32;
        let nominal: Vec<Option<GlyphId>> = own
            .iter()
            .zip(&chars)
            .map(|(glyphs, &(_, c))| match glyphs[..] {
                [placed]
                    if placed.dx == 0.0 && placed.y == 0.0 && font.charmap().map_unicode(c) == Some(placed.glyph) =>
                {
                    Some(placed.glyph)
                }
                _ => None,
            })
            .collect();
        let mut changed: Vec<Vec<(GlyphId, i32, i32)>> = vec![Vec::new(); chars.len()];
        for (cell, glyphs) in own.iter().enumerate() {
            if nominal[cell].is_some() {
                continue;
            }
            for placed in glyphs {
                let x = cell as f32 * width + placed.dx;
                let Some(extents) = metrics.extents(placed.glyph) else {
                    changed[cell].push((
                        placed.glyph,
                        (placed.dx * 64.0).round() as i32,
                        (placed.y * 64.0).round() as i32,
                    ));
                    continue;
                };
                if extents.width <= 0.0 {
                    continue;
                }
                let left = x + extents.x_bearing * scale - pad;
                let right = x + (extents.x_bearing + extents.width) * scale + pad;
                let first = (left / width).floor().max(0.0) as usize;
                let last = ((right / width).floor() as usize).min(chars.len() - 1);
                for (into, pieces) in changed.iter_mut().enumerate().take(last + 1).skip(first) {
                    let dx = x - into as f32 * width;
                    pieces.push((placed.glyph, (dx * 64.0).round() as i32, (placed.y * 64.0).round() as i32));
                }
            }
        }
        chars
            .iter()
            .zip(nominal)
            .zip(changed)
            .map(|((&(_, text), nominal), changed)| {
                (label || nominal.is_none() || !changed.is_empty()).then_some(Shaped {
                    text,
                    face,
                    label,
                    nominal,
                    changed,
                })
            })
            .collect()
    }

    /// Draws a cell of a shaped run with its pen at the left edge of a
    /// `width` × `height` slot and its baseline at the cell's.
    pub fn render_shaped(&mut self, shaped: &Shaped, antialias: bool, width: u32, height: u32) -> Option<Rendered> {
        let smooth = antialias && !shaped.label;
        let pieces: Vec<(usize, Placed)> = shaped
            .changed
            .iter()
            .map(|&(glyph, x, y)| (shaped.face, Placed::at(glyph, x as f32 / 64.0, y as f32 / 64.0)))
            .collect();
        let mut rendered = self.draw(&pieces, antialias, smooth, width, height)?;
        let cell = (self.metrics().cell_width as usize).min(width as usize);
        for row in rendered.mask.data.chunks_mut(width as usize) {
            row[cell..].fill(0);
        }
        if let Some(glyph) = shaped.nominal {
            let own = self.draw(&[(shaped.face, Placed::at(glyph, 0.0, 0.0))], antialias, smooth, width, height)?;
            for (coverage, &alpha) in rendered.mask.data.iter_mut().zip(&own.mask.data) {
                *coverage = (*coverage).max(alpha);
            }
            rendered.has_mask |= own.has_mask;
        }
        Some(rendered)
    }

    /// Draws `text`, one grapheme cluster, with its pen at the left edge of
    /// a `width` × `height` slot and its baseline at the cell's. Returns
    /// None for an empty slot.
    pub fn render(
        &mut self,
        text: &str,
        variant: Variant,
        antialias: bool,
        width: u32,
        height: u32,
    ) -> Option<Rendered> {
        let mut glyphs = Vec::new();
        let mut advance = 0.0;
        for (face, range) in self.runs(text, variant) {
            glyphs.extend(self.shape(face, &text[range], &mut advance).into_iter().map(|placed| (face, placed)));
        }
        self.draw(&glyphs, antialias, antialias, width, height)
    }

    /// Draws `glyphs` in their faces into a `width` × `height` slot,
    /// darkened and through CoreText as macOS draws text when `smooth`.
    fn draw(
        &mut self,
        glyphs: &[(usize, Placed)],
        antialias: bool,
        smooth: bool,
        width: u32,
        height: u32,
    ) -> Option<Rendered> {
        if width == 0 || height == 0 {
            return None;
        }
        let mut outline = Outline::default();
        #[cfg(target_os = "macos")]
        let mut native = crate::coretext::Glyphs::default();
        let mut bitmaps = Vec::new();
        let mut color: Option<Pixmap> = None;
        let baseline = self.metrics().baseline as f32;
        let size = self.size();
        let pen = Pen { size, line_width: self.metrics().line_width, darken: smooth };
        for (face, placed) in glyphs {
            #[cfg(target_os = "macos")]
            let font = if smooth && !self.face(*face).color { self.native(*face) } else { None };
            let face = self.face(*face);
            let (x, y) = (placed.x, baseline - placed.y);
            let strike = face.color || (!antialias && has_strike(face, size));
            let painted = crate::color::paint(face, placed.glyph, size, x, y, width, height).map(Drawn::Color);
            let drawn =
                painted.or_else(|| if strike { bitmap(face, placed.glyph, size, x, y, width, height) } else { None });
            match drawn {
                Some(Drawn::Color(pixmap)) => match &mut color {
                    Some(target) => {
                        target.draw_pixmap(0, 0, pixmap.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                    }
                    None => color = Some(pixmap),
                },
                Some(Drawn::Mask(pixmap)) => bitmaps.push(pixmap),
                #[cfg(target_os = "macos")]
                None if let Some(font) = &font
                    && face.font.outline_glyphs().get(placed.glyph).is_some() =>
                {
                    let bold = face.embolden.then_some(pen.line_width / 2.0);
                    native.add(font, placed.glyph.to_u32(), x, y, face.skew, bold);
                }
                None if outline.add(face, placed.glyph, x, y, &pen) => {}
                None => {
                    if let Some(Drawn::Mask(pixmap) | Drawn::Color(pixmap)) =
                        bitmap(face, placed.glyph, size, x, y, width, height)
                    {
                        bitmaps.push(pixmap);
                    }
                }
            }
        }
        let mut mask = outline.fill(width, height, antialias)?;
        let mut drew_mask = !outline.is_empty();
        #[cfg(target_os = "macos")]
        {
            native.draw(&mut mask, width, height);
            drew_mask |= !native.is_empty();
        }
        for pixmap in &bitmaps {
            drew_mask |= merge(&mut mask, pixmap);
        }
        Some(Rendered {
            mask: Bitmap { width, height, data: mask },
            has_mask: color.is_none() || drew_mask,
            color: color.map(|pixmap| ColorBitmap { width, height, data: pixmap.take() }),
        })
    }

    fn shape(&mut self, face: usize, text: &str, pen: &mut f32) -> Vec<Placed> {
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        buffer.set_direction(Direction::LeftToRight);
        let script = buffer.script();
        let font = &self.faces[face].font;
        let plan = self
            .plans
            .entry((face, script))
            .or_insert_with(|| ShapePlan::new(font, Direction::LeftToRight, script, None, &[]));
        let shaper = ShaperFont::new(font);
        if harfrust::shape(&shaper, &mut buffer, ShapeOptions::new().plan(Some(plan))).is_err() {
            return Vec::new();
        }
        let scale = self.size() / f32::from(font.units_per_em().max(1));
        let mut start = (u32::MAX, 0.0);
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| {
                if info.cluster != start.0 {
                    start = (info.cluster, *pen);
                }
                let offset = position.x_offset as f32 * scale;
                let placed = Placed {
                    glyph: GlyphId::new(info.glyph_id),
                    x: *pen + offset,
                    y: position.y_offset as f32 * scale,
                    cluster: info.cluster,
                    dx: *pen - start.1 + offset,
                };
                *pen += position.x_advance as f32 * scale;
                placed
            })
            .collect()
    }
}

/// How outlines are drawn at the fonts' size.
struct Pen {
    size: f32,
    line_width: f32,
    darken: bool,
}

/// The outlines of a cluster's glyphs, in slot pixels.
#[derive(Default)]
struct Outline {
    points: Vec<Point>,
    verbs: Vec<Verb>,
}

struct Sink<'a> {
    outline: &'a mut Outline,
    x: f32,
    y: f32,
    skew: f32,
}

impl Sink<'_> {
    fn push(&mut self, verb: Verb, points: &[(f32, f32)]) {
        self.outline.verbs.push(verb);
        for &(x, y) in points {
            self.outline.points.push(Point::new(self.x + x + self.skew * y, self.y - y));
        }
    }
}

impl PathSink for Sink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push(Verb::MoveTo, &[(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(Verb::LineTo, &[(x, y)]);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.push(Verb::QuadTo, &[(cx0, cy0), (x, y)]);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.push(Verb::CurveTo, &[(cx0, cy0), (cx1, cy1), (x, y)]);
    }

    fn close(&mut self) {
        self.outline.verbs.push(Verb::Close);
    }
}

impl Outline {
    fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// Adds the outline of `glyph` with its pen at `x` and baseline at `y`,
    /// and doubled for a synthetic bold. Antialiased text is darkened as
    /// macOS draws it: wider on both sides, and taller only at the top.
    /// Returns false when the glyph has no outline.
    fn add(&mut self, face: &Face, glyph: GlyphId, x: f32, y: f32, pen: &Pen) -> bool {
        let Some(outline) = face.font.outline_glyphs().get(glyph) else {
            return false;
        };
        let (points, verbs) = (self.points.len(), self.verbs.len());
        let mut sink = Sink { outline: self, x, y, skew: face.skew };
        let options = DrawOptions::new().with_ppem(Some(pen.size));
        if outline.draw(&options, DrawMemory::Scratch, &mut sink).is_err() || self.points.len() == points {
            self.points.truncate(points);
            self.verbs.truncate(verbs);
            return false;
        }
        if pen.darken {
            let darken = (0.0121 * pen.size).min(0.3);
            embolden(&mut self.points[points..], &self.verbs[verbs..], darken * 1.25, darken);
            for point in &mut self.points[points..] {
                point.y -= darken;
            }
        }
        if face.embolden {
            let shift = pen.line_width / 2.0;
            self.points.extend_from_within(points..);
            self.verbs.extend_from_within(verbs..);
            let copy = self.points.len() - (self.points.len() - points) / 2;
            for point in &mut self.points[copy..] {
                point.x += shift;
            }
        }
        true
    }

    /// Fills the outline with nonzero winding into a `width` × `height`
    /// coverage map.
    fn fill(&self, width: u32, height: u32, antialias: bool) -> Option<Vec<u8>> {
        if antialias {
            let mut coverage = vec![0; (width * height) as usize];
            if !self.is_empty() {
                zeno::Mask::new((&self.points[..], &self.verbs[..]))
                    .size(width, height)
                    .render_into(&mut coverage, None);
            }
            return Some(coverage);
        }
        let mut mask = Mask::new(width, height)?;
        let mut path = PathBuilder::new();
        let mut points = self.points.iter();
        let mut next = || points.next().map_or((0.0, 0.0), |point| (point.x, point.y));
        for verb in &self.verbs {
            match verb {
                Verb::MoveTo => {
                    let (x, y) = next();
                    path.move_to(x, y);
                }
                Verb::LineTo => {
                    let (x, y) = next();
                    path.line_to(x, y);
                }
                Verb::QuadTo => {
                    let ((cx, cy), (x, y)) = (next(), next());
                    path.quad_to(cx, cy, x, y);
                }
                Verb::CurveTo => {
                    let ((cx0, cy0), (cx1, cy1), (x, y)) = (next(), next(), next());
                    path.cubic_to(cx0, cy0, cx1, cy1, x, y);
                }
                Verb::Close => path.close(),
            }
        }
        if let Some(path) = path.finish() {
            mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        }
        Some(mask.take())
    }
}

fn points_of(verb: Verb) -> usize {
    match verb {
        Verb::MoveTo | Verb::LineTo => 1,
        Verb::QuadTo => 2,
        Verb::CurveTo => 3,
        Verb::Close => 0,
    }
}

/// Grows an outline by `x` on its left and right and `y` above and below,
/// moving each point along its corner's bisector as `FreeType`'s
/// `FT_Outline_EmboldenXY` does.
fn embolden(points: &mut [Point], verbs: &[Verb], horizontal: f32, vertical: f32) {
    let area: f32 = contours(verbs)
        .map(|range| {
            let contour = &points[range];
            (0..contour.len())
                .map(|i| {
                    let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum::<f32>()
        })
        .sum();
    let sign = if area < 0.0 { -1.0 } else { 1.0 };
    for range in contours(verbs) {
        let contour = &mut points[range];
        let mut count = contour.len();
        while count > 1 && contour[count - 1] == contour[0] {
            count -= 1;
        }
        let original: Vec<Point> = contour[..count].to_vec();
        for i in 0..count {
            let point = original[i];
            let previous = (1..count).map(|k| original[(i + count - k) % count]).find(|&p| p != point);
            let next = (1..count).map(|k| original[(i + k) % count]).find(|&p| p != point);
            let (Some(previous), Some(next)) = (previous, next) else { continue };
            let (incoming, outgoing) = (point - previous, next - point);
            let (l_in, l_out) = (incoming.length(), outgoing.length());
            let (incoming, outgoing) = (incoming * (1.0 / l_in), outgoing * (1.0 / l_out));
            let cosine = incoming.dot(outgoing);
            if cosine <= -0.9375 {
                continue;
            }
            let turn = cosine + 1.0;
            let shift = Point::new(incoming.y + outgoing.y, -(incoming.x + outgoing.x)) * sign;
            let cross = sign * (outgoing.x * incoming.y - outgoing.y * incoming.x);
            let shortest = l_in.min(l_out);
            let scale =
                |strength: f32| if strength * cross <= shortest * turn { strength / turn } else { shortest / cross };
            contour[i] = point + Point::new(shift.x * scale(horizontal), shift.y * scale(vertical));
        }
        for i in count..contour.len() {
            contour[i] = contour[0];
        }
    }
}

/// The point ranges of each contour.
fn contours(verbs: &[Verb]) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let mut start = 0;
    let mut end = 0;
    let mut verbs = verbs.iter().peekable();
    std::iter::from_fn(move || {
        loop {
            let verb = *verbs.next()?;
            end += points_of(verb);
            if verbs.peek().is_none_or(|&&next| next == Verb::MoveTo) {
                let range = start..end;
                start = end;
                if !range.is_empty() {
                    return Some(range);
                }
            }
        }
    })
}

enum Drawn {
    Color(Pixmap),
    Mask(Pixmap),
}

/// Whether `face` has bitmaps drawn for `size`, which pixel fonts carry and
/// which are drawn in place of the outlines when text is not antialiased.
fn has_strike(face: &Face, size: f32) -> bool {
    face.font.bitmap_strikes().iter().any(|strike| (f32::from(strike.ppem()) - size).abs() < 0.01)
}

/// Draws an embedded bitmap glyph scaled to `size`, in a slot-sized pixmap.
/// Color glyphs are centered in the cell's height, as emoji are.
fn bitmap(face: &Face, glyph: GlyphId, size: f32, x: f32, y: f32, width: u32, height: u32) -> Option<Drawn> {
    let strikes = face.font.bitmap_strikes();
    let bitmap = strikes.select_bitmap(glyph, Some(size))?;
    let (source_width, source_height) = (bitmap.width(), bitmap.height());
    let image = match bitmap.pixels() {
        Pixels::Png(data) => Pixmap::decode_png(data).ok()?,
        Pixels::Bgra(bgra) => {
            let mut data = bgra.data().to_vec();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Pixmap::from_vec(data, IntSize::from_wh(source_width, source_height)?)?
        }
        Pixels::Mask(coverage) => {
            let mut alpha = vec![0; coverage.decoded_len()];
            coverage.decode_into(&mut alpha);
            let data = alpha.iter().flat_map(|&a| [a; 4]).collect();
            Pixmap::from_vec(data, IntSize::from_wh(source_width, source_height)?)?
        }
    };
    let extents = bitmap.extents();
    let scale = size / f32::from(face.font.units_per_em().max(1));
    let left = x + extents.x_bearing * scale;
    let color = strikes.source() != Some(BitmapSource::Ebdt);
    let top = if color { (height as f32 - extents.height.abs() * scale) / 2.0 } else { y - extents.y_bearing * scale };
    let (sx, sy) = (extents.width * scale / image.width() as f32, extents.height.abs() * scale / image.height() as f32);
    let exact = (sx - 1.0).abs() < 1e-3 && (sy - 1.0).abs() < 1e-3;
    let quality = if exact { FilterQuality::Nearest } else { FilterQuality::Bicubic };
    let mut target = Pixmap::new(width, height)?;
    let paint = PixmapPaint { quality, ..PixmapPaint::default() };
    let transform = Transform::from_row(sx, 0.0, 0.0, sy, left.round(), top.round());
    target.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
    Some(if color { Drawn::Color(target) } else { Drawn::Mask(target) })
}

fn merge(mask: &mut [u8], pixmap: &Pixmap) -> bool {
    let mut drew = false;
    for (coverage, pixel) in mask.iter_mut().zip(pixmap.pixels()) {
        let alpha = pixel.alpha();
        drew |= alpha != 0;
        *coverage = (*coverage).max(alpha);
    }
    drew
}
