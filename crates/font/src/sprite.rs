use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Rect, Stroke, Transform};

use crate::Bitmap;

/// Which setting turns drawing a character in code on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprite {
    /// Box drawing, blocks, octants and legacy computing symbols.
    Geometric,
    /// Always drawn: fonts rarely cover braille, and never on the grid.
    Braille,
    Powerline,
}

impl Sprite {
    pub fn of(c: char) -> Option<Self> {
        match u32::from(c) {
            0xe0b0..=0xe0bf | 0xe0d2 | 0xe0d4 => Some(Self::Powerline),
            0x2800..=0x28ff => Some(Self::Braille),
            0x2500..=0x259f | 0x1cd00..=0x1cde5 | 0x1fb00..=0x1fb8b => Some(Self::Geometric),
            _ => None,
        }
    }
}

/// Draws `c` into a cell of `width` × `height` pixels, or returns None when
/// it is not a sprite. Lines get thicker when `bold`.
pub fn draw_sprite(c: char, width: u32, height: u32, bold: bool, antialias: bool) -> Option<Bitmap> {
    Sprite::of(c)?;
    let mut painter = Painter { mask: Mask::new(width.max(1), height.max(1))?, antialias };
    let (w, h) = (width as i32, height as i32);
    let code = u32::from(c);
    match code {
        0x1fb00.. => legacy(&mut painter, w, h, code - 0x1fb00 + 0x100),
        0x1cd00..=0x1cde5 => octant(&mut painter, w, h, code),
        0xe000..=0xefff => powerline(&mut painter, w, h, code, bold),
        0x2800..=0x28ff => braille(&mut painter, w, h, code - 0x2800),
        _ => {
            let code = (code - 0x2500) as u8;
            let _ = lines(&mut painter, w, h, code, bold)
                || dashed(&mut painter, w, h, code, bold)
                || rounded(&mut painter, w, h, code, bold)
                || diagonal(&mut painter, w, h, code, bold)
                || block(&mut painter, w, h, code);
        }
    }
    Some(Bitmap { width, height, data: painter.mask.take() })
}

struct Painter {
    mask: Mask,
    antialias: bool,
}

impl Painter {
    fn fill(&mut self, path: Option<Path>) {
        if let Some(path) = path {
            self.mask.fill_path(&path, FillRule::Winding, self.antialias, Transform::identity());
        }
    }

    /// Without antialiasing, a rectangle whose edges round to the same
    /// pixel still covers one.
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (x, w) = self.visible(x, w, self.mask.width());
        let (y, h) = self.visible(y, h, self.mask.height());
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            self.fill(Some(PathBuilder::from_rect(rect)));
        }
    }

    fn visible(&self, start: f32, size: f32, limit: u32) -> (f32, f32) {
        let first = start.round();
        if self.antialias || size <= 0.0 || (start + size).round() > first {
            return (start, size);
        }
        (first.clamp(0.0, limit as f32 - 1.0), 1.0)
    }

    fn stroke(&mut self, path: Option<Path>, width: f32) {
        let stroke = Stroke { width, line_cap: LineCap::Butt, line_join: LineJoin::Miter, ..Stroke::default() };
        self.fill(path.and_then(|path| path.stroke(&stroke, 1.0)));
    }

    fn line(&mut self, from: P, to: P, width: f32) {
        let mut path = PathBuilder::new();
        path.move_to(from.0, from.1);
        path.line_to(to.0, to.1);
        self.stroke(path.finish(), width);
    }

    fn polygon(&mut self, points: &[P]) {
        let mut path = PathBuilder::new();
        for (i, point) in points.iter().enumerate() {
            if i == 0 { path.move_to(point.0, point.1) } else { path.line_to(point.0, point.1) }
        }
        path.close();
        self.fill(path.finish());
    }

    /// Fills `rect` with a shade: partial coverage when antialiased, else
    /// one of the dense dot patterns.
    fn shade(&mut self, alpha: u8, pattern: [u8; 8]) {
        let width = self.mask.width() as usize;
        for (i, pixel) in self.mask.data_mut().iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            *pixel = if self.antialias {
                alpha
            } else if pattern[y % 8] >> (x % 8) & 1 == 1 {
                255
            } else {
                0
            };
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct P(f32, f32);

impl std::ops::Add for P {
    type Output = P;
    fn add(self, o: P) -> P {
        P(self.0 + o.0, self.1 + o.1)
    }
}

impl std::ops::Sub for P {
    type Output = P;
    fn sub(self, o: P) -> P {
        P(self.0 - o.0, self.1 - o.1)
    }
}

impl std::ops::Mul<f32> for P {
    type Output = P;
    fn mul(self, k: f32) -> P {
        P(self.0 * k, self.1 * k)
    }
}

fn line_width(font_width: i32, heavy: bool, bold: bool) -> f32 {
    let base = f64::from(font_width) / 6.5;
    let coefficient = if bold { 1.5 } else { 1.0 };
    let min = if bold && font_width >= 7 { base + 1.0 } else { 1.0 };
    let light = (base * coefficient).max(min).round();
    let heavy_half_extra = (light / 3.0).max(1.0).round();
    (if heavy { light + 2.0 * heavy_half_extra } else { light }) as f32
}

const N: u8 = 0;
const D: u8 = 1;
const L: u8 = 2;
const H: u8 = 3;

const fn p(top: u8, right: u8, bottom: u8, left: u8) -> u8 {
    top << 6 | right << 4 | bottom << 2 | left
}

/// The line on each side of the box drawing characters U+2500 to U+257F,
/// packed as two bits per side from the top, clockwise.
#[rustfmt::skip]
const LINES: [u8; 128] = [
    p(N, L, N, L), p(N, H, N, H), p(L, N, L, N), p(H, N, H, N),
    0, 0, 0, 0,
    0, 0, 0, 0,
    p(N, L, L, N), p(N, H, L, N), p(N, L, H, N), p(N, H, H, N),
    p(N, N, L, L), p(N, N, L, H), p(N, N, H, L), p(N, N, H, H),
    p(L, L, N, N), p(L, H, N, N), p(H, L, N, N), p(H, H, N, N),
    p(L, N, N, L), p(L, N, N, H), p(H, N, N, L), p(H, N, N, H),
    p(L, L, L, N), p(L, H, L, N), p(H, L, L, N), p(L, L, H, N),
    p(H, L, H, N), p(H, H, L, N), p(L, H, H, N), p(H, H, H, N),
    p(L, N, L, L), p(L, N, L, H), p(H, N, L, L), p(L, N, H, L),
    p(H, N, H, L), p(H, N, L, H), p(L, N, H, H), p(H, N, H, H),
    p(N, L, L, L), p(N, L, L, H), p(N, H, L, L), p(N, H, L, H),
    p(N, L, H, L), p(N, L, H, H), p(N, H, H, L), p(N, H, H, H),
    p(L, L, N, L), p(L, L, N, H), p(L, H, N, L), p(L, H, N, H),
    p(H, L, N, L), p(H, L, N, H), p(H, H, N, L), p(H, H, N, H),
    p(L, L, L, L), p(L, L, L, H), p(L, H, L, L), p(L, H, L, H),
    p(H, L, L, L), p(L, L, H, L), p(H, L, H, L), p(H, L, L, H),
    p(H, H, L, L), p(L, L, H, H), p(L, H, H, L), p(H, H, L, H),
    p(L, H, H, H), p(H, L, H, H), p(H, H, H, L), p(H, H, H, H),
    0, 0, 0, 0,
    p(N, D, N, D), p(D, N, D, N), p(N, D, L, N), p(N, L, D, N),
    p(N, D, D, N), p(N, N, L, D), p(N, N, D, L), p(N, N, D, D),
    p(L, D, N, N), p(D, L, N, N), p(D, D, N, N), p(L, N, N, D),
    p(D, N, N, L), p(D, N, N, D), p(L, D, L, N), p(D, L, D, N),
    p(D, D, D, N), p(L, N, L, D), p(D, N, D, L), p(D, N, D, D),
    p(N, D, L, D), p(N, L, D, L), p(N, D, D, D), p(L, D, N, D),
    p(D, L, N, L), p(D, D, N, D), p(L, D, L, D), p(D, L, D, L),
    p(D, D, D, D), 0, 0, 0,
    0, 0, 0, 0,
    p(N, N, N, L), p(L, N, N, N), p(N, L, N, N), p(N, N, L, N),
    p(N, N, N, H), p(H, N, N, N), p(N, H, N, N), p(N, N, H, N),
    p(N, H, N, L), p(L, N, H, N), p(N, L, N, H), p(H, N, L, N),
];

const HNLN: u8 = p(H, N, L, N);
const HNNN: u8 = p(H, N, N, N);
const LNNN: u8 = p(L, N, N, N);
const HHLL: u8 = p(H, H, L, L);
const HHNN: u8 = p(H, H, N, N);
const LLNN: u8 = p(L, L, N, N);
const HLNN: u8 = p(H, L, N, N);
const HNNL: u8 = p(H, N, N, L);
const LDNN: u8 = p(L, D, N, N);
const LNND: u8 = p(L, N, N, D);
const HHLN: u8 = p(H, H, L, N);
const HHNL: u8 = p(H, H, N, L);
const HLLN: u8 = p(H, L, L, N);
const HNLL: u8 = p(H, N, L, L);
const LDND: u8 = p(L, D, N, D);
const DNDN: u8 = p(D, N, D, N);
const DNNN: u8 = p(D, N, N, N);
const DDDD: u8 = p(D, D, D, D);
const DDDN: u8 = p(D, D, D, N);
const DDNN: u8 = p(D, D, N, N);

const DIR: [P; 4] = [P(0.0, -1.0), P(1.0, 0.0), P(0.0, 1.0), P(-1.0, 0.0)];

#[derive(Default)]
struct Paths {
    light: PathBuilder,
    heavy: PathBuilder,
}

impl Paths {
    fn of(&mut self, kind: u8) -> &mut PathBuilder {
        if kind == H { &mut self.heavy } else { &mut self.light }
    }
}

fn polyline(path: &mut PathBuilder, points: &[P]) {
    path.move_to(points[0].0, points[0].1);
    for point in &points[1..] {
        path.line_to(point.0, point.1);
    }
}

fn lines(painter: &mut Painter, w: i32, h: i32, code: u8, bold: bool) -> bool {
    let mut packed = LINES.get(usize::from(code)).copied().unwrap_or(0);
    if packed == 0 {
        return false;
    }
    let light_width = line_width(w, false, bold);
    let heavy_width = line_width(w, true, bold);
    let dd = light_width;
    let odd = (light_width as i32 % 2) as f32 * 0.5;
    let center = P((w / 2) as f32 + odd, (h / 2) as f32 + odd);
    let origin = [P(center.0, 0.0), P(w as f32, center.1), P(center.0, h as f32), P(0.0, center.1)];
    let kind = |packed: u8, id: usize| packed >> (2 * (3 - id % 4)) & 3;
    let mut paths = Paths::default();

    for top in 0..2 {
        let bottom = top + 2;
        let line = kind(packed, top);
        if (line == L || line == H) && line == kind(packed, bottom) {
            polyline(paths.of(line), &[origin[top], origin[bottom]]);
            packed &= !(3 << (2 * (3 - top)) | 3 << (2 * (3 - bottom)));
        }
    }

    let mut top = 0;
    let mut base = packed;
    for i in 0..4 {
        let rotated = packed.rotate_left(i * 2);
        if rotated > base {
            top = i as usize;
            base = rotated;
        }
    }
    let (mut top, mut right, mut bottom, mut left) = (top, (top + 1) % 4, (top + 2) % 4, (top + 3) % 4);
    let shorter = |paths: &mut Paths, top: usize, right: usize| {
        polyline(
            &mut paths.light,
            &[origin[top] + DIR[right] * dd, center + (DIR[right] + DIR[top]) * dd, origin[right] + DIR[top] * dd],
        );
    };
    let up_right = |paths: &mut Paths, top: usize, right: usize, line: u8| {
        polyline(paths.of(line), &[origin[top], center, origin[right]]);
    };
    let side = |id: usize| kind(packed, id);

    match base {
        x @ (HNLN | HNNN | LNNN) => {
            if x == HNLN {
                polyline(&mut paths.light, &[origin[bottom], center + DIR[top] * (light_width / 2.0)]);
            }
            polyline(paths.of(side(top)), &[origin[top], center]);
        }
        x @ (HHLL | HHNN | LLNN) => {
            if x == HHLL {
                up_right(&mut paths, bottom, left, side(bottom));
            }
            up_right(&mut paths, top, right, side(top));
        }
        x @ (HLNN | HNNL) => {
            if x == HLNN {
                std::mem::swap(&mut left, &mut right);
            }
            polyline(&mut paths.light, &[origin[left], center]);
            polyline(&mut paths.heavy, &[origin[top], center + DIR[bottom] * (light_width / 2.0)]);
        }
        x @ (LDNN | LNND) => {
            if x == LDNN {
                std::mem::swap(&mut left, &mut right);
            }
            polyline(&mut paths.light, &[origin[top], center + DIR[bottom] * dd, origin[left] + DIR[bottom] * dd]);
            polyline(&mut paths.light, &[origin[left] - DIR[bottom] * dd, center - DIR[bottom] * dd]);
        }
        x @ (HHLN | HHNL) => {
            if x == HHLN {
                std::mem::swap(&mut left, &mut bottom);
                std::mem::swap(&mut right, &mut top);
            }
            up_right(&mut paths, top, right, side(top));
            polyline(&mut paths.light, &[origin[left], center]);
        }
        x @ (HLLN | HNLL) => {
            if x == HLLN {
                std::mem::swap(&mut left, &mut right);
            }
            polyline(&mut paths.heavy, &[origin[top], center + DIR[bottom] * (light_width / 2.0)]);
            up_right(&mut paths, bottom, left, side(bottom));
        }
        x @ (LDND | DNDN) => {
            if x == LDND {
                polyline(&mut paths.light, &[origin[top], center - DIR[bottom] * dd]);
                std::mem::swap(&mut left, &mut bottom);
                std::mem::swap(&mut right, &mut top);
            }
            polyline(&mut paths.light, &[origin[top] + DIR[left] * dd, origin[bottom] + DIR[left] * dd]);
            polyline(&mut paths.light, &[origin[top] + DIR[right] * dd, origin[bottom] + DIR[right] * dd]);
        }
        DNNN => {
            polyline(&mut paths.light, &[origin[top] + DIR[left] * dd, center + DIR[left] * dd]);
            polyline(&mut paths.light, &[origin[top] + DIR[right] * dd, center + DIR[right] * dd]);
        }
        DDDD => {
            shorter(&mut paths, top, right);
            shorter(&mut paths, bottom, right);
            shorter(&mut paths, top, left);
            shorter(&mut paths, bottom, left);
        }
        DDDN => {
            polyline(&mut paths.light, &[origin[top] + DIR[left] * dd, origin[bottom] + DIR[left] * dd]);
            shorter(&mut paths, top, right);
            shorter(&mut paths, bottom, right);
        }
        DDNN => {
            polyline(
                &mut paths.light,
                &[
                    origin[top] + DIR[left] * dd,
                    center + (DIR[left] + DIR[bottom]) * dd,
                    origin[right] + DIR[bottom] * dd,
                ],
            );
            shorter(&mut paths, top, right);
        }
        _ => {}
    }
    painter.stroke(paths.light.finish(), light_width);
    painter.stroke(paths.heavy.finish(), heavy_width);
    true
}

fn dashed(painter: &mut Painter, w: i32, h: i32, code: u8, bold: bool) -> bool {
    let (count, vertical, heavy, gap) = match code {
        0x4c..=0x4f => (2, code >= 0x4e, code % 2 == 1, if code >= 0x4e { h as f32 / 14.0 } else { w as f32 / 20.0 }),
        0x04..=0x0b => {
            let vertical = code % 4 >= 2;
            (
                3 + i32::from(code >= 0x08),
                vertical,
                code % 2 == 1,
                if vertical { h as f32 / 26.0 } else { w as f32 / 20.0 },
            )
        }
        _ => return false,
    };
    let half_gap = gap.max(0.5);
    let light_width = line_width(w, false, bold);
    let width = line_width(w, heavy, bold);
    let odd = (light_width as i32 % 2) as f32 * 0.5;
    let center = P((w as f32 / 2.0).trunc() + odd, (h as f32 / 2.0).trunc() + odd);
    let size = if vertical { h } else { w } as f32;
    if size / count as f32 - 2.0 * half_gap < 1.0 {
        let (start, end) =
            if vertical { (P(center.0, 0.0), P(center.0, size)) } else { (P(0.0, center.1), P(size, center.1)) };
        painter.line(start, end, width);
        return true;
    }
    for i in 0..count {
        let start = size * i as f32 / count as f32 + half_gap;
        let end = size * (i + 1) as f32 / count as f32 - half_gap;
        if vertical {
            painter.line(P(center.0, start), P(center.0, end), width);
        } else {
            painter.line(P(start, center.1), P(end, center.1), width);
        }
    }
    true
}

fn rounded(painter: &mut Painter, w: i32, h: i32, code: u8, bold: bool) -> bool {
    const KAPPA: f32 = 0.552_284_8;
    if !(0x6d..=0x70).contains(&code) {
        return false;
    }
    let width = line_width(w, false, bold);
    let odd = (width as i32 % 2) as f32 * 0.5;
    let (cx, cy) = ((w as f32 / 2.0).trunc() + odd, (h as f32 / 2.0).trunc() + odd);
    let r = (w * 3 / 8) as f32;
    let k = r * KAPPA;
    let (vertical, horizontal) = match code {
        0x6d => (1.0, 1.0),
        0x6e => (1.0, -1.0),
        0x6f => (-1.0, -1.0),
        _ => (-1.0, 1.0),
    };
    let edge_y = if vertical > 0.0 { h as f32 } else { 0.0 };
    let edge_x = if horizontal > 0.0 { w as f32 } else { 0.0 };
    let mut path = PathBuilder::new();
    path.move_to(cx, edge_y);
    path.line_to(cx, cy + vertical * r);
    path.cubic_to(cx, cy + vertical * (r - k), cx + horizontal * (r - k), cy, cx + horizontal * r, cy);
    path.line_to(edge_x, cy);
    painter.stroke(path.finish(), width);
    true
}

fn diagonal(painter: &mut Painter, w: i32, h: i32, code: u8, bold: bool) -> bool {
    if !(0x71..=0x73).contains(&code) {
        return false;
    }
    let width = line_width(w, false, bold);
    let (w, h) = (w as f32, h as f32);
    if code != 0x72 {
        painter.line(P(w, 0.0), P(0.0, h), width);
    }
    if code != 0x71 {
        painter.line(P(0.0, 0.0), P(w, h), width);
    }
    true
}

const LIGHT_SHADE: [u8; 8] = [0x88, 0x00, 0x22, 0x00, 0x88, 0x00, 0x22, 0x00];
const MEDIUM_SHADE: [u8; 8] = [0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa];
const DARK_SHADE: [u8; 8] = [0x77, 0xff, 0xdd, 0xff, 0x77, 0xff, 0xdd, 0xff];

fn block(painter: &mut Painter, w: i32, h: i32, code: u8) -> bool {
    let (w, h) = (w as f32, h as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    match code {
        0x81..=0x87 => {
            let top = h * f32::from(0x88 - code) / 8.0;
            painter.rect(0.0, top, w, h - top);
        }
        0x88 => painter.rect(0.0, 0.0, w, h),
        0x89..=0x8f => painter.rect(0.0, 0.0, w * f32::from(0x90 - code) / 8.0, h),
        0x96..=0x9f => {
            const UPPER_LEFT: u8 = 1;
            const UPPER_RIGHT: u8 = 2;
            const LOWER_LEFT: u8 = 4;
            const LOWER_RIGHT: u8 = 8;
            let quadrants = [
                LOWER_LEFT,
                LOWER_RIGHT,
                UPPER_LEFT,
                UPPER_LEFT | LOWER_LEFT | LOWER_RIGHT,
                UPPER_LEFT | LOWER_RIGHT,
                UPPER_LEFT | UPPER_RIGHT | LOWER_LEFT,
                UPPER_LEFT | UPPER_RIGHT | LOWER_RIGHT,
                UPPER_RIGHT,
                UPPER_RIGHT | LOWER_LEFT,
                UPPER_RIGHT | LOWER_LEFT | LOWER_RIGHT,
            ][usize::from(code - 0x96)];
            let mut path = PathBuilder::new();
            for (bit, x, y) in
                [(UPPER_LEFT, 0.0, 0.0), (UPPER_RIGHT, cx, 0.0), (LOWER_LEFT, 0.0, cy), (LOWER_RIGHT, cx, cy)]
            {
                if quadrants & bit != 0
                    && let Some(rect) = Rect::from_xywh(x, y, w / 2.0, h / 2.0)
                {
                    path.push_rect(rect);
                }
            }
            painter.fill(path.finish());
        }
        0x80 => painter.rect(0.0, 0.0, w, h / 2.0),
        0x90 => painter.rect(cx, 0.0, w - cx, h),
        0x94 => painter.rect(0.0, 0.0, w, h / 8.0),
        0x95 => painter.rect(7.0 * w / 8.0, 0.0, w / 8.0, h),
        0x91 => painter.shade(64, LIGHT_SHADE),
        0x92 => painter.shade(128, MEDIUM_SHADE),
        0x93 => painter.shade(192, DARK_SHADE),
        _ => return false,
    }
    true
}

/// The wedges of U+1FB3C to U+1FB6F, as polygons over a 2×3 grid of
/// points numbered column by column from the bottom, plus the center (8)
/// and the points one sixth in from the sides (9 to 12), named by their
/// ASCII offset from '0'.
const WEDGES: [&str; 52] = [
    "014", "018", "024", "028", "034", "027;8", "02;8", "017;8", "01;8", "07;8", "01:8", "498", "098", "4:8", "0:8",
    "4;8", "037:8", "03:8", "03798", "0398", "0378", "0298", "13;84", "13;8", "23;84", "23;8", "3;84", "237", "23;",
    "137", "13;", "037", "13;:", "03;94", "03;9", "03;:4", "03;:", "03;4", "7;:", "3;:", "7;9", "3;9", "7;8", "23;9",
    "0<3;8", "03<;8", "03;<8", "03;8<", "03<", "3;<", "<;8", "0<8",
];

fn legacy(painter: &mut Painter, w: i32, h: i32, code: u32) {
    let (w, h) = (w as f32, h as f32);
    match code {
        0x13c..=0x16f => {
            let mut points = [P(0.0, 0.0); 13];
            for (i, point) in points.iter_mut().take(12).enumerate() {
                *point = P((i >> 2) as f32 * w / 2.0, (3 - (i & 3)) as f32 * h / 3.0);
            }
            points[12] = P(w / 2.0, h / 2.0);
            let shape: Vec<P> =
                WEDGES[(code - 0x13c) as usize].bytes().map(|b| points[usize::from(b - b'0')]).collect();
            painter.polygon(&shape);
        }
        0x170..=0x175 => painter.rect((code - 0x16f) as f32 * w / 8.0, 0.0, w / 8.0, h),
        0x176..=0x17b => painter.rect(0.0, (code - 0x175) as f32 * h / 8.0, w, h / 8.0),
        0x17c..=0x17f => {
            let (y1, y2) = if code == 0x17c || code == 0x17f { (7.0 * h / 8.0, 0.0) } else { (0.0, h / 8.0) };
            let x1 = if code > 0x17d { 7.0 * w / 8.0 } else { 0.0 };
            painter.rect(0.0, y1, w, h / 8.0);
            painter.rect(x1, y2, w / 8.0, 7.0 * h / 8.0);
        }
        0x180 => {
            painter.rect(0.0, 0.0, w, h / 8.0);
            painter.rect(0.0, 7.0 * h / 8.0, w, h / 8.0);
        }
        0x181 => {
            for eighth in [0.0, 2.0, 4.0, 7.0] {
                painter.rect(0.0, eighth * h / 8.0, w, h / 8.0);
            }
        }
        0x182..=0x186 => painter.rect(0.0, 0.0, w, [2.0, 3.0, 5.0, 6.0, 7.0][(code - 0x182) as usize] * h / 8.0),
        0x187..=0x18b => {
            let eighths = [2.0, 3.0, 5.0, 6.0, 7.0][(code - 0x187) as usize];
            painter.rect((8.0 - eighths) * w / 8.0, 0.0, eighths * w / 8.0, h);
        }
        _ => {
            let sextants = code - 0x100 + 1 + u32::from(code >= 0x114) + u32::from(code >= 0x128);
            let mut path = PathBuilder::new();
            for bit in 0..6 {
                if sextants & (1 << bit) != 0
                    && let Some(rect) =
                        Rect::from_xywh((bit % 2) as f32 * w / 2.0, (bit / 2) as f32 * h / 3.0, w / 2.0, h / 3.0)
                {
                    path.push_rect(rect);
                }
            }
            painter.fill(path.finish());
        }
    }
}

fn braille(painter: &mut Painter, w: i32, h: i32, code: u32) {
    const COLUMNS: [i32; 8] = [0, 0, 0, 1, 1, 1, 0, 1];
    const ROWS: [i32; 8] = [0, 1, 2, 0, 1, 2, 3, 3];
    let dot = (w / 4).min(h / 8).max(1);
    for i in 0..8 {
        if code & (1 << i) != 0 {
            let place = |cell: i32, of: i32, size: i32| {
                ((f64::from(cell) + 0.5) * f64::from(size) / f64::from(of) - f64::from(dot) / 2.0).round() as i32
            };
            let x = place(COLUMNS[i], 2, w).clamp(0, (w - dot).max(0));
            let y = place(ROWS[i], 4, h).clamp(0, (h - dot).max(0));
            painter.rect(x as f32, y as f32, dot as f32, dot as f32);
        }
    }
}

fn octant(painter: &mut Painter, w: i32, h: i32, c: u32) {
    const ENCODED_ELSEWHERE: [u8; 26] = [
        0x00, 0x01, 0x02, 0x03, 0x05, 0x0a, 0x0f, 0x14, 0x28, 0x3f, 0x40, 0x50, 0x55, 0x5a, 0x5f, 0x80, 0xa0, 0xa5,
        0xaa, 0xaf, 0xc0, 0xf0, 0xf5, 0xfa, 0xfc, 0xff,
    ];
    let Some(mask) = (0..=255u8).filter(|m| !ENCODED_ELSEWHERE.contains(m)).nth((c - 0x1cd00) as usize) else {
        return;
    };
    let round = |v: f64| v.round() as i32;
    let columns = [0, round(f64::from(w) / 2.0), w];
    let rows = [0, round(f64::from(h) / 4.0), round(f64::from(h) / 2.0), round(f64::from(h) * 3.0 / 4.0), h];
    for cell in 0..8 {
        if mask & (1 << cell) != 0 {
            let (left, top) = (columns[cell % 2], rows[cell / 2]);
            painter.rect(
                left as f32,
                top as f32,
                (columns[cell % 2 + 1] - left) as f32,
                (rows[cell / 2 + 1] - top) as f32,
            );
        }
    }
}

fn powerline(painter: &mut Painter, w: i32, h: i32, code: u32, bold: bool) {
    if matches!(code, 0xe0b2 | 0xe0b3 | 0xe0b6 | 0xe0b7 | 0xe0d4) {
        powerline(painter, w, h, code - 2, bold);
        let width = w as usize;
        for row in painter.mask.data_mut().chunks_mut(width) {
            row.reverse();
        }
        return;
    }
    let thickness = line_width(w, false, bold);
    let (w, h) = (w as f32, h as f32);
    let radius = w.min(h / 2.0);
    let handle = radius * (std::f32::consts::SQRT_2 - 1.0) * 4.0 / 3.0;
    let round = || {
        let mut path = PathBuilder::new();
        path.move_to(0.0, 0.0);
        path.cubic_to(handle, 0.0, radius, radius - handle, radius, radius);
        path.line_to(radius, h - radius);
        path.cubic_to(radius, h - radius + handle, handle, h, 0.0, h);
        path.close();
        path.finish()
    };
    match code {
        0xe0b0 => painter.polygon(&[P(0.0, 0.0), P(w, h / 2.0), P(0.0, h)]),
        0xe0b1 => {
            let mut path = PathBuilder::new();
            polyline(&mut path, &[P(0.0, 0.0), P(w, h / 2.0), P(0.0, h)]);
            painter.stroke(path.finish(), thickness);
        }
        0xe0b4 => painter.fill(round()),
        0xe0b5 => {
            painter.stroke(round(), 2.0 * thickness);
            if let Some(clip) = round() {
                painter.mask.intersect_path(&clip, FillRule::Winding, painter.antialias, Transform::identity());
            }
        }
        0xe0b8 => painter.polygon(&[P(0.0, 0.0), P(w, h), P(0.0, h)]),
        0xe0ba => painter.polygon(&[P(w, 0.0), P(w, h), P(0.0, h)]),
        0xe0bc => painter.polygon(&[P(0.0, 0.0), P(w, 0.0), P(0.0, h)]),
        0xe0be => painter.polygon(&[P(0.0, 0.0), P(w, 0.0), P(w, h)]),
        0xe0b9 | 0xe0bf => painter.line(P(0.0, 0.0), P(w, h), thickness),
        0xe0bb | 0xe0bd => painter.line(P(w, 0.0), P(0.0, h), thickness),
        0xe0d2 => {
            let top = ((h as i32 - thickness as i32) / 2) as f32;
            let bottom = top + thickness;
            painter.polygon(&[P(0.0, 0.0), P(w, 0.0), P(w / 2.0, top), P(0.0, top)]);
            painter.polygon(&[P(0.0, h), P(w, h), P(w / 2.0, bottom), P(0.0, bottom)]);
        }
        _ => {}
    }
}
