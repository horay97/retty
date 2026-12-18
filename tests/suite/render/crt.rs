use retty_render::{Crt, Effects, Rasterization, Rgb, Screen};

use super::gpu::{FORMAT, GPU, Gpu, Image, Scene, gpu, read_back};
use crate::support::Suite;

const AMBER: Rgb = Rgb { r: 0xff, g: 0x81, b: 0x00 };

/// A terminal drawn through the CRT passes into a window `factor` times
/// the capture's size.
struct Tube {
    scene: Scene,
    crt: Crt,
    screen: Screen,
}

impl Tube {
    fn new(text: &str, factor: u32) -> Self {
        let mut scene = Scene::new(4, 2);
        scene.t.feed(text);
        scene.t.feed("\x1b[?25l");
        let (width, height) = scene.size();
        let screen = Screen {
            window: ((width * factor) as f32, (height * factor) as f32),
            scale: 1.0,
            virtual_size: (width as f32, height as f32),
            capture: (width, height),
            native: None,
            burn_in: (width, height),
            font_scaling: 1.0,
        };
        let Gpu { device, queue } = gpu();
        Self { scene, crt: Crt::new(device, queue, FORMAT), screen }
    }

    fn window(&self) -> (u32, u32) {
        (self.screen.window.0 as u32, self.screen.window.1 as u32)
    }

    /// Draws the terminal into the capture and the screen at `time`.
    fn show(&mut self, effects: &Effects, time: f32) -> Image {
        self.frame(effects, time, true)
    }

    /// Draws the screen at `time` without a new terminal frame.
    fn tick(&mut self, effects: &Effects, time: f32) -> Image {
        self.frame(effects, time, false)
    }

    fn frame(&mut self, effects: &Effects, time: f32, drawn: bool) -> Image {
        let Gpu { device, queue } = gpu();
        self.crt.configure(device, queue, effects, &self.screen, time);
        let mut encoder = self.scene.prepare();
        if drawn {
            self.scene.renderer.render(&mut encoder, &self.scene.grid, self.crt.capture().unwrap());
        }
        let window = self.window();
        let crt = &mut self.crt;
        read_back(&mut encoder, window, |encoder, target| crt.render(queue, encoder, target, time, drawn))
    }

    /// The center of the cell at `x`, `y` in the window.
    fn center(&self, x: u32, y: u32) -> (u32, u32) {
        let (width, height) = self.scene.cell();
        let factor = self.window().0 / self.scene.size().0;
        ((x * width + width / 2) * factor, (y * height + height / 2) * factor)
    }
}

/// Effects that leave the picture as it is, apart from the static noise,
/// while still drawing through the CRT.
fn neutral() -> Effects {
    Effects { custom_colors: false, rasterization: Rasterization::None, ..Effects::default() }
}

fn near(color: Rgb, expected: Rgb, tolerance: u8) -> bool {
    color.r.abs_diff(expected.r) <= tolerance
        && color.g.abs_diff(expected.g) <= tolerance
        && color.b.abs_diff(expected.b) <= tolerance
}

fn byte(value: f32) -> u8 {
    (value * 255.0).round() as u8
}

fn amber() -> Effects {
    Effects {
        font_color: AMBER,
        saturation: 0.2,
        contrast: 0.8,
        chroma: 0.0,
        rasterization: Rasterization::None,
        ..Effects::default()
    }
}

pub fn register(suite: &mut Suite) {
    suite.test("colors-follow-saturation-and-contrast", || {
        let (font, background) = amber().colors();
        let expected_font = [0.94, 142.0 / 255.0 * 0.94, 26.0 / 255.0 * 0.94];
        let expected_background = [0.06, 142.0 / 255.0 * 0.06, 26.0 / 255.0 * 0.06];
        for (value, expected) in font.iter().chain(&background).zip(expected_font.iter().chain(&expected_background)) {
            assert!((value - expected).abs() < 1e-6, "{font:?} {background:?}");
        }
    });

    suite.test("pointer-follows-the-curvature", || {
        let screen = Screen {
            window: (1024.0, 1024.0),
            scale: 1.0,
            virtual_size: (1024.0, 1024.0),
            capture: (1024, 1024),
            native: None,
            burn_in: (1024, 1024),
            font_scaling: 1.0,
        };
        let flat = Effects::default();
        for uv in [(0.0, 0.0), (0.3, 0.8), (1.0, 1.0)] {
            assert_eq!(retty_render::crt::distort(&flat, &screen, uv), uv, "a flat screen maps straight");
        }
        let curved = Effects { screen_curvature: 0.5, ..Effects::default() };
        let center = retty_render::crt::distort(&curved, &screen, (0.5, 0.5));
        assert!((center.0 - 0.5).abs() < 1e-6 && (center.1 - 0.5).abs() < 1e-6, "{center:?}");
        let (x, y) = retty_render::crt::distort(&curved, &screen, (0.1, 0.9));
        assert!(x < 0.1 && y > 0.9, "a corner reaches past the edge it shows: {x} {y}");
        let framed = Effects { frame_size: 0.5, ..Effects::default() };
        let (x, _) = retty_render::crt::distort(&framed, &screen, (0.0, 0.5));
        assert!(x < 0.0, "the frame covers the capture's edge: {x}");
    });

    suite.test("input-method-cursor-maps-back-through-the-curvature", || {
        let screen = |window: (f32, f32)| Screen {
            window,
            scale: 2.0,
            virtual_size: window,
            capture: (window.0 as u32 * 2, window.1 as u32 * 2),
            native: None,
            burn_in: (window.0 as u32 * 2, window.1 as u32 * 2),
            font_scaling: 1.0,
        };
        let flat = Effects::default();
        assert_eq!(retty_render::crt::undistort(&flat, &screen((800.0, 600.0)), (0.3, 0.8)), (0.3, 0.8));
        let curved = Effects { screen_curvature: 1.0, frame_size: 1.0, ..Effects::default() };
        for window in [(1600.0, 1000.0), (400.0, 300.0)] {
            let screen = screen(window);
            for uv in [(0.0, 0.0), (0.5, 0.5), (0.02, 0.97), (0.7, 0.1), (1.0, 1.0)] {
                let (x, y) = retty_render::crt::undistort(&curved, &screen, uv);
                assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y), "{uv:?} -> {x} {y}");
                let back = retty_render::crt::distort(&curved, &screen, (x, y));
                assert!((back.0 - uv.0).abs() < 1e-4 && (back.1 - uv.1).abs() < 1e-4, "{window:?} {uv:?} -> {back:?}");
            }
        }
    });

    suite.test("titlebar-runs-on-from-the-screen", || {
        let background = Rgb::new(0x20, 0x40, 0x60);
        let flat = Effects { brightness: 0.5, custom_colors: false, ..Effects::default() };
        let plain = flat.titlebar_color(background);
        assert_eq!(plain.map(|c| (c * 255.0).round()), [32.0, 64.0, 96.0], "a frameless screen's background");
        let lit = Effects { ambient_light: 0.5, ..flat }.titlebar_color(background);
        assert!(lit.iter().zip(plain).all(|(lit, plain)| *lit < plain), "ambient light darkens it: {lit:?}");
        let framed = Effects { frame_size: 0.2, frame_shininess: 0.0, ..flat };
        let frame = framed.titlebar_color(background);
        assert!(frame.iter().zip(plain).any(|(frame, plain)| (frame - plain).abs() > 0.01), "the frame tints it");
        let custom = Effects { custom_colors: true, ..flat }.titlebar_color(Rgb::new(0xff, 0xff, 0xff));
        assert_ne!(custom, [1.0; 3], "custom colors ignore the scheme's background");
    });

    suite.test("direct-only-without-effects", || {
        assert!(Effects::default().direct());
        assert!(neutral().direct());
        assert!(!Effects { bloom: 0.1, ..Effects::default() }.direct());
        assert!(!Effects { rasterization: Rasterization::Scanlines, ..Effects::default() }.direct());
        assert!(!Effects { screen_radius: 12.0, ..neutral() }.direct());
        assert!(!amber().direct());
        assert!(!Effects::default().animated());
        assert!(Effects { burn_in: 0.2, ..Effects::default() }.animated());
        assert!(Effects { static_noise: 0.1, ..Effects::default() }.animated());
    });

    let available = GPU.is_some();
    suite.optional("neutral-effects-keep-the-picture", available, || {
        let mut tube = Tube::new("A\u{2588}", 1);
        let plain = tube.scene.draw();
        let image = tube.show(&neutral(), 1.0);
        let (width, height) = tube.window();
        for y in 0..height {
            for x in 0..width {
                assert!(near(image.at(x, y), plain.at(x, y), 4), "{x},{y}: {:?} {:?}", image.at(x, y), plain.at(x, y));
            }
        }
    });

    suite.optional("native-texture-scales-by-whole-pixels", available, || {
        let mut tube = Tube::new("A\u{2588}g", 1);
        let (width, height) = tube.scene.size();
        tube.screen = Screen {
            window: ((width * 2) as f32, (height * 3) as f32),
            capture: (width * 2, height * 3),
            native: Some((width, height)),
            ..tube.screen
        };
        let plain = tube.scene.draw();
        let image = tube.show(&neutral(), 1.0);
        for y in 0..height * 3 {
            for x in 0..width * 2 {
                let expected = plain.at(x / 2, y / 3);
                assert!(near(image.at(x, y), expected, 4), "{x},{y}: {:?} {expected:?}", image.at(x, y));
            }
        }
    });

    suite.optional("chroma-tints-grey-levels", available, || {
        let mut tube = Tube::new("A\u{2588}", 1);
        let effects = amber();
        let (font, background) = effects.colors();
        let image = tube.show(&effects, 1.0);
        let white = 0.21 + 0.72 + 0.04;
        let lit = |channel: usize| byte(background[channel] * (1.0 - white) + font[channel] * white);
        let (x, y) = tube.center(1, 0);
        assert!(near(image.at(x, y), Rgb::new(lit(0), lit(1), lit(2)), 4), "{:?}", image.at(x, y));
        let (x, y) = tube.center(3, 1);
        let expected = Rgb::new(byte(background[0]), byte(background[1]), byte(background[2]));
        assert!(near(image.at(x, y), expected, 4), "{:?}", image.at(x, y));
    });

    suite.optional("corner-radius-in-pixels", available, || {
        let mut tube = Tube::new("\x1b]11;#ffffff\x07", 2);
        let square = tube.show(&Effects { ambient_light: 0.01, ..neutral() }, 1.0);
        let rounded = tube.show(&Effects { screen_radius: 16.0, ..neutral() }, 1.0);
        assert!(square.at(1, 1).r > 240);
        assert!(rounded.at(1, 1).r < 200);
        assert!(rounded.at(8, 8).r > 240);
    });

    suite.optional("brightness-scales-the-picture", available, || {
        let mut tube = Tube::new("\x1b]11;#646464\x07", 1);
        let image = tube.show(&Effects { brightness: 1.0, ..neutral() }, 1.0);
        let (x, y) = tube.center(2, 1);
        assert!(near(image.at(x, y), Rgb::new(150, 150, 150), 4), "{:?}", image.at(x, y));
    });

    suite.optional("grain-only-with-crt-effects", available, || {
        let mut tube = Tube::new("\x1b]11;#646464\x07", 4);
        let (width, height) = tube.window();
        let mut uniform = |effects: Effects| {
            assert!(!effects.direct());
            let image = tube.show(&effects, 1.0);
            let first = image.at(0, 0);
            (0..height).all(|y| (0..width).all(|x| image.at(x, y) == first))
        };
        for effects in [
            Effects { brightness: 0.49, ..neutral() },
            Effects { brightness: 1.0, ..neutral() },
            Effects { window_opacity: 0.5, ..neutral() },
            Effects { window_scaling: 0.5, ..neutral() },
            Effects { brightness: 0.8, ..amber() },
        ] {
            assert!(uniform(effects), "{effects:?}");
        }
        for effects in [
            Effects { rgb_shift: 0.1, ..neutral() },
            Effects { jitter: 0.1, ..neutral() },
            Effects { burn_in: 0.1, ..neutral() },
            Effects { horizontal_sync: 0.1, ..neutral() },
        ] {
            assert!(!uniform(effects), "{effects:?}");
        }
    });

    suite.optional("flicker-dims-on-average", available, || {
        let mut tube = Tube::new("\x1b]11;#c8c8c8\x07", 1);
        let (x, y) = tube.center(2, 1);
        let steady = f32::from(tube.show(&neutral(), 1.0).at(x, y).g);
        let effects = Effects { flickering: 1.0, ..neutral() };
        let times = (0..64).map(|i| 0.5 + i as f32 * 0.637);
        let mean = times.map(|time| f32::from(tube.show(&effects, time).at(x, y).g)).sum::<f32>() / 64.0;
        assert!((0.7..0.85).contains(&(mean / steady)), "{mean} of {steady}");
    });

    suite.optional("curvature-shows-the-frame", available, || {
        let mut tube = Tube::new("\x1b]11;#ffffff\x07", 2);
        let image = tube.show(&Effects { screen_curvature: 0.5, frame_size: 0.5, ..neutral() }, 1.0);
        let (width, height) = tube.window();
        assert!(near(image.at(width / 2, height / 2), Rgb::new(255, 255, 255), 4));
        for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)] {
            assert!(image.at(x, y).r < 128, "{x},{y}: {:?}", image.at(x, y));
        }
    });

    suite.optional("burn-in-fades", available, || {
        let mut tube = Tube::new("\u{2588}", 1);
        let effects = Effects { burn_in: 0.5, ..neutral() };
        let (x, y) = tube.center(0, 0);
        assert!(near(tube.show(&effects, 1.0).at(x, y), Rgb::new(255, 255, 255), 4));
        tube.scene.t.feed("\x1b[H ");
        let ghost = tube.show(&effects, 1.05).at(x, y);
        assert!(near(ghost, Rgb::new(166, 166, 166), 6), "{ghost:?}");
        let faded = tube.tick(&effects, 3.0).at(x, y);
        assert!(near(faded, Rgb::new(0, 0, 0), 4), "{faded:?}");
    });

    suite.optional("bloom-padding-at-texture-limit", available, || {
        let mut tube = Tube::new("\x1b]11;#ffffff\x07", 1);
        let limit = gpu().device.limits().max_texture_dimension_2d as f32;
        let effects = Effects { bloom: 0.6, bloom_quality: 1.0, ..neutral() };
        for window in [(limit, 64.0), (64.0, limit)] {
            tube.screen.window = window;
            let image = tube.show(&effects, 1.0);
            let (width, height) = tube.window();
            assert!(image.at(width / 2, height / 2).r > 240);
        }
    });

    suite.optional("bloom-spreads-light", available, || {
        let text = " \u{2588}";
        let (x, y) = Tube::new(text, 1).center(2, 0);
        let plain = Tube::new(text, 1).show(&neutral(), 1.0).at(x, y);
        let bloomed = Tube::new(text, 1).show(&Effects { bloom: 1.0, ..neutral() }, 1.0).at(x, y);
        assert!(plain.r <= 4, "{plain:?}");
        assert!(bloomed.r > plain.r + 8, "{bloomed:?}");
    });

    suite.optional("scanlines-shade-each-virtual-pixel", available, || {
        let mut tube = Tube::new("\x1b]11;#808080\x07", 4);
        let image = tube.show(&Effects { rasterization: Rasterization::Scanlines, ..neutral() }, 1.0);
        let x = tube.window().0 / 2;
        for row in [8, 12, 40] {
            let (edge, middle) = (image.at(x, row).r, image.at(x, row + 1).r);
            assert!(middle > edge + 15, "row {row}: {edge} {middle}");
        }
    });

    suite.optional("every-variant-draws", available, || {
        let rasters = [
            Rasterization::None,
            Rasterization::Scanlines,
            Rasterization::Pixels,
            Rasterization::Subpixels,
            Rasterization::Modern,
        ];
        let everything = Effects {
            font_color: AMBER,
            ambient_light: 0.3,
            bloom: 0.6,
            burn_in: 0.3,
            chroma: 0.2,
            flickering: 0.1,
            glowing_line: 0.2,
            horizontal_sync: 0.1,
            jitter: 0.2,
            rgb_shift: 0.1,
            screen_curvature: 0.3,
            screen_radius: 27.0,
            static_noise: 0.1,
            frame_size: 0.1,
            frame_shininess: 0.3,
            window_opacity: 0.8,
            ..Effects::default()
        };
        let mut tube = Tube::new("A\u{2588}", 2);
        let mut time = 1.0;
        for rasterization in rasters {
            for effects in [
                everything,
                neutral(),
                Effects { frame_shininess: 0.3, ..neutral() },
                Effects { chroma: 0.0, ..everything },
            ] {
                time += 0.05;
                tube.show(&Effects { rasterization, ..effects }, time);
                tube.tick(&Effects { rasterization, ..effects }, time + 0.01);
            }
        }
    });
}
