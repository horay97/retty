use std::sync::LazyLock;

use retty_font::Fonts;
use retty_render::{CursorShape, Frame, Glyphs, Grid, Paint, Renderer, Rgb, Sprites, View};
use retty_terminal::{SearchMatch, xterm_color};
use retty_tests::encode::base64;
use retty_tests::term::T;

use crate::font::fonts::load;
use crate::support::Suite;

pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const COLORS: &str = "\x1b]10;#ffffff\x07\x1b]11;#000000\x07";
const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };
const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

pub(super) struct Gpu {
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
}

pub(super) static GPU: LazyLock<Option<Gpu>> = LazyLock::new(|| {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some(Gpu { device, queue })
});

pub(super) fn gpu() -> &'static Gpu {
    GPU.as_ref().expect("a GPU adapter")
}

pub(super) struct Image {
    width: u32,
    pixels: Vec<Rgb>,
}

impl Image {
    pub(super) fn at(&self, x: u32, y: u32) -> Rgb {
        self.pixels[(y * self.width + x) as usize]
    }
}

pub(super) struct Scene {
    pub(super) t: T,
    frame: Frame,
    view: View,
    glyphs: Glyphs,
    pub(super) renderer: Renderer,
    pub(super) grid: Grid,
    paint: Paint,
    padding: (u32, u32),
}

impl Scene {
    pub(super) fn new(columns: usize, lines: usize) -> Self {
        Self::with_fonts(columns, lines, load(&["JetBrainsMonoNoNF-Regular.ttf"], 20.0))
    }

    fn with_fonts(columns: usize, lines: usize, fonts: Fonts) -> Self {
        let mut t = T::new(columns, lines);
        t.feed(COLORS);
        let renderer = Renderer::new(&gpu().device, FORMAT);
        let grid = renderer.grid(&gpu().device);
        Self {
            t,
            frame: Frame::default(),
            view: View::default(),
            glyphs: Glyphs::new(fonts, true, Sprites::default()),
            renderer,
            grid,
            paint: Paint {
                cursor_shape: CursorShape::Block,
                cursor_color: None,
                scale: 1.0,
                origin: (0, 0),
                clip: None,
                text_offset: 0,
            },
            padding: (0, 0),
        }
    }

    pub(super) fn cell(&self) -> (u32, u32) {
        self.glyphs.atlas().cell()
    }

    pub(super) fn size(&self) -> (u32, u32) {
        let (width, height) = self.cell();
        let (columns, lines) = (self.t.term.columns() as u32, self.t.term.lines() as u32);
        (columns * width + self.padding.0, lines * height + self.padding.1)
    }

    pub(super) fn draw(&mut self) -> Image {
        let mut encoder = self.prepare();
        render(&self.renderer, &self.grid, &mut encoder, self.size())
    }

    pub(super) fn prepare(&mut self) -> wgpu::CommandEncoder {
        self.frame.update(&mut self.t.term, &self.view);
        let size = self.size();
        let Gpu { device, queue } = gpu();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.renderer.prepare(
            device,
            queue,
            &mut encoder,
            &mut self.grid,
            &self.frame,
            &mut self.glyphs,
            &self.paint,
            size,
        );
        encoder
    }

    /// Draws the current frame with a renderer that has drawn nothing before.
    fn fresh(&mut self) -> Image {
        let size = self.size();
        let Gpu { device, queue } = gpu();
        let mut renderer = Renderer::new(device, FORMAT);
        let mut grid = renderer.grid(device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.prepare(device, queue, &mut encoder, &mut grid, &self.frame, &mut self.glyphs, &self.paint, size);
        render(&renderer, &grid, &mut encoder, size)
    }

    /// The coverage of the text glyph of the cell at `x` on the top row.
    fn coverage(&mut self, x: usize) -> (u32, u32, Vec<u8>) {
        let index = self.glyphs.cell(&self.frame.row(0)[x]).unwrap().text.unwrap();
        let atlas = self.glyphs.atlas();
        let region = atlas.entry(index).mask;
        let side = atlas.size();
        let mut data = Vec::new();
        for y in 0..region.height {
            let from = ((region.y + y) * side + region.x) as usize;
            data.extend_from_slice(&atlas.pixels()[from..from + region.width as usize]);
        }
        (region.width, region.height, data)
    }

    /// The pixels of the cell at `x`, `y`.
    fn pixels(&self, image: &Image, x: u32, y: u32) -> Vec<Rgb> {
        let (width, height) = self.cell();
        (0..height)
            .flat_map(|dy| (0..width).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| image.at(x * width + dx, y * height + dy))
            .collect()
    }
}

fn render(renderer: &Renderer, grid: &Grid, encoder: &mut wgpu::CommandEncoder, size: (u32, u32)) -> Image {
    read_back(encoder, size, |encoder, target| renderer.render(encoder, grid, target))
}

/// Draws into a new texture of `size` with `draw`, after what `encoder`
/// recorded, and reads it back.
pub(super) fn read_back(
    encoder: &mut wgpu::CommandEncoder,
    (width, height): (u32, u32),
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
) -> Image {
    let Gpu { device, queue } = gpu();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    draw(encoder, &texture.create_view(&wgpu::TextureViewDescriptor::default()));
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    let encoder = std::mem::replace(encoder, device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default()));
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    let pixels = (0..height)
        .flat_map(|y| (0..width).map(move |x| (y * row + x * 4) as usize))
        .map(|at| Rgb { r: data[at], g: data[at + 1], b: data[at + 2] })
        .collect();
    Image { width, pixels }
}

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

pub fn register(suite: &mut Suite) {
    let available = GPU.is_some();
    suite.optional("text-matches-the-atlas", available, || {
        let mut scene = Scene::new(4, 1);
        scene.t.feed("H\x1b[?25l");
        let image = scene.draw();
        let (width, height, coverage) = scene.coverage(0);
        for y in 0..height {
            for x in 0..width {
                let expected = coverage[(y * width + x) as usize];
                let drawn = image.at(x, y);
                assert!(drawn.r.abs_diff(expected) <= 1 && drawn.r == drawn.g && drawn.g == drawn.b, "{x},{y}");
            }
        }
    });

    suite.optional("backgrounds-and-padding", available, || {
        let mut scene = Scene::new(4, 2);
        scene.padding = (5, 7);
        scene.t.feed("\x1b]11;#102030\x07\x1b[48;2;200;0;0m  \x1b[0m\x1b[?25l");
        let image = scene.draw();
        let (width, height) = scene.cell();
        let (right, bottom) = scene.size();
        assert_eq!(image.at(width / 2, height / 2), rgb(200, 0, 0));
        assert_eq!(image.at(width + width / 2, height / 2), rgb(200, 0, 0));
        assert_eq!(image.at(2 * width + 1, 1), rgb(16, 32, 48));
        assert_eq!(image.at(right - 1, bottom - 1), rgb(16, 32, 48));
        scene.t.feed("\x1b[?5h");
        let image = scene.draw();
        assert_eq!(image.at(right - 1, bottom - 1), WHITE, "reverse video clears to the foreground");
        assert_eq!(image.at(width / 2, height / 2), WHITE);
        assert_eq!(image.at(2 * width + 1, 1), WHITE);
    });

    suite.optional("cursor/block-inverts-text", available, || {
        let mut scene = Scene::new(4, 1);
        scene.t.feed("H\r");
        let image = scene.draw();
        let (width, _, coverage) = scene.coverage(0);
        let (cell, _) = scene.cell();
        let at = |value: u8| {
            let index =
                coverage.iter().enumerate().position(|(i, &c)| c == value && (i as u32 % width) < cell).unwrap();
            (index as u32 % width, index as u32 / width)
        };
        let ((ink_x, ink_y), (blank_x, blank_y)) = (at(255), at(0));
        assert_eq!(image.at(ink_x, ink_y), BLACK);
        assert_eq!(image.at(blank_x, blank_y), WHITE);
        scene.paint.cursor_color = Some(RED);
        let image = scene.draw();
        assert_eq!(image.at(ink_x, ink_y), BLACK);
        assert_eq!(image.at(blank_x, blank_y), RED);
        scene.t.feed("\x1b[3G");
        assert_eq!(scene.draw().pixels, scene.fresh().pixels);
        let image = scene.draw();
        assert_eq!(image.at(ink_x, ink_y), WHITE);
        assert_eq!(image.at(blank_x, blank_y), BLACK);
    });

    suite.optional("cursor/bar-and-underline", available, || {
        let mut scene = Scene::new(4, 1);
        scene.paint = Paint {
            cursor_shape: CursorShape::Bar,
            cursor_color: Some(RED),
            scale: 2.0,
            origin: (0, 0),
            clip: None,
            text_offset: 0,
        };
        let image = scene.draw();
        let (width, height) = scene.cell();
        assert_eq!((image.at(0, 0), image.at(1, height - 1), image.at(2, 0)), (RED, RED, BLACK));
        scene.paint.cursor_shape = CursorShape::Underline;
        scene.paint.scale = 1.0;
        let image = scene.draw();
        assert_eq!((image.at(0, height - 1), image.at(width - 1, height - 1)), (RED, RED));
        assert_eq!((image.at(0, height - 2), image.at(width, height - 1)), (BLACK, BLACK));
    });

    suite.optional("text-offset-moves-text-over-still-backgrounds", available, || {
        let mut scene = Scene::new(2, 1);
        scene.t.feed("\x1b[41mH\x1b[0m\x1b[?25l");
        let (width, height) = scene.cell();
        let top_ink = |image: &Image| (0..height).find(|&y| (0..width).any(|x| image.at(x, y).g > 200));
        let image = scene.draw();
        let before = top_ink(&image).expect("the H is drawn");
        scene.paint.text_offset = 3;
        let image = scene.draw();
        assert_eq!(top_ink(&image), Some(before + 3));
        let red = xterm_color(1);
        assert_eq!((image.at(0, 0), image.at(width - 1, height - 1), image.at(width, 0)), (red, red, BLACK));
        assert_eq!(image.pixels, scene.fresh().pixels);
    });

    suite.optional("wide-text-in-two-colors", available, || {
        let fonts = load(&["JetBrainsMonoNoNF-Regular.ttf", "NotoEmoji-Regular.ttf"], 20.0);
        let mut scene = Scene::with_fonts(4, 1, fonts);
        scene.t.feed("\u{1f600}\x1b[?25l");
        let start = scene.t.point(1, 0);
        scene.view.search = Some(SearchMatch { start, end: start });
        let image = scene.draw();
        let left = scene.pixels(&image, 0, 0);
        let right = scene.pixels(&image, 1, 0);
        assert!(left.contains(&BLACK) && left.iter().any(|&pixel| pixel.r > 200), "white text on black");
        assert!(right.contains(&WHITE) && right.iter().any(|&pixel| pixel.r < 50), "black text on white");
    });

    suite.optional("underline-in-its-own-color", available, || {
        let mut scene = Scene::new(4, 1);
        scene.t.feed("\x1b[4;58;2;255;0;0mx\x1b[?25l");
        let image = scene.draw();
        let pixels = scene.pixels(&image, 0, 0);
        assert!(pixels.contains(&RED));
        assert!(pixels.contains(&WHITE));
        assert!(pixels.iter().all(|pixel| pixel.g == pixel.b), "only red, white and gray");
    });

    suite.optional("updates-match-a-fresh-renderer", available, || {
        let mut scene = Scene::new(20, 6);
        scene.t.set_history(100);
        let steps: &[&str] = &[
            "hello \x1b[1mbold\x1b[0m \x1b[31mred\x1b[0m",
            "\r\n\x1b[44m  blue  \x1b[0m\x1b[4m_under_\x1b[0m",
            "\x1b[2;3H\x1b[K\x1b[7minverse\x1b[0m",
            "\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7",
            "\x1b[3;5H\x1b[2 q",
            "\x1b]11;#202020\x07",
            "\x1b[2J\x1b[H\u{4e2d}\u{6587}\x1b[9mstrike",
        ];
        for (step, bytes) in steps.iter().enumerate() {
            scene.t.feed(bytes);
            let drawn = scene.draw();
            assert!(drawn.pixels == scene.fresh().pixels, "step {step}");
        }
        scene.t.resize(12, 4);
        let drawn = scene.draw();
        assert!(drawn.pixels == scene.fresh().pixels, "resize");
    });

    suite.optional("full-atlas-resets-then-grows", available, || {
        let mut scene = Scene::with_fonts(40, 28, load(&["JetBrainsMonoNoNF-Regular.ttf"], 200.0));
        let spacing = |c: &char| !matches!(c, '\u{ad}' | '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}');
        let printable = ('\u{21}'..='\u{7e}').chain('\u{a1}'..='\u{52f}').chain('\u{1e00}'..='\u{1eff}');
        let text: String = printable.filter(spacing).take(1100).collect();
        scene.t.feed(&text);
        let generation = scene.glyphs.generation();
        let encoder = scene.prepare();
        gpu().queue.submit([encoder.finish()]);
        assert_ne!(scene.glyphs.generation(), generation, "the atlas was reset");
        assert!(scene.glyphs.atlas().allow_large());
        assert_eq!(scene.glyphs.atlas().size(), 8192);
        let drawn = scene.frame.cells().iter().filter(|cell| scene.glyphs.cell(cell).unwrap().text.is_some()).count();
        assert_eq!(drawn, 1100);
    });

    suite.optional("images/layers", available, || {
        let mut scene = Scene::new(6, 2);
        let (width, height) = scene.cell();
        scene.t.term.set_cell_pixels(width, height);
        scene.t.feed("XX\x1b[44mXX\x1b[0m\x1b[H\x1b[?25l");
        let red = base64(&[255, 0, 0, 255]);
        let blue = xterm_color(4);
        let place = |scene: &mut Scene, z: i64| {
            scene.t.apc("a=d,d=A,q=2");
            scene.t.apc(format!("a=T,f=32,s=1,v=1,c=4,r=1,z={z},C=1,q=2;{red}"));
            scene.draw()
        };
        let image = place(&mut scene, -1);
        let (slot, _, coverage) = scene.coverage(0);
        let at = |value: u8| {
            let index =
                (0..coverage.len()).find(|&i| coverage[i] == value && (i as u32 % slot) < width).unwrap() as u32;
            (index % slot, index / slot)
        };
        let (ink, blank) = (at(255), at(0));
        let pixel = |image: &Image, column: u32, (x, y): (u32, u32)| image.at(column * width + x, y);

        assert_eq!((pixel(&image, 0, ink), pixel(&image, 0, blank)), (WHITE, RED), "under the text");
        assert_eq!((pixel(&image, 2, ink), pixel(&image, 2, blank)), (WHITE, RED), "over cell backgrounds");
        let image = place(&mut scene, 1);
        assert_eq!((pixel(&image, 0, ink), pixel(&image, 2, ink)), (RED, RED), "over the text");
        let image = place(&mut scene, -1_073_741_825);
        assert_eq!((pixel(&image, 0, ink), pixel(&image, 0, blank)), (WHITE, RED));
        assert_eq!(pixel(&image, 2, blank), blue, "under cell backgrounds");
        assert_eq!(image.at(width / 2, height + height / 2), BLACK, "only where it is placed");
        scene.t.apc("a=d,d=A,q=2");
        assert_eq!(pixel(&scene.draw(), 0, blank), BLACK, "deleted");
    });

    suite.optional("images/alpha-and-scaling", available, || {
        let mut scene = Scene::new(4, 2);
        let (width, height) = scene.cell();
        scene.t.term.set_cell_pixels(width, height);
        scene.t.apc(format!("a=T,f=32,s=1,v=1,c=1,r=1,C=1,q=2;{}", base64(&[255, 0, 0, 128])));
        scene.t.feed("\x1b[?25l");
        let image = scene.draw();
        for (x, y) in [(0, 0), (width - 1, height - 1), (width / 2, height / 2)] {
            let pixel = image.at(x, y);
            assert!(pixel.r.abs_diff(128) <= 1 && pixel.g == 0 && pixel.b == 0, "{pixel:?}");
        }
        assert_eq!(image.at(width, 0), BLACK);
        assert_eq!(image.at(0, height), BLACK);
    });

    let emoji = available && {
        let mut fonts = Fonts::new(20.0, true);
        fonts.set_family("Apple Color Emoji") && fonts.set_family("Menlo")
    };
    suite.optional("color-glyphs", emoji, || {
        let mut fonts = Fonts::new(20.0, true);
        fonts.set_family("Menlo");
        let mut scene = Scene::with_fonts(4, 1, fonts);
        scene.t.feed("\u{1f600}\x1b[2m\u{1f600}\x1b[?25l");
        let image = scene.draw();
        let full = scene.pixels(&image, 0, 0);
        let faint = scene.pixels(&image, 2, 0);
        assert!(full.iter().any(|pixel| pixel.r > 200 && pixel.b < 100), "yellow");
        let brightest = |pixels: &[Rgb]| pixels.iter().map(|pixel| u32::from(pixel.r)).max().unwrap();
        let (full, faint) = (brightest(&full), brightest(&faint));
        assert!(faint.abs_diff(full / 2) <= 2, "faint {faint} full {full}");
    });
}
