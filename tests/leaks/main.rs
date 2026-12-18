//! Leak checks: each case repeats an open and close cycle and fails when
//! the Rust heap keeps more after the cycles than after the warm-up ones.
//! Its own binary, so the counting allocator sees one case at a time.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libtest_mimic::{Arguments, Trial};
use retty_font::Fonts;
use retty_render::{CursorShape, Frame, Glyphs, Grid, Paint, Renderer, Sprites, View};
use retty_session::{Command, Options, Session, SessionEvent};
use retty_terminal::{Clipboard, ClipboardData, Terminal};
use retty_tests::encode::{base64, png};
use retty_tests::heap::{self, Counting};

#[global_allocator]
static HEAP: Counting = Counting;

/// Runs `cycle` `n` times to fill caches and settle capacities, then `n`
/// more, and fails when the heap grew over those. A collection that keeps
/// something every cycle doubles its capacity somewhere in the second run.
/// `LEAKS_TRACE` prints the heap after each cycle.
fn steady(n: usize, mut cycle: impl FnMut(usize)) {
    let trace = std::env::var_os("LEAKS_TRACE").is_some();
    let mut run = |range: std::ops::Range<usize>| {
        for i in range {
            cycle(i);
            if trace {
                eprintln!("cycle {i}: {:?}", heap::live());
            }
        }
    };
    run(0..n);
    let before = heap::live();
    run(n..2 * n);
    let after = heap::live();
    assert!(
        after.bytes <= before.bytes,
        "kept {} bytes in {} blocks over {n} cycles",
        after.bytes - before.bytes,
        after.blocks as isize - before.blocks as isize,
    );
}

/// A terminal fed as a session feeds it, taking what it reports.
struct Fed(Terminal);

impl Fed {
    fn new() -> Self {
        let mut terminal = Terminal::new(24, 80, 100);
        terminal.set_cell_pixels(8, 16);
        Self(terminal)
    }

    fn advance(&mut self, bytes: &[u8]) {
        self.0.advance(bytes);
        while let Some(job) = self.0.next_decode_job() {
            let image = job.decode();
            self.0.finish_decode(job.id(), image);
        }
        drop((self.0.take_events(), self.0.take_replies()));
    }

    fn placements(&self) -> usize {
        self.0.screen().placements().len()
    }
}

/// A kitty image of `id` in raw RGBA, placed at the cursor.
fn kitty(id: usize) -> Vec<u8> {
    let rgba = [0, 128, 255, 255].repeat(64 * 64);
    format!("\x1b_Ga=T,f=32,s=64,v=64,i={id},q=2;{}\x1b\\", base64(&rgba)).into_bytes()
}

fn sixel() -> Vec<u8> {
    format!("\x1bPq\"1;1;64;64#1;2;100;50;0{}\x1b\\", "#1!64~-".repeat(11)).into_bytes()
}

fn iterm() -> Vec<u8> {
    format!("\x1b]1337;File=inline=1;width=4;height=2:{}\x07", base64(&png(32, 32, [255, 0, 0, 255]))).into_bytes()
}

fn terminal_cases() -> Vec<(&'static str, fn())> {
    vec![
        ("terminal::lifecycle", || {
            steady(100, |i| {
                let mut t = Fed::new();
                t.advance(format!("line {i}\r\n").repeat(200).as_bytes());
                t.advance(&kitty(i + 1));
                t.advance(&sixel());
                t.advance(&iterm());
                t.advance(b"\x1b[?1049h");
                t.advance(&sixel());
            });
        }),
        ("graphics::kitty-delete-by-id", || {
            let mut t = Fed::new();
            steady(100, |i| {
                t.advance(b"\x1b[H");
                t.advance(&kitty(i + 1));
                t.advance(format!("\x1b_Ga=d,d=I,i={},q=2\x1b\\", i + 1).as_bytes());
                assert!(t.placements() == 0);
            });
        }),
        ("graphics::kitty-delete-all", || {
            let mut t = Fed::new();
            steady(100, |i| {
                t.advance(b"\x1b[H");
                t.advance(&kitty(i + 1));
                t.advance(b"\x1b_Ga=T,f=100,q=2;");
                t.advance(base64(&png(16, 16, [0, 255, 0, 255])).as_bytes());
                t.advance(b"\x1b\\");
                assert_eq!(t.placements(), 2);
                t.advance(b"\x1b_Ga=d,d=A,q=2\x1b\\");
                assert!(t.placements() == 0);
            });
        }),
        ("graphics::sixel-reset", || {
            let mut t = Fed::new();
            steady(100, |_| {
                t.advance(&sixel());
                assert_eq!(t.placements(), 1);
                t.advance(b"\x1bc");
                assert!(t.placements() == 0);
            });
        }),
        ("graphics::scrolled-out-of-history", || {
            let mut t = Fed::new();
            steady(100, |_| {
                t.advance(&sixel());
                t.advance(&iterm());
                t.advance(&b"text\r\n".repeat(200));
                assert!(t.placements() == 0);
            });
        }),
        ("graphics::alternate-screen", || {
            let mut t = Fed::new();
            steady(100, |i| {
                t.advance(b"\x1b[?1049h");
                t.advance(&kitty(i + 1));
                t.advance(&sixel());
                t.advance(b"\x1b[?1049l");
                t.advance(format!("\x1b_Ga=d,d=I,i={},q=2\x1b\\", i + 1).as_bytes());
                assert!(t.placements() == 0);
            });
        }),
    ]
}

#[derive(Clone, Default)]
struct Board(Arc<Mutex<[ClipboardData; 2]>>);

impl Clipboard for Board {
    fn read(&mut self, primary: bool) -> ClipboardData {
        self.0.lock().unwrap()[usize::from(primary)].clone()
    }

    fn write(&mut self, primary: bool, data: ClipboardData) {
        self.0.lock().unwrap()[usize::from(primary)] = data;
    }
}

fn session(script: &str) -> (Session, Receiver<SessionEvent>) {
    let (sender, events) = channel();
    let mut session = Session::new(Options::default(), Box::new(Board::default()), move |event| {
        let _ = sender.send(event);
    });
    let mut command = Command::new("/bin/sh");
    command.args = vec!["-c".into(), script.into()];
    assert!(session.run(&command));
    (session, events)
}

fn wait(events: &Receiver<SessionEvent>, done: impl Fn(&SessionEvent) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok_and(|event| done(&event)) {
        assert!(Instant::now() < deadline, "timed out");
    }
}

/// Waits for the threads of dropped sessions to end, down to `threads`.
fn reaped(threads: usize) {
    retty_pty::shutdown();
    let deadline = Instant::now() + Duration::from_secs(10);
    while heap::threads() > threads {
        assert!(Instant::now() < deadline, "{} threads still running", heap::threads() - threads);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn session_cases() -> Vec<(&'static str, fn())> {
    vec![
        ("session::exited", || {
            let threads = heap::threads();
            steady(20, |i| {
                let (session, events) = session(&format!("printf 'hello {i}\\n'"));
                wait(&events, |event| matches!(event, SessionEvent::Exited(_)));
                drop(session);
                reaped(threads);
            });
        }),
        ("session::dropped-while-running", || {
            let threads = heap::threads();
            steady(20, |_| {
                let (session, events) = session("printf 'ready\\n'; exec cat");
                wait(&events, |event| matches!(event, SessionEvent::Output));
                session.find("ready", retty_terminal::SearchMode::Exact, true);
                drop(session);
                reaped(threads);
            });
        }),
    ]
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some(Gpu { device, queue })
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Draws what `t` shows into `grid` and waits for the GPU.
fn draw(gpu: &Gpu, renderer: &mut Renderer, grid: &mut Grid, glyphs: &mut Glyphs, t: &mut Fed) {
    let mut frame = Frame::default();
    frame.update(&mut t.0, &View::default());
    let (width, height) = glyphs.atlas().cell();
    let size = (80 * width, 24 * height);
    let paint = Paint {
        cursor_shape: CursorShape::Block,
        cursor_color: None,
        scale: 1.0,
        origin: (0, 0),
        clip: None,
        text_offset: 0,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.prepare(&gpu.device, &gpu.queue, &mut encoder, grid, &frame, glyphs, &paint, size);
    renderer.render(&mut encoder, grid, &texture.create_view(&wgpu::TextureViewDescriptor::default()));
    gpu.queue.submit([encoder.finish()]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
}

fn glyphs() -> Glyphs {
    let mut fonts = Fonts::new(20.0, false);
    let font = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts/JetBrainsMonoNoNF-Regular.ttf"));
    let families = fonts.register(font.expect("a test font"));
    assert!(fonts.set_family(&families[0]));
    Glyphs::new(fonts, true, Sprites::default())
}

type Case = (&'static str, Box<dyn FnOnce() + Send>);

fn render_cases(gpu: &'static Option<Gpu>) -> Vec<Case> {
    let Some(gpu) = gpu else { return Vec::new() };
    vec![
        (
            "render::grid",
            Box::new(|| {
                let mut renderer = Renderer::new(&gpu.device, FORMAT);
                let mut glyphs = glyphs();
                let mut t = Fed::new();
                steady(50, |i| {
                    t.advance(format!("\x1b[Hpane {i}\r\n").as_bytes());
                    let mut grid = renderer.grid(&gpu.device);
                    draw(gpu, &mut renderer, &mut grid, &mut glyphs, &mut t);
                    drop(grid);
                    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                });
            }),
        ),
        (
            "render::images",
            Box::new(|| {
                let mut renderer = Renderer::new(&gpu.device, FORMAT);
                let mut glyphs = glyphs();
                let mut grid = renderer.grid(&gpu.device);
                let mut t = Fed::new();
                steady(50, |i| {
                    t.advance(b"\x1b[H");
                    t.advance(&kitty(i + 1));
                    t.advance(&sixel());
                    draw(gpu, &mut renderer, &mut grid, &mut glyphs, &mut t);
                    t.advance(b"\x1bc");
                    draw(gpu, &mut renderer, &mut grid, &mut glyphs, &mut t);
                });
            }),
        ),
    ]
}

fn main() {
    let mut args = Arguments::from_args();
    args.test_threads = Some(1);
    static GPU: std::sync::LazyLock<Option<Gpu>> = std::sync::LazyLock::new(gpu);
    let plain = [terminal_cases(), session_cases()].into_iter().flatten();
    let plain = plain.map(|(name, body)| -> Case { (name, Box::new(body)) });
    let trials = plain
        .chain(render_cases(&GPU))
        .map(|(name, body)| {
            Trial::test(name, move || {
                body();
                Ok(())
            })
        })
        .collect();
    libtest_mimic::run(&args, trials).exit();
}
