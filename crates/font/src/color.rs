use read_fonts::model::glyph::color::{Brush, ColorStop, CompositeMode, Extend, PaintSink};
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use read_fonts::types::{BoundingBox, GlyphId, Matrix};
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Point, RadialGradient, Rect, Shader, SpreadMode, SweepGradient, Transform,
};

use crate::fonts::Face;

/// What a palette index of 0xFFFF, the text's own color, is drawn in.
const FOREGROUND: Color = Color::WHITE;

/// Paints a `COLR` glyph into a slot-sized pixmap, with its pen at `x` and
/// its baseline at `y`. Returns None when the glyph has no color version.
pub(crate) fn paint(face: &Face, glyph: GlyphId, size: f32, x: f32, y: f32, width: u32, height: u32) -> Option<Pixmap> {
    let color = face.font.color_glyphs().get(glyph)?;
    let scale = size / f32::from(face.font.units_per_em().max(1));
    let palettes = face.font.palettes();
    let palette = palettes.get(0).map_or(&[][..], |palette| palette.colors());
    let mut painter = Painter {
        face,
        palette: palette.iter().map(|c| Color::from_rgba8(c.red, c.green, c.blue, c.alpha)).collect(),
        transforms: vec![Transform::from_row(scale, 0.0, scale * face.skew, -scale, x, y)],
        clips: Vec::new(),
        layers: vec![Pixmap::new(width, height)?],
    };
    color.paint(&mut painter).ok()?;
    painter.layers.pop()
}

struct Painter<'a> {
    face: &'a Face,
    palette: Vec<Color>,
    transforms: Vec<Transform>,
    clips: Vec<Mask>,
    layers: Vec<Pixmap>,
}

impl Painter<'_> {
    fn transform(&self) -> Transform {
        self.transforms.last().copied().unwrap_or_default()
    }

    fn color(&self, palette_index: u16, alpha: f32) -> Color {
        let mut color = if palette_index == 0xFFFF {
            FOREGROUND
        } else {
            self.palette.get(usize::from(palette_index)).copied().unwrap_or(Color::TRANSPARENT)
        };
        color.apply_opacity(alpha);
        color
    }

    fn stops(&self, stops: &[ColorStop]) -> Vec<GradientStop> {
        stops.iter().map(|stop| GradientStop::new(stop.offset, self.color(stop.palette_index, stop.alpha))).collect()
    }

    fn shader(&self, brush: &Brush<'_>) -> Shader<'static> {
        let transform = self.transform();
        let point = |p: read_fonts::types::Point<f32>| Point::from_xy(p.x, p.y);
        let (shader, stops) = match *brush {
            Brush::Solid { palette_index, alpha } => return Shader::SolidColor(self.color(palette_index, alpha)),
            Brush::LinearGradient { p0, p1, color_stops, extend } => {
                let stops = self.stops(color_stops);
                (LinearGradient::new(point(p0), point(p1), stops, spread(extend), transform), color_stops)
            }
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
                let stops = self.stops(color_stops);
                (RadialGradient::new(point(c0), r0, point(c1), r1, stops, spread(extend), transform), color_stops)
            }
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let stops = self.stops(color_stops);
                let flipped = transform.pre_scale(1.0, -1.0);
                let center = Point::from_xy(c0.x, -c0.y);
                (SweepGradient::new(center, start_angle, end_angle, stops, spread(extend), flipped), color_stops)
            }
        };
        shader.unwrap_or_else(|| {
            let last = stops.last().map_or(Color::TRANSPARENT, |stop| self.color(stop.palette_index, stop.alpha));
            Shader::SolidColor(last)
        })
    }

    fn clip(&mut self, path: Option<Path>) {
        let layer = &self.layers[self.layers.len() - 1];
        let Some(mut mask) = Mask::new(layer.width(), layer.height()) else { return };
        let transform = self.transform();
        match (path, self.clips.last()) {
            (Some(path), Some(outer)) => {
                mask = outer.clone();
                mask.intersect_path(&path, FillRule::Winding, true, transform);
            }
            (Some(path), None) => mask.fill_path(&path, FillRule::Winding, true, transform),
            (None, _) => {}
        }
        self.clips.push(mask);
    }
}

impl PaintSink for Painter<'_> {
    fn push_transform(&mut self, m: Matrix<f32>) {
        let inner = Transform::from_row(m.xx, m.yx, m.xy, m.yy, m.dx, m.dy);
        self.transforms.push(self.transform().pre_concat(inner));
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let mut builder = Builder(PathBuilder::new());
        let drawn = self
            .face
            .font
            .outline_glyphs()
            .get(glyph)
            .is_some_and(|outline| outline.draw(&DrawOptions::new(), DrawMemory::Scratch, &mut builder).is_ok());
        self.clip(if drawn { builder.0.finish() } else { None });
    }

    fn push_clip_box(&mut self, clip: BoundingBox<f32>) {
        let rect = Rect::from_ltrb(clip.x_min, clip.y_min, clip.x_max, clip.y_max);
        self.clip(rect.map(PathBuilder::from_rect));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let paint = Paint { shader: self.shader(&brush), anti_alias: true, ..Paint::default() };
        let layer = self.layers.last_mut().expect("a layer");
        let Some(rect) = Rect::from_xywh(0.0, 0.0, layer.width() as f32, layer.height() as f32) else { return };
        layer.fill_rect(rect, &paint, Transform::identity(), self.clips.last());
    }

    fn push_layer(&mut self, _mode: CompositeMode) {
        let layer = &self.layers[self.layers.len() - 1];
        if let Some(pixmap) = Pixmap::new(layer.width(), layer.height()) {
            self.layers.push(pixmap);
        }
    }

    fn pop_layer(&mut self) {
        self.pop_layer_with_mode(CompositeMode::SrcOver);
    }

    fn pop_layer_with_mode(&mut self, mode: CompositeMode) {
        if self.layers.len() < 2 {
            return;
        }
        let top = self.layers.pop().expect("a layer");
        let paint = PixmapPaint { blend_mode: blend(mode), ..PixmapPaint::default() };
        let below = self.layers.last_mut().expect("a layer");
        below.draw_pixmap(0, 0, top.as_ref(), &paint, Transform::identity(), None);
    }
}

struct Builder(PathBuilder);

impl PathSink for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

fn spread(extend: Extend) -> SpreadMode {
    match extend {
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn blend(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}
