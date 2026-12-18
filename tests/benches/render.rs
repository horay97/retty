use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use retty_font::Fonts;
use retty_render::{CursorShape, Frame, FrameCell, Glyphs, Paint, Renderer, Rgb, Sprites, Style, Text, View};
use retty_terminal::Terminal;

const LINES: usize = 50;
const COLUMNS: usize = 200;

/// A line of colored words, bold and underlined runs, and wide characters.
fn line(n: usize) -> String {
    let mut line = String::new();
    let mut width = 0;
    let mut word = n;
    while width < COLUMNS - 12 {
        word += 1;
        let text = match word % 7 {
            0 => "界面文字",
            3 => "naïve",
            _ => "terminal",
        };
        line.push_str(&format!("\x1b[{};38;5;{}m{text}\x1b[0m ", [0, 1, 4, 2][word % 4], word % 256));
        width += if word.is_multiple_of(7) { 9 } else { text.chars().count() + 1 };
    }
    line
}

fn terminal() -> Terminal {
    let mut terminal = Terminal::new(LINES, COLUMNS, 1000);
    for n in 0..LINES * 2 {
        terminal.advance(format!("\r\n{}", line(n)).as_bytes());
    }
    terminal
}

fn frame(c: &mut Criterion) {
    let mut group = c.benchmark_group("frame");
    let lines: Vec<String> = (0..64).map(|n| format!("\r\n{}", line(n))).collect();
    for name in ["full", "row", "scroll", "idle"] {
        group.bench_function(name, |b| {
            let mut terminal = terminal();
            let mut frame = Frame::default();
            let mut view = View::default();
            frame.update(&mut terminal, &view);
            let mut n = 0;
            b.iter(|| {
                n += 1;
                match name {
                    "full" => view.bold = !view.bold,
                    "row" => terminal.advance(if n % 2 == 0 { b"\x1b[10;10Hx" } else { b"\x1b[10;10Hy" }),
                    "scroll" => terminal.advance(lines[n % lines.len()].as_bytes()),
                    _ => {}
                }
                frame.update(&mut terminal, black_box(&view));
                black_box(frame.dirty().len())
            });
        });
    }
    group.finish();
}

/// Rows of code full of ligatures, rebuilt with and without shaping them.
fn code(c: &mut Criterion) {
    let path =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf");
    let mut fonts = Fonts::new(20.0, false);
    let family = fonts.register(std::fs::read(path).unwrap()).remove(0);
    assert!(fonts.set_family(&family));
    let mut glyphs = Glyphs::new(fonts, true, Sprites::default());
    let code = "\x1b[33mif\x1b[0m a != b && c->d >= e || f <= g { x === y; h |> i; j <=> k; } // www ";
    let lines: Vec<String> = (0..64).map(|n| format!("\r\n{n:4} {}", code.repeat(3))).collect();
    let unique: Vec<String> = (0..4096)
        .map(|n| {
            format!(
                "\r\n{n:4} {}",
                format!("a{n} != b{n} && c{n}->d{n} >= e{n} || f{n} <= g{n} {{ x{n} === y{n}; }} ").repeat(2)
            )
        })
        .collect();
    let mut group = c.benchmark_group("code");
    let cases = [
        ("full", false),
        ("full-ligatures", true),
        ("scroll", false),
        ("scroll-ligatures", true),
        ("unique", false),
        ("unique-ligatures", true),
    ];
    for (name, ligatures) in cases {
        group.bench_function(name, |b| {
            let mut terminal = Terminal::new(LINES, COLUMNS, 1000);
            for line in &lines {
                terminal.advance(line.as_bytes());
            }
            let mut frame = Frame::default();
            let mut view = View::default();
            let mut n = 0;
            b.iter(|| {
                n += 1;
                if name.starts_with("full") {
                    view.bold = !view.bold;
                } else if name.starts_with("unique") {
                    terminal.advance(unique[n % unique.len()].as_bytes());
                } else {
                    terminal.advance(lines[n % lines.len()].as_bytes());
                }
                if ligatures {
                    frame.update_ligatures(&mut terminal, black_box(&view), &mut glyphs);
                } else {
                    frame.update(&mut terminal, black_box(&view));
                }
                black_box(frame.dirty().len())
            });
        });
    }
    group.finish();
}

/// Each printable character of a set in the four faces.
fn cells(points: impl Iterator<Item = char> + Clone, width: u8) -> Vec<FrameCell> {
    let fg = Rgb { r: 255, g: 255, b: 255 };
    [Style::empty(), Style::BOLD, Style::ITALIC, Style::BOLD | Style::ITALIC]
        .into_iter()
        .flat_map(|style| {
            points.clone().map(move |c| FrameCell { text: Text::Char(c), fg, style, width, ..FrameCell::default() })
        })
        .collect()
}

fn glyphs(c: &mut Criterion) {
    let mut bar_font = Fonts::new(48.0, false);
    let path =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf");
    let family = bar_font.register(std::fs::read(path).unwrap()).remove(0);
    assert!(bar_font.set_family(&family));
    let mut bar = Glyphs::new(bar_font, true, Sprites::default());
    let mut terminal = Terminal::new(1, 88, 0);
    let mut frame = Frame::default();
    c.bench_function("status/redraw", |b| {
        let mut minute = 0;
        b.iter(|| {
            minute = (minute + 1) % 60;
            terminal.advance(format!("\r 1:shell  2:editor \x1b[75G 14/12  12:{minute:02} ").as_bytes());
            frame.update_labels(&mut terminal, &mut bar);
            for cell in frame.cells() {
                black_box(bar.cell(cell).unwrap());
            }
        });
    });
    let mut fonts = Fonts::new(20.0, true);
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts/JetBrainsMonoNoNF-Regular.ttf");
    let family = fonts.register(std::fs::read(font).expect("a test font")).remove(0);
    assert!(fonts.set_family(&family));
    let mut glyphs = Glyphs::new(fonts, true, Sprites::default());
    let ascii = cells('!'..='~', 1);
    let han = cells('\u{4e00}'..'\u{4e5e}', 2);
    let symbols = cells(['α', 'β', 'ж', '€', '→', '✓', 'λ', '∑'].into_iter(), 1);
    let mut group = c.benchmark_group("glyphs");
    for (name, cells) in [("ascii-miss", &ascii), ("han-miss", &han), ("symbols-miss", &symbols)] {
        group.throughput(criterion::Throughput::Elements(cells.len() as u64));
        group.bench_function(name, |b| {
            b.iter(|| {
                glyphs.reset(false);
                for cell in cells {
                    black_box(glyphs.cell(cell).expect("room"));
                }
            });
        });
    }
    glyphs.reset(false);
    for cell in &ascii {
        glyphs.cell(cell).expect("room");
    }
    group.throughput(criterion::Throughput::Elements(ascii.len() as u64));
    group.bench_function("ascii-hit", |b| {
        b.iter(|| {
            for cell in &ascii {
                black_box(glyphs.cell(cell).expect("room"));
            }
        });
    });
    group.finish();
}

/// The CPU time of a frame: updating the frame, preparing its geometry and
/// atlas, encoding the pass and submitting it.
fn gpu(c: &mut Criterion) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
    let mut fonts = Fonts::new(20.0, true);
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts/JetBrainsMonoNoNF-Regular.ttf");
    let family = fonts.register(std::fs::read(font).expect("a test font")).remove(0);
    assert!(fonts.set_family(&family));
    let mut glyphs = Glyphs::new(fonts, true, Sprites::default());
    let (width, height) = glyphs.atlas().cell();
    let size = (width * COLUMNS as u32, height * LINES as u32);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view_target = target.create_view(&wgpu::TextureViewDescriptor::default());
    let paint = Paint {
        cursor_shape: CursorShape::Block,
        cursor_color: None,
        scale: 1.0,
        origin: (0, 0),
        clip: None,
        text_offset: 0,
    };
    let lines: Vec<String> = (0..64).map(|n| format!("\r\n{}", line(n))).collect();
    let mut group = c.benchmark_group("gpu");
    for name in ["full", "row", "scroll", "cursor", "idle"] {
        group.bench_function(name, |b| {
            let mut terminal = terminal();
            let mut frame = Frame::default();
            let mut view = View::default();
            let mut renderer = Renderer::new(&device, format);
            let mut grid = renderer.grid(&device);
            for bold in [false, true, false] {
                view.bold = bold;
                frame.update(&mut terminal, &view);
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                renderer.prepare(&device, &queue, &mut encoder, &mut grid, &frame, &mut glyphs, &paint, size);
                queue.submit([encoder.finish()]);
            }
            let mut n = 0;
            b.iter(|| {
                n += 1;
                match name {
                    "full" => view.bold = !view.bold,
                    "row" => terminal.advance(if n % 2 == 0 { b"\x1b[10;10Hx" } else { b"\x1b[10;10Hy" }),
                    "scroll" => terminal.advance(lines[n % lines.len()].as_bytes()),
                    "cursor" => terminal.advance(if n % 2 == 0 { b"\x1b[10;10H" } else { b"\x1b[20;30H" }),
                    _ => {}
                }
                frame.update(&mut terminal, &view);
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                renderer.prepare(&device, &queue, &mut encoder, &mut grid, &frame, &mut glyphs, &paint, size);
                renderer.render(&mut encoder, &grid, &view_target);
                queue.submit([encoder.finish()]);
                device.poll(wgpu::PollType::Poll).expect("a device");
            });
        });
    }
    group.finish();
}

criterion_group!(benches, frame, code, glyphs, gpu);
criterion_main!(benches);
