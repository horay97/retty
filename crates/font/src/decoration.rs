use tiny_skia::{FillRule, LineCap, Mask, PathBuilder, Rect, Stroke, StrokeDash, Transform};

use crate::{Bitmap, Metrics};

/// The style of an underline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Line {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// The lines drawn through a glyph's cells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Decorations {
    pub underline: Line,
    pub strike: bool,
    pub overline: bool,
}

impl Decorations {
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// Draws `decorations` across the first `width` pixels of `bitmap`, a slot
/// one cell high.
pub fn draw_decorations(bitmap: &mut Bitmap, width: u32, metrics: &Metrics, decorations: Decorations, antialias: bool) {
    if decorations.is_empty() {
        return;
    }
    let Some(size) = tiny_skia::IntSize::from_wh(bitmap.width, bitmap.height) else {
        return;
    };
    let Some(mut mask) = Mask::from_vec(std::mem::take(&mut bitmap.data), size) else {
        return;
    };
    let width = width as f32;
    let thickness = metrics.line_width.round().max(1.0);
    let bottom = bitmap.height as f32 - thickness;
    let position = |y: f32| y.round().min(bottom).max(0.0);
    let underline = position(metrics.ascent + metrics.underline_position);
    let fill = |mask: &mut Mask, y: f32| {
        if let Some(rect) = Rect::from_xywh(0.0, y, width, thickness) {
            mask.fill_path(&PathBuilder::from_rect(rect), FillRule::Winding, antialias, Transform::identity());
        }
    };
    match decorations.underline {
        Line::None => {}
        Line::Single => fill(&mut mask, underline),
        Line::Double => {
            fill(&mut mask, (underline - 2.0 * thickness).max(0.0));
            fill(&mut mask, underline);
        }
        Line::Curly | Line::Dotted | Line::Dashed => {
            let mut path = PathBuilder::new();
            path.move_to(0.0, underline);
            let dash = match decorations.underline {
                Line::Curly => {
                    let step = (thickness * 2.0).max(2.0);
                    let mut x = step;
                    let mut odd = true;
                    while x < width + step {
                        path.line_to(x.min(width), underline - if odd { step } else { 0.0 });
                        x += step;
                        odd = !odd;
                    }
                    None
                }
                Line::Dotted => StrokeDash::new(vec![thickness, 2.0 * thickness], 0.0),
                _ => StrokeDash::new(vec![4.0 * thickness, 2.0 * thickness], 0.0),
            };
            if decorations.underline != Line::Curly {
                path.line_to(width, underline);
            }
            let stroke = Stroke { width: thickness, line_cap: LineCap::Butt, ..Stroke::default() };
            let path = path.finish().and_then(|path| match dash {
                Some(dash) => path.dash(&dash, 1.0),
                None => Some(path),
            });
            if let Some(outline) = path.and_then(|path| path.stroke(&stroke, 1.0)) {
                mask.fill_path(&outline, FillRule::Winding, antialias, Transform::identity());
            }
        }
    }
    if decorations.strike {
        fill(&mut mask, position(metrics.ascent - metrics.strikeout_position));
    }
    if decorations.overline {
        fill(&mut mask, 0.0);
    }
    bitmap.data = mask.take();
}
