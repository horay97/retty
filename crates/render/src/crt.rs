//! The CRT pipeline. The terminal is drawn into a capture texture; the
//! static pass curves it, shifts its colors and adds bloom, and the dynamic
//! pass turns that into the screen with noise, jitter, burn-in,
//! rasterization, the chroma tint and the display frame.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use crate::Rgb;

/// The format of the capture and of every intermediate texture.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const NOISE: &[u8] = include_bytes!("../../../assets/noise.png");
const NOISE_SIZE: f32 = 512.0;
const BLOOM_PADDING: f32 = 64.0;
const BLOOM_LEVELS: usize = 6;
const CURVATURE_SIZE: f32 = 0.6;
const MIN_BURN_IN_FADE: f32 = 0.16;
const MAX_BURN_IN_FADE: f32 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rasterization {
    None,
    Scanlines,
    Pixels,
    Subpixels,
    #[default]
    Modern,
}

/// A profile's CRT settings, as its sliders store them. The default draws
/// the terminal unchanged, as the Simple profile does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effects {
    pub font_color: Rgb,
    pub background_color: Rgb,
    pub frame_color: Rgb,
    /// The `retty` color scheme, whose grey levels the font and
    /// background colors tint.
    pub custom_colors: bool,
    pub saturation: f32,
    pub contrast: f32,
    pub chroma: f32,
    pub brightness: f32,
    pub ambient_light: f32,
    pub bloom: f32,
    pub bloom_quality: f32,
    pub burn_in: f32,
    pub static_noise: f32,
    pub glowing_line: f32,
    pub jitter: f32,
    pub horizontal_sync: f32,
    pub flickering: f32,
    pub rgb_shift: f32,
    pub screen_curvature: f32,
    pub screen_radius: f32,
    pub frame_size: f32,
    pub frame_shininess: f32,
    pub rasterization: Rasterization,
    pub window_opacity: f32,
    pub window_scaling: f32,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            font_color: Rgb::new(0xff, 0xff, 0xff),
            background_color: Rgb::new(0, 0, 0),
            frame_color: Rgb::new(0xc0, 0xc0, 0xc0),
            custom_colors: true,
            saturation: 0.0,
            contrast: 1.0,
            chroma: 1.0,
            brightness: 0.5,
            ambient_light: 0.0,
            bloom: 0.0,
            bloom_quality: 0.5,
            burn_in: 0.0,
            static_noise: 0.0,
            glowing_line: 0.0,
            jitter: 0.0,
            horizontal_sync: 0.0,
            flickering: 0.0,
            rgb_shift: 0.0,
            screen_curvature: 0.0,
            screen_radius: 0.0,
            frame_size: 0.0,
            frame_shininess: 0.0,
            rasterization: Rasterization::Modern,
            window_opacity: 1.0,
            window_scaling: 1.0,
        }
    }
}

impl Effects {
    /// The font and background colors after saturation and contrast.
    #[must_use]
    pub fn colors(&self) -> ([f32; 3], [f32; 3]) {
        let saturated =
            mix(channels(self.font_color), [1.0; 3], self.saturation * 0.5).map(|c| (c * 255.0).round() / 255.0);
        let background = channels(self.background_color);
        let weight = 0.7 + self.contrast * 0.3;
        (mix(background, saturated, weight), mix(saturated, background, weight))
    }

    /// The color the window's title bar takes to run on from the screen and
    /// its frame, given the terminal's default background.
    #[must_use]
    pub fn titlebar_color(&self, default_background: Rgb) -> [f32; 3] {
        let background = if self.custom_colors {
            self.colors().1
        } else {
            channels(default_background).map(|c| (c * lint(0.5, 1.5, self.brightness)).clamp(0.0, 1.0))
        };
        if self.frame_size > 0.0 || self.screen_curvature > 0.0 {
            let frame = self.frame_color().map(|c| (c * 0.33).clamp(0.0, 1.0));
            mix(background, frame, 1.0 - self.frame_shininess * 0.4)
        } else if self.frame_enabled() {
            background.map(|c| c * (1.0 - 0.3 * self.ambient_light))
        } else {
            background
        }
    }

    fn frame_color(&self) -> [f32; 3] {
        let (font, background) = self.colors();
        let tint = channels(self.frame_color).map(|c| (c + 0.1).clamp(0.0, 1.0));
        mix(mix(font, background, 0.2).map(|c| (c * 0.2).clamp(0.0, 1.0)), tint, 0.125 + 0.750 * self.ambient_light)
    }

    fn frame_enabled(&self) -> bool {
        self.ambient_light > 0.0 || self.frame_size > 0.0 || self.screen_curvature > 0.0 || self.screen_radius > 0.0
    }

    fn bloom_enabled(&self) -> bool {
        self.bloom > 0.0 || self.frame_shininess > 0.0
    }

    fn burn_in_enabled(&self) -> bool {
        self.burn_in > 0.0
    }

    /// Whether any effect imitates a CRT, rather than only adjusting the
    /// picture's brightness, colors, opacity or scaling.
    fn crt_enabled(&self) -> bool {
        self.frame_enabled()
            || self.bloom_enabled()
            || self.burn_in_enabled()
            || self.static_noise > 0.0
            || self.glowing_line > 0.0
            || self.jitter > 0.0
            || self.horizontal_sync > 0.0
            || self.flickering > 0.0
            || self.rgb_shift > 0.0
            || !matches!(self.rasterization, Rasterization::None | Rasterization::Modern)
    }

    /// Whether the terminal is drawn straight to the window, without the
    /// CRT passes.
    #[must_use]
    #[allow(clippy::float_cmp)]
    pub fn direct(&self) -> bool {
        let plain = || {
            let (font, background) = self.colors();
            let near = |color: [f32; 3], value: f32| color.iter().all(|c| (c - value).abs() < 0.5 / 255.0);
            self.chroma == 1.0 && near(font, 1.0) && near(background, 0.0)
        };
        !self.crt_enabled()
            && self.brightness == 0.5
            && self.window_opacity == 1.0
            && self.window_scaling == 1.0
            && (!self.custom_colors || plain())
    }

    /// Whether the effects change with time alone.
    #[must_use]
    pub fn animated(&self) -> bool {
        self.burn_in > 0.0
            || self.static_noise > 0.0
            || self.jitter > 0.0
            || self.flickering > 0.0
            || self.glowing_line > 0.0
            || self.horizontal_sync > 0.0
    }
}

/// Where the CRT draws: the window and the captured terminal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The window's size in logical pixels.
    pub window: (f32, f32),
    /// The window's device pixel ratio.
    pub scale: f32,
    /// The captured area in virtual pixels: the grid in native font pixels
    /// and the margins around it.
    pub virtual_size: (f32, f32),
    /// The capture texture's size.
    pub capture: (u32, u32),
    /// The size of the texture a pixel font is drawn into at its own size,
    /// which is scaled up into the capture by whole pixels.
    pub native: Option<(u32, u32)>,
    /// The burn-in texture's size.
    pub burn_in: (u32, u32),
    /// The font scaling factor of the profile.
    pub font_scaling: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct StaticParams {
    curvature: f32,
    rgb_shift: f32,
    frame_shininess: f32,
    frame_size: f32,
    brightness: f32,
    bloom: f32,
    pad: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct DynamicParams {
    font_color: [f32; 4],
    background_color: [f32; 4],
    frame_color: [f32; 4],
    virtual_resolution: [f32; 2],
    jitter_displacement: [f32; 2],
    scale_noise_size: [f32; 2],
    viewport_size: [f32; 2],
    time: f32,
    rasterization_intensity: f32,
    burn_in_last_update: f32,
    burn_in_time: f32,
    static_noise: f32,
    screen_curvature: f32,
    glowing_line: f32,
    chroma_color: f32,
    jitter: f32,
    horizontal_sync: f32,
    horizontal_sync_strength: f32,
    flickering: f32,
    frame_shininess: f32,
    frame_size: f32,
    bloom: f32,
    screen_radius: f32,
    ambient_light: f32,
    opacity: f32,
    pad: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct BurnInParams {
    last_update: f32,
    fade: f32,
    prev_last_update: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct BloomParams {
    step: [f32; 2],
    offset: [f32; 2],
    scale: [f32; 2],
    pad: [f32; 2],
    weights: [f32; 8],
}

fn channels(color: Rgb) -> [f32; 3] {
    [color.r, color.g, color.b].map(|c| f32::from(c) / 255.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] * (1.0 - t) + b[i] * t)
}

fn lint(a: f32, b: f32, t: f32) -> f32 {
    (1.0 - t) * a + t * b
}

fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let x = ((value - low) / (high - low)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn rgba(color: [f32; 3]) -> [f32; 4] {
    [color[0], color[1], color[2], 1.0]
}

fn pixels(width: f32, height: f32) -> (u32, u32) {
    (width.ceil().max(1.0) as u32, height.ceil().max(1.0) as u32)
}

fn texture_size((width, height): (u32, u32), limit: u32) -> (u32, u32) {
    (width.clamp(1, limit), height.clamp(1, limit))
}

impl Screen {
    /// 1024 over the window's mean side, which keeps the curvature and the
    /// frame the same on any window size.
    fn normalized_scale(&self) -> f32 {
        1024.0 / (0.5 * self.window.0 + 0.5 * self.window.1)
    }

    fn static_size(&self, effects: &Effects) -> (u32, u32) {
        let factor = effects.window_scaling * self.scale;
        pixels(self.window.0 * factor, self.window.1 * factor)
    }
}

fn static_params(effects: &Effects, screen: &Screen) -> StaticParams {
    let scale = screen.normalized_scale();
    StaticParams {
        curvature: effects.screen_curvature * CURVATURE_SIZE * scale,
        rgb_shift: effects.rgb_shift * (4.0 / (screen.window.0 * effects.window_scaling)) * screen.font_scaling,
        frame_shininess: effects.frame_shininess * 0.5,
        frame_size: effects.frame_size * 0.05 * scale,
        brightness: lint(0.5, 1.5, effects.brightness),
        bloom: if effects.bloom_enabled() { effects.bloom * 2.5 } else { 0.0 },
        pad: [0.0; 2],
    }
}

/// Where the screen shows the capture at `uv` of the window, both from 0
/// to 1: the frame and the curvature as the passes apply them, for
/// pointing at what is drawn.
pub fn distort(effects: &Effects, screen: &Screen, uv: (f32, f32)) -> (f32, f32) {
    let statics = static_params(effects, screen);
    let pad = |coord: f32| coord * (1.0 + statics.frame_size * 2.0) - statics.frame_size;
    let (x, y) = (pad(uv.0), pad(uv.1));
    let (cx, cy) = (x - 0.5, y - 0.5);
    let dist = (cx * cx + cy * cy) * statics.curvature;
    (x + cx * (1.0 + dist) * dist, y + cy * (1.0 + dist) * dist)
}

/// Where the window shows the capture at `uv`: the inverse of [`distort`].
pub fn undistort(effects: &Effects, screen: &Screen, uv: (f32, f32)) -> (f32, f32) {
    let statics = static_params(effects, screen);
    let (cx, cy) = (uv.0 - 0.5, uv.1 - 0.5);
    let target = cx.hypot(cy);
    let mut radius = target;
    for _ in 0..8 {
        let dist = radius * radius * statics.curvature;
        radius -= (radius * (1.0 + dist + dist * dist) - target) / (1.0 + 3.0 * dist + 5.0 * dist * dist);
    }
    let ratio = if target > 0.0 { radius / target } else { 1.0 };
    let unpad = |coord: f32| (coord + statics.frame_size) / (1.0 + statics.frame_size * 2.0);
    (unpad(0.5 + cx * ratio), unpad(0.5 + cy * ratio))
}

fn dynamic_params(effects: &Effects, screen: &Screen, time: f32, burn_in_last_update: f32) -> DynamicParams {
    let statics = static_params(effects, screen);
    let (settings_font, settings_background) = effects.colors();
    let (font, background) =
        if effects.custom_colors { (settings_font, settings_background) } else { ([1.0; 3], [0.0; 3]) };
    let frame_color = effects.frame_color();
    let (width, height) = screen.window;
    let (virtual_width, virtual_height) = screen.virtual_size;
    let screen_scale = screen.scale * effects.window_scaling;
    let density = (width * screen_scale / virtual_width).min(height * screen_scale / virtual_height);
    let noise_scale = NOISE_SIZE * effects.window_scaling * screen.font_scaling;
    DynamicParams {
        font_color: rgba(font),
        background_color: rgba(background),
        frame_color: rgba(frame_color),
        virtual_resolution: [virtual_width, virtual_height],
        jitter_displacement: [0.007 * effects.jitter, 0.002 * effects.jitter],
        scale_noise_size: [width * 0.75 / noise_scale, height * 0.75 / noise_scale],
        viewport_size: [width, height],
        time,
        rasterization_intensity: smoothstep(2.0, 4.0, density),
        burn_in_last_update,
        burn_in_time: if effects.burn_in_enabled() {
            1.0 / lint(MIN_BURN_IN_FADE, MAX_BURN_IN_FADE, effects.burn_in)
        } else {
            0.0
        },
        static_noise: effects.static_noise,
        screen_curvature: statics.curvature,
        glowing_line: effects.glowing_line * 0.2,
        chroma_color: if effects.custom_colors { effects.chroma } else { 1.0 },
        jitter: effects.jitter,
        horizontal_sync: effects.horizontal_sync,
        horizontal_sync_strength: lint(0.05, 0.35, effects.horizontal_sync),
        flickering: effects.flickering,
        frame_shininess: statics.frame_shininess,
        frame_size: statics.frame_size,
        bloom: statics.bloom,
        screen_radius: effects.screen_radius,
        ambient_light: effects.ambient_light,
        opacity: effects.window_opacity * 0.3 + 0.7,
        pad: [0.0; 2],
    }
}

/// The bloom chain: the capture is drawn at the
/// bloom quality's scale with 64 transparent pixels around it, then halved
/// and blurred five times, and the levels nearest the blur radius are
/// mixed.
#[derive(Debug, Clone, PartialEq)]
struct BloomLayout {
    levels: [(u32, u32); BLOOM_LEVELS],
    steps: [[f32; 2]; BLOOM_LEVELS - 1],
    interior: [f32; 4],
    output: (u32, u32),
    offset: [f32; 2],
    scale: [f32; 2],
    weights: [f32; BLOOM_LEVELS],
}

impl BloomLayout {
    fn new(window: (f32, f32), quality: f32, device_scale: f32, limit: u32) -> Self {
        let texture_scale = device_scale.min((0.5 / quality).max(1.0));
        let bloom = (window.0 * quality, window.1 * quality);
        let outer = (bloom.0 + 2.0 * BLOOM_PADDING, bloom.1 + 2.0 * BLOOM_PADDING);
        let first = texture_size(pixels(outer.0 * texture_scale, outer.1 * texture_scale), limit);
        let mut sizes = [((outer.0 / 32.0).ceil() * 32.0, (outer.1 / 32.0).ceil() * 32.0); BLOOM_LEVELS];
        for level in 1..BLOOM_LEVELS {
            sizes[level] = (sizes[level - 1].0 / 2.0, sizes[level - 1].1 / 2.0);
        }
        let mut levels = sizes.map(|(width, height)| pixels(width * texture_scale, height * texture_scale));
        levels[0] = first;
        let steps = [0, 1, 2, 3, 4].map(|level| [1.0 / sizes[level + 1].0, 1.0 / sizes[level + 1].1]);
        let ratio = (first.0 as f32 / outer.0, first.1 as f32 / outer.1);
        let interior = [BLOOM_PADDING * ratio.0, BLOOM_PADDING * ratio.1, bloom.0 * ratio.0, bloom.1 * ratio.1];

        let radius = lint(16.0, 64.0, quality);
        let lod = (radius / 64.0).sqrt() * 1.2 - 0.2;
        let mut weights = [0.1, 0.3, 0.5, 0.7, 0.9, 1.1].map(|center: f32| {
            let distance = (lod - center).abs();
            if distance >= 0.5 { 0.0 } else { 1.0 - distance * 2.0 }
        });
        let sum: f32 = weights.iter().sum();
        for weight in &mut weights {
            *weight /= sum;
        }
        Self {
            levels,
            steps,
            interior,
            output: pixels(bloom.0 * texture_scale, bloom.1 * texture_scale),
            offset: [BLOOM_PADDING / outer.0, BLOOM_PADDING / outer.1],
            scale: [bloom.0 / outer.0, bloom.1 / outer.1],
            weights,
        }
    }
}

struct Bloom {
    layout: BloomLayout,
    levels: Vec<wgpu::TextureView>,
    output: wgpu::TextureView,
    groups: Vec<wgpu::BindGroup>,
}

struct Targets {
    capture: wgpu::TextureView,
    native: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    screen: wgpu::TextureView,
    burn_in: Option<[wgpu::TextureView; 2]>,
    bloom: Option<Bloom>,
    static_group: wgpu::BindGroup,
    dynamic_groups: [wgpu::BindGroup; 2],
    burn_in_groups: Option<[wgpu::BindGroup; 2]>,
}

/// Burn-in accumulates the frames drawn, fading by the time between them.
#[derive(Debug, Clone, Copy, Default)]
struct BurnIn {
    last_update: f32,
    prev_last_update: f32,
    current: usize,
}

struct Pipelines {
    static_module: wgpu::ShaderModule,
    dynamic_module: wgpu::ShaderModule,
    static_layout: wgpu::PipelineLayout,
    dynamic_layout: wgpu::PipelineLayout,
    statics: HashMap<u32, wgpu::RenderPipeline>,
    dynamics: HashMap<u32, wgpu::RenderPipeline>,
    burn_in: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
}

/// The CRT passes for one window.
pub struct Crt {
    format: wgpu::TextureFormat,
    pipelines: Pipelines,
    static_bindings: wgpu::BindGroupLayout,
    dynamic_bindings: wgpu::BindGroupLayout,
    burn_in_bindings: wgpu::BindGroupLayout,
    bloom_bindings: wgpu::BindGroupLayout,
    repeat: wgpu::Sampler,
    clamped: wgpu::Sampler,
    nearest: wgpu::Sampler,
    noise: wgpu::TextureView,
    empty: wgpu::TextureView,
    static_buffer: wgpu::Buffer,
    dynamic_buffer: wgpu::Buffer,
    burn_in_buffer: wgpu::Buffer,
    bloom_buffers: Vec<wgpu::Buffer>,
    targets: Option<Targets>,
    configured: Option<(Effects, Screen)>,
    burn_in: BurnIn,
    stale: bool,
}

impl std::fmt::Debug for Crt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Crt").field("configured", &self.configured).finish_non_exhaustive()
    }
}

fn layout_entries(textures: &[u32], samplers: &[u32], vertex_textures: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let mut entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: both,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    let stages = if vertex_textures { both } else { wgpu::ShaderStages::FRAGMENT };
    entries.extend(textures.iter().map(|&binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stages,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }));
    entries.extend(samplers.iter().map(|&binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stages,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }));
    entries
}

fn texture(device: &wgpu::Device, label: &str, size: (u32, u32)) -> wgpu::TextureView {
    let (width, height) = texture_size(size, device.limits().max_texture_dimension_2d);
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn uploaded(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    (width, height): (u32, u32),
    pixels: &[u8],
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// The noise image with its colour premultiplied by alpha, as the
/// shaders sample it.
fn noise_pixels() -> ((u32, u32), Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(NOISE)).read_info().expect("the bundled noise image");
    let mut pixels = vec![0; reader.output_buffer_size().expect("a noise image size")];
    let info = reader.next_frame(&mut pixels).expect("the bundled noise image");
    pixels.truncate(info.buffer_size());
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    ((info.width, info.height), pixels)
}

fn uniform(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
    constants: &[(&str, f64)],
) -> wgpu::RenderPipeline {
    let options = wgpu::PipelineCompilationOptions { constants, ..wgpu::PipelineCompilationOptions::default() };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vertex"),
            compilation_options: options.clone(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: options,
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn static_key(effects: &Effects) -> u32 {
    u32::from(effects.rgb_shift > 0.0)
        | u32::from(effects.bloom > 0.0) << 1
        | u32::from(effects.screen_curvature > 0.0 || effects.frame_size > 0.0) << 2
        | u32::from(effects.frame_shininess > 0.0) << 3
        | u32::from(effects.crt_enabled()) << 4
}

fn dynamic_key(effects: &Effects) -> u32 {
    let chroma = if effects.custom_colors { effects.chroma } else { 1.0 };
    effects.rasterization as u32
        | u32::from(effects.burn_in_enabled()) << 3
        | u32::from(effects.frame_enabled()) << 4
        | u32::from(chroma > 0.0) << 5
}

fn flag(key: u32, bit: u32) -> f64 {
    f64::from(key >> bit & 1)
}

fn pass(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    viewport: Option<[f32; 4]>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("crt"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        ..wgpu::RenderPassDescriptor::default()
    });
    if let Some([x, y, width, height]) = viewport {
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

impl Crt {
    /// Creates the passes for a window whose surface has `format`.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let bindings = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let static_bindings = bindings("crt static", &layout_entries(&[1, 2], &[3], false));
        let dynamic_bindings = bindings("crt dynamic", &layout_entries(&[1, 2, 3], &[4, 5], true));
        let burn_in_bindings = bindings("crt burn-in", &layout_entries(&[1, 2], &[3, 4], false));
        let bloom_bindings = bindings("crt bloom", &layout_entries(&[1, 2, 3, 4, 5, 6], &[7], false));
        let layout = |group: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("crt"),
                bind_group_layouts: &[Some(group)],
                immediate_size: 0,
            })
        };
        let burn_in_module = device.create_shader_module(wgpu::include_wgsl!("crt/burn_in.wgsl"));
        let bloom_module = device.create_shader_module(wgpu::include_wgsl!("crt/bloom.wgsl"));
        let bloom_layout = layout(&bloom_bindings);
        let pipelines = Pipelines {
            static_module: device.create_shader_module(wgpu::include_wgsl!("crt/static.wgsl")),
            dynamic_module: device.create_shader_module(wgpu::include_wgsl!("crt/dynamic.wgsl")),
            static_layout: layout(&static_bindings),
            dynamic_layout: layout(&dynamic_bindings),
            statics: HashMap::new(),
            dynamics: HashMap::new(),
            burn_in: pipeline(device, "burn-in", &layout(&burn_in_bindings), &burn_in_module, "fragment", FORMAT, &[]),
            copy: pipeline(device, "bloom copy", &bloom_layout, &bloom_module, "copy", FORMAT, &[]),
            blur: pipeline(device, "bloom blur", &bloom_layout, &bloom_module, "blur", FORMAT, &[]),
            combine: pipeline(device, "bloom combine", &bloom_layout, &bloom_module, "combine", FORMAT, &[]),
        };
        let sampler = |address: wgpu::AddressMode, filter: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: filter,
                min_filter: filter,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        let (noise_size, noise) = noise_pixels();
        Self {
            format,
            pipelines,
            static_bindings,
            dynamic_bindings,
            burn_in_bindings,
            bloom_bindings,
            repeat: sampler(wgpu::AddressMode::Repeat, wgpu::FilterMode::Linear),
            clamped: sampler(wgpu::AddressMode::ClampToEdge, wgpu::FilterMode::Linear),
            nearest: sampler(wgpu::AddressMode::ClampToEdge, wgpu::FilterMode::Nearest),
            noise: uploaded(device, queue, "crt noise", noise_size, &noise),
            empty: uploaded(device, queue, "crt empty", (1, 1), &[0; 4]),
            static_buffer: uniform(device, "crt static", size_of::<StaticParams>()),
            dynamic_buffer: uniform(device, "crt dynamic", size_of::<DynamicParams>()),
            burn_in_buffer: uniform(device, "crt burn-in", size_of::<BurnInParams>()),
            bloom_buffers: (0..=BLOOM_LEVELS).map(|_| uniform(device, "crt bloom", size_of::<BloomParams>())).collect(),
            targets: None,
            configured: None,
            burn_in: BurnIn::default(),
            stale: true,
        }
    }

    /// The texture the terminal is drawn into, in [`FORMAT`], once
    /// [`Crt::configure`] has sized it: the native texture of a pixel font,
    /// or else the capture.
    #[must_use]
    pub fn capture(&self) -> Option<&wgpu::TextureView> {
        self.targets.as_ref().map(|targets| targets.native.as_ref().map_or(&targets.capture, |(native, _)| native))
    }

    /// Applies `effects` and `screen` at `time`, in seconds. A change of
    /// either restarts burn-in.
    #[allow(clippy::float_cmp)]
    pub fn configure(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        effects: &Effects,
        screen: &Screen,
        time: f32,
    ) {
        if self.configured == Some((*effects, *screen)) {
            return;
        }
        let rebuild = self.configured.is_none_or(|(old_effects, old_screen)| {
            old_screen != *screen
                || old_effects.bloom_enabled() != effects.bloom_enabled()
                || old_effects.burn_in_enabled() != effects.burn_in_enabled()
                || old_effects.bloom_quality != effects.bloom_quality
                || old_effects.window_scaling != effects.window_scaling
        });
        self.configured = Some((*effects, *screen));
        self.burn_in.last_update = time;
        self.burn_in.prev_last_update = time;
        self.stale = true;
        self.ensure_pipelines(device, effects);
        queue.write_buffer(&self.static_buffer, 0, bytemuck::bytes_of(&static_params(effects, screen)));
        if rebuild {
            self.targets = Some(self.targets(device, queue, effects, screen));
        }
    }

    fn ensure_pipelines(&mut self, device: &wgpu::Device, effects: &Effects) {
        let format = self.format;
        let pipelines = &mut self.pipelines;
        let key = static_key(effects);
        pipelines.statics.entry(key).or_insert_with(|| {
            let constants = [
                ("RGB_SHIFT", flag(key, 0)),
                ("BLOOM", flag(key, 1)),
                ("CURVATURE", flag(key, 2)),
                ("SHINE", flag(key, 3)),
                ("GRAIN", flag(key, 4)),
            ];
            pipeline(
                device,
                "crt static",
                &pipelines.static_layout,
                &pipelines.static_module,
                "fragment",
                FORMAT,
                &constants,
            )
        });
        let key = dynamic_key(effects);
        pipelines.dynamics.entry(key).or_insert_with(|| {
            let constants = [
                ("RASTER", f64::from(key & 7)),
                ("BURN_IN", flag(key, 3)),
                ("FRAME", flag(key, 4)),
                ("CHROMA", flag(key, 5)),
            ];
            pipeline(
                device,
                "crt dynamic",
                &pipelines.dynamic_layout,
                &pipelines.dynamic_module,
                "fragment",
                format,
                &constants,
            )
        });
    }

    fn targets(&self, device: &wgpu::Device, queue: &wgpu::Queue, effects: &Effects, screen: &Screen) -> Targets {
        let capture = texture(device, "crt capture", screen.capture);
        let native = screen.native.map(|size| {
            let native = texture(device, "crt native", size);
            let mut entries =
                vec![wgpu::BindGroupEntry { binding: 0, resource: self.bloom_buffers[0].as_entire_binding() }];
            entries.extend((1..=6).map(|binding| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(if binding == 1 { &native } else { &self.empty }),
            }));
            entries.push(wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.nearest) });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("crt upscale"),
                layout: &self.bloom_bindings,
                entries: &entries,
            });
            (native, group)
        });
        let screen_texture = texture(device, "crt screen", screen.static_size(effects));
        let burn_in = effects.burn_in_enabled().then(|| [0, 1].map(|_| texture(device, "crt burn-in", screen.burn_in)));
        let bloom = effects.bloom_enabled().then(|| self.bloom(device, queue, effects, screen, &capture));
        let group = |layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource<'_>)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry { binding: *binding, resource: resource.clone() })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("crt"), layout, entries: &entries })
        };
        let bloom_output = bloom.as_ref().map_or(&self.empty, |bloom| &bloom.output);
        let static_group = group(
            &self.static_bindings,
            &[
                (0, self.static_buffer.as_entire_binding()),
                (1, wgpu::BindingResource::TextureView(&capture)),
                (2, wgpu::BindingResource::TextureView(bloom_output)),
                (3, wgpu::BindingResource::Sampler(&self.repeat)),
            ],
        );
        let accumulated = |index: usize| burn_in.as_ref().map_or(&self.empty, |textures| &textures[index]);
        let dynamic_groups = [0, 1].map(|index| {
            group(
                &self.dynamic_bindings,
                &[
                    (0, self.dynamic_buffer.as_entire_binding()),
                    (1, wgpu::BindingResource::TextureView(&screen_texture)),
                    (2, wgpu::BindingResource::TextureView(accumulated(index))),
                    (3, wgpu::BindingResource::TextureView(&self.noise)),
                    (4, wgpu::BindingResource::Sampler(&self.clamped)),
                    (5, wgpu::BindingResource::Sampler(&self.repeat)),
                ],
            )
        });
        let burn_in_groups = burn_in.as_ref().map(|textures| {
            [0, 1].map(|index| {
                group(
                    &self.burn_in_bindings,
                    &[
                        (0, self.burn_in_buffer.as_entire_binding()),
                        (1, wgpu::BindingResource::TextureView(&capture)),
                        (2, wgpu::BindingResource::TextureView(&textures[index])),
                        (3, wgpu::BindingResource::Sampler(&self.repeat)),
                        (4, wgpu::BindingResource::Sampler(&self.clamped)),
                    ],
                )
            })
        });
        Targets {
            capture,
            native,
            screen: screen_texture,
            burn_in,
            bloom,
            static_group,
            dynamic_groups,
            burn_in_groups,
        }
    }

    fn bloom(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        effects: &Effects,
        screen: &Screen,
        capture: &wgpu::TextureView,
    ) -> Bloom {
        let limit = device.limits().max_texture_dimension_2d;
        let layout = BloomLayout::new(screen.window, effects.bloom_quality, screen.scale, limit);
        let levels: Vec<_> = layout.levels.iter().map(|&size| texture(device, "crt bloom level", size)).collect();
        let output = texture(device, "crt bloom", layout.output);
        let mut weights = [0.0; 8];
        weights[..BLOOM_LEVELS].copy_from_slice(&layout.weights);
        let mut params =
            BloomParams { step: [0.0; 2], offset: layout.offset, scale: layout.scale, pad: [0.0; 2], weights };
        let group = |buffer: &wgpu::Buffer, sources: [&wgpu::TextureView; BLOOM_LEVELS]| {
            let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }];
            entries.extend(sources.iter().zip(1..).map(|(view, binding)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            }));
            entries.push(wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.clamped) });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("crt bloom"),
                layout: &self.bloom_bindings,
                entries: &entries,
            })
        };
        let empty = &self.empty;
        let mut groups = vec![group(&self.bloom_buffers[0], [capture, empty, empty, empty, empty, empty])];
        for (level, step) in layout.steps.iter().enumerate() {
            params.step = *step;
            let buffer = &self.bloom_buffers[level + 1];
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&params));
            groups.push(group(buffer, [&levels[level], empty, empty, empty, empty, empty]));
        }
        let buffer = &self.bloom_buffers[BLOOM_LEVELS];
        queue.write_buffer(buffer, 0, bytemuck::bytes_of(&params));
        groups.push(group(buffer, [0, 1, 2, 3, 4, 5].map(|level| &levels[level])));
        Bloom { layout, levels, output, groups }
    }

    /// Draws the screen into `target`, a texture of the window's size in
    /// the surface format, at `time` in seconds. `drawn` says the capture
    /// holds a new frame of the terminal since the last call.
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        time: f32,
        drawn: bool,
    ) {
        let (Some(targets), Some((effects, screen))) = (&self.targets, &self.configured) else {
            return;
        };
        if drawn {
            if let Some((_, group)) = &targets.native {
                pass(encoder, &targets.capture, &self.pipelines.copy, group, None);
            }
            if let (Some(groups), Some(textures)) = (&targets.burn_in_groups, &targets.burn_in) {
                if time > self.burn_in.last_update {
                    self.burn_in.prev_last_update = self.burn_in.last_update;
                    self.burn_in.last_update = time;
                }
                let params = BurnInParams {
                    last_update: self.burn_in.last_update,
                    fade: dynamic_params(effects, screen, time, 0.0).burn_in_time,
                    prev_last_update: self.burn_in.prev_last_update,
                    pad: 0.0,
                };
                queue.write_buffer(&self.burn_in_buffer, 0, bytemuck::bytes_of(&params));
                let current = self.burn_in.current;
                pass(encoder, &textures[1 - current], &self.pipelines.burn_in, &groups[current], None);
                self.burn_in.current = 1 - current;
            }
            if let Some(bloom) = &targets.bloom {
                pass(encoder, &bloom.levels[0], &self.pipelines.copy, &bloom.groups[0], Some(bloom.layout.interior));
                for level in 1..BLOOM_LEVELS {
                    pass(encoder, &bloom.levels[level], &self.pipelines.blur, &bloom.groups[level], None);
                }
                pass(encoder, &bloom.output, &self.pipelines.combine, &bloom.groups[BLOOM_LEVELS], None);
            }
            self.stale = true;
        }
        if self.stale {
            let pipeline = &self.pipelines.statics[&static_key(effects)];
            pass(encoder, &targets.screen, pipeline, &targets.static_group, None);
            self.stale = false;
        }
        let params = dynamic_params(effects, screen, time, self.burn_in.last_update);
        queue.write_buffer(&self.dynamic_buffer, 0, bytemuck::bytes_of(&params));
        let pipeline = &self.pipelines.dynamics[&dynamic_key(effects)];
        pass(encoder, target, pipeline, &targets.dynamic_groups[self.burn_in.current], None);
    }
}
