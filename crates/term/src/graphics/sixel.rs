use super::image::Image;

pub(crate) const MAX_COLORS: usize = 256;
pub(crate) const MAX_SIZE: usize = 16384;
const MAX_PIXELS: usize = 16 * 1024 * 1024;
const MAX_PARAMETER: u32 = 40960;

const INITIAL_COLORS: [u32; 16] = [
    0x00_0000, 0x33_33cc, 0xcc_2323, 0x33_cc33, 0xcc_33cc, 0x33_cccc, 0xcc_cc33, 0x77_7777, 0x44_4444, 0x56_5699,
    0x99_4444, 0x56_9956, 0x99_5699, 0x56_9999, 0x99_9956, 0xcc_cccc,
];

/// A sixel image being decoded: palette indices that grow as bands
/// arrive, with a coverage mask when the background is transparent.
#[derive(Debug, Clone)]
pub(crate) struct Sixel {
    transparent: bool,
    started: bool,
    command: u8,
    length: usize,
    params: [u32; 16],
    argument: usize,
    indices: Vec<u8>,
    mask: Vec<u8>,
    stride: usize,
    rows: usize,
    palette: [u32; MAX_COLORS],
    width: usize,
    height: usize,
    x: usize,
    band: usize,
    color: u8,
    aspect: (u32, u32),
}

impl Sixel {
    pub(crate) fn new(transparent: bool) -> Self {
        Self {
            transparent,
            started: false,
            command: 0,
            length: 0,
            params: [0; 16],
            argument: 0,
            indices: Vec::new(),
            mask: Vec::new(),
            stride: 0,
            rows: 0,
            palette: [0; MAX_COLORS],
            width: 0,
            height: 0,
            x: 0,
            band: 0,
            color: 0,
            aspect: (1, 1),
        }
    }

    pub(crate) fn put(&mut self, c: u8) {
        self.length += 1;
        if self.length == 1 {
            self.command = c;
        }
        let parameters = self.length > 1 && matches!(self.command, b'#' | b'"');
        if !parameters {
            match c {
                b'$' => {
                    self.x = 0;
                    self.reset_command();
                    return;
                }
                b'-' => {
                    self.x = 0;
                    self.band += 1;
                    self.reset_command();
                    return;
                }
                _ => {}
            }
        }
        let sixel = self.length == 1 && (b'?'..=b'~').contains(&c);
        if !self.started && (sixel || matches!(self.command, b'!' | b'#')) {
            self.aspect = (1, 1);
            self.start(30, 6);
            (self.width, self.height) = (0, 0);
        }
        if sixel {
            self.draw(c, 1);
            self.reset_command();
            return;
        }
        if c.is_ascii_digit() {
            let param = &mut self.params[self.argument];
            *param = (*param * 10 + u32::from(c - b'0')).min(MAX_PARAMETER);
            return;
        }
        if c == b';' {
            self.add_argument();
            return;
        }
        if self.length < 2 {
            if !matches!(self.command, b'"' | b'!' | b'#') {
                self.reset_command();
            }
            return;
        }
        match self.command {
            b'"' => {
                self.add_argument();
                if !self.started && matches!(self.argument, 2 | 4) {
                    let [numerator, denominator, width, height, ..] = self.params;
                    self.aspect = if numerator == 0 || denominator == 0 { (1, 1) } else { (numerator, denominator) };
                    if self.argument == 4 {
                        self.start(width as usize, height as usize);
                    } else {
                        self.start(8, 6);
                        (self.width, self.height) = (0, 0);
                    }
                }
                self.reset_command();
                self.put(c);
            }
            b'!' => {
                let repeat = self.params[0] as usize;
                self.reset_command();
                if (b'?'..=b'~').contains(&c) {
                    self.draw(c, repeat);
                } else {
                    self.put(c);
                }
            }
            b'#' => {
                self.add_argument();
                let [index, space, a, b, c2, ..] = self.params;
                let index = index as usize;
                if self.argument == 5 {
                    match space {
                        1 => self.set_color(index, hsl(a, c2, b)),
                        2 => self.set_color(index, rgb(a, b, c2)),
                        _ => {}
                    }
                } else if self.argument == 1 && index < MAX_COLORS {
                    self.color = index as u8;
                }
                self.reset_command();
                self.put(c);
            }
            _ => {
                self.reset_command();
                self.put(c);
            }
        }
    }

    /// The finished image, or `None` when nothing was drawn.
    pub(crate) fn finish(self) -> Option<Image> {
        if !self.started || self.width == 0 || self.height == 0 {
            return None;
        }
        let (width, height) = (self.width, self.height);
        let mut data = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            let row = y * self.stride;
            for x in 0..width {
                let color = self.palette[usize::from(self.indices[row + x])];
                let alpha = if self.transparent { self.mask[row + x] } else { 0xff };
                data.extend_from_slice(&[(color >> 16) as u8, (color >> 8) as u8, color as u8, alpha]);
            }
        }
        let image = Image::new(width as u32, height as u32, data);
        let (numerator, denominator) = self.aspect;
        if numerator == denominator {
            return Some(image);
        }
        let scaled = (numerator as usize * height / denominator as usize).clamp(1, MAX_SIZE.min(MAX_PIXELS / width));
        Some(image.scale_nearest(width as u32, scaled as u32))
    }

    fn reset_command(&mut self) {
        self.command = 0;
        self.length = 0;
        self.argument = 0;
        self.params[0] = 0;
    }

    fn add_argument(&mut self) {
        self.argument = (self.argument + 1).min(self.params.len() - 1);
        self.params[self.argument] = 0;
    }

    fn start(&mut self, width: usize, height: usize) {
        if width == 0 || height == 0 {
            return;
        }
        let width = width.min(MAX_SIZE);
        let height = height.min(MAX_SIZE).min(MAX_PIXELS / width);
        (self.width, self.height) = (width, height);
        self.stride = width;
        self.rows = (height / 6 + 1) * 6 + 1;
        self.indices = vec![0; self.stride * self.rows];
        self.mask = if self.transparent { vec![0; self.stride * self.rows] } else { Vec::new() };
        self.palette = [0; MAX_COLORS];
        self.palette[..INITIAL_COLORS.len()].copy_from_slice(&INITIAL_COLORS);
        self.color = 3;
        self.x = 0;
        self.band = 0;
        self.started = true;
    }

    fn set_color(&mut self, index: usize, color: u32) {
        if index < MAX_COLORS {
            self.palette[index] = color;
            self.color = index as u8;
        }
    }

    fn grow(&mut self, stride: usize, rows: usize) {
        let copy = |old: &[u8], old_stride: usize, old_rows: usize| {
            let mut grown = vec![0; stride * rows];
            let width = old_stride.min(stride);
            for y in 0..old_rows.min(rows) {
                grown[y * stride..y * stride + width].copy_from_slice(&old[y * old_stride..y * old_stride + width]);
            }
            grown
        };
        self.indices = copy(&self.indices, self.stride, self.rows);
        if self.transparent {
            self.mask = copy(&self.mask, self.stride, self.rows);
        }
        (self.stride, self.rows) = (stride, rows);
    }

    fn draw(&mut self, sixel: u8, repeat: usize) {
        if !self.started {
            return;
        }
        let bits = sixel - b'?';
        let top = self.band * 6;
        let bottom = top + 6;
        let max_width = MAX_SIZE.min(MAX_PIXELS / bottom.max(self.height));
        if bottom > MAX_SIZE || self.x >= max_width || self.width > max_width {
            return;
        }
        let repeat = repeat.clamp(1, max_width - self.x);
        if bottom + 1 >= self.rows || self.x + repeat >= self.stride {
            let extra = 255 + repeat;
            let stride = (self.x + extra).max(self.stride + extra).min(max_width);
            let rows = (((bottom + 256).max(self.rows + 256) / 6 + 1) * 6).min(MAX_SIZE);
            if (stride, rows) != (self.stride, self.rows) {
                self.grow(stride, rows);
            }
        }
        let end = (self.x + repeat).min(self.stride);
        for bit in 0..6 {
            if bits & (1 << bit) == 0 || top + bit >= self.rows {
                continue;
            }
            let row = (top + bit) * self.stride;
            self.indices[row + self.x..row + end].fill(self.color);
            if self.transparent {
                self.mask[row + self.x..row + end].fill(0xff);
            }
        }
        self.x += repeat;
        if bits != 0 {
            self.width = self.width.max(self.x);
            self.height = self.height.max(top + 8 - bits.leading_zeros() as usize);
        }
    }
}

fn rgb(red: u32, green: u32, blue: u32) -> u32 {
    let channel = |value: u32| value.min(100) * 255 / 100;
    channel(red) << 16 | channel(green) << 8 | channel(blue)
}

fn hsl(hue: u32, saturation: u32, lightness: u32) -> u32 {
    let hue = f64::from((hue.min(360) + 240) % 360);
    let saturation = f64::from(saturation.min(100) * 255 / 100) / 255.0;
    let lightness = f64::from(lightness.min(100) * 255 / 100) / 255.0;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = lightness - chroma / 2.0;
    let channel = |value: f64| ((value + base) * 255.0).round().clamp(0.0, 255.0) as u32;
    channel(red) << 16 | channel(green) << 8 | channel(blue)
}
