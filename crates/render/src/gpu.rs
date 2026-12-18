use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use retty_font::Region;
use retty_terminal::CursorShape;

use crate::images::{Images, Layer, Resources};
use crate::{CellGlyphs, Cursor, Frame, FrameCell, Full, Glyphs, Rgb};

/// Slots for the cursor: a cell each for a block or underline over a wide
/// character.
const CURSOR_SLOTS: usize = 2;
/// The size of the staging chunks geometry is uploaded through, and so of
/// the largest single write.
const STAGING_CHUNK: usize = 4 << 20;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Quad {
    pub(crate) rect: [f32; 4],
    pub(crate) uv: [f32; 4],
    pub(crate) color: [u8; 4],
}

impl Quad {
    fn solid(rect: [f32; 4], color: Rgb) -> Self {
        Self { rect, uv: [0.0; 4], color: [color.r, color.g, color.b, u8::MAX] }
    }
}

/// How the cursor is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub cursor_shape: CursorShape,
    /// The cursor's color (OSC 12); `None` uses the color of the text under it.
    pub cursor_color: Option<Rgb>,
    /// Device pixels per logical pixel: the thickness of a bar or underline
    /// cursor.
    pub scale: f32,
    /// Where the grid's top left corner sits in the target, in pixels.
    pub origin: (u32, u32),
    /// The part of the target the grid may draw in, as x, y, width and
    /// height; all of it when `None`.
    pub clip: Option<[u32; 4]>,
    /// How many pixels below its cells' tops the text is drawn, over the
    /// backgrounds that stay in place.
    pub text_offset: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CursorKey {
    cursor: Cursor,
    shape: CursorShape,
    color: Option<Rgb>,
    scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Layout {
    lines: usize,
    columns: usize,
    cell: (u32, u32),
    background: Rgb,
    generation: u64,
    text_offset: u32,
}

/// The parts of a row's geometry, in drawing order after the cursor.
#[derive(Debug, Clone, Copy)]
enum Part {
    Backgrounds,
    Underlines,
    Glyphs,
    Colors,
}

const PARTS: [Part; 4] = [Part::Backgrounds, Part::Underlines, Part::Glyphs, Part::Colors];

/// Where geometry lives in the instance buffer. Each row has a slot per
/// column in every part, since a row has at most one background run, one
/// underline, one text quad and one color glyph per column (a wide glyph
/// split in two colors takes its spacer's slot); unused slots hold empty
/// quads. So a rebuilt row is written in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Slots {
    lines: usize,
    columns: usize,
}

impl Slots {
    fn cursor(self) -> usize {
        self.lines * self.columns
    }

    fn start(self, part: Part, line: usize) -> usize {
        let row = line * self.columns;
        let part_len = self.lines * self.columns;
        match part {
            Part::Backgrounds => row,
            Part::Underlines => self.cursor() + CURSOR_SLOTS + row,
            Part::Glyphs => self.cursor() + CURSOR_SLOTS + part_len + row,
            Part::Colors => self.cursor() + CURSOR_SLOTS + 2 * part_len + row,
        }
    }

    fn len(self) -> usize {
        self.start(Part::Colors, self.lines)
    }

    fn range(self, part: Part) -> Range<u32> {
        let index = |slot: usize| u32::try_from(slot).unwrap_or(u32::MAX);
        index(self.start(part, 0))..index(self.start(part, self.lines))
    }
}
#[derive(Debug)]
struct Texture {
    pixels: wgpu::Texture,
    group: wgpu::BindGroup,
    side: u32,
}

/// Draws [`Frame`]s with the GPU: cell backgrounds, the cursor, color
/// glyphs, then underlines and text. It holds the pipelines and the glyph
/// atlas; each frame drawn keeps its geometry in a [`Grid`].
#[derive(Debug)]
pub struct Renderer {
    globals_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    solid: wgpu::RenderPipeline,
    /// Solid quads blended by their alpha.
    fill: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    color: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    mask_texture: Option<Texture>,
    color_texture: Option<Texture>,
}

/// The geometry of one frame, kept per row and rebuilt only for the rows
/// the frame rebuilt and the rows the cursor left or entered, with where
/// it is drawn.
#[derive(Debug)]
pub struct Grid {
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    staging: wgpu::util::StagingBelt,
    images: Images,
    /// The instance buffer's contents.
    quads: Vec<Quad>,
    /// The slots each row fills in each part.
    used: Vec<[usize; 4]>,
    slots: Slots,
    dirty: Vec<bool>,
    writes: Vec<Range<usize>>,
    placement: ((u32, u32), (u32, u32)),
    clip: [u32; 4],
    state: Layout,
    cursor: Option<CursorKey>,
}

/// Solid rectangles drawn with grids, such as the lines between panes.
#[derive(Debug)]
pub struct Fills {
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    instances: Option<wgpu::Buffer>,
    quads: Vec<Quad>,
}

impl Renderer {
    /// Creates a renderer that draws into textures of `format`. The format
    /// should not be sRGB, so that text blends in gamma space.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("quad.wgsl"));
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terminal"),
            bind_group_layouts: &[Some(&globals_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Quad>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..wgpu::PrimitiveState::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let text_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        Self {
            solid: pipeline("solid", None),
            fill: pipeline("solid", Some(text_blend)),
            mask: pipeline("mask", Some(text_blend)),
            color: pipeline("color", Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor::default()),
            globals_layout,
            texture_layout,
            mask_texture: None,
            color_texture: None,
        }
    }

    /// A grid to draw a frame with.
    pub fn grid(&self, device: &wgpu::Device) -> Grid {
        let (globals, globals_group) = self.globals(device);
        Grid {
            globals,
            globals_group,
            instances: instance_buffer(device, 1),
            staging: wgpu::util::StagingBelt::new(device.clone(), STAGING_CHUNK as u64),
            images: Images::new(device),
            quads: Vec::new(),
            used: Vec::new(),
            slots: Slots::default(),
            dirty: Vec::new(),
            writes: Vec::new(),
            placement: ((0, 0), (0, 0)),
            clip: [0; 4],
            state: Layout::default(),
            cursor: None,
        }
    }

    pub fn fills(&self, device: &wgpu::Device) -> Fills {
        let (globals, globals_group) = self.globals(device);
        Fills { globals, globals_group, instances: None, quads: Vec::new() }
    }

    fn globals(&self, device: &wgpu::Device) -> (wgpu::Buffer, wgpu::BindGroup) {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &self.globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        (globals, group)
    }

    /// Brings `grid`'s geometry and the atlas textures up to date with
    /// `frame`, drawn into a target of `size` pixels, recording the
    /// geometry uploads in `encoder`, which must be submitted before the
    /// next call. Call it after every [`Frame::update`], since it rebuilds
    /// the rows that update marked.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        grid: &mut Grid,
        frame: &Frame,
        glyphs: &mut Glyphs,
        paint: &Paint,
        size: (u32, u32),
    ) {
        grid.clip = paint.clip.unwrap_or([0, 0, size.0, size.1]);
        if (size, paint.origin) != grid.placement {
            grid.placement = (size, paint.origin);
            let globals = [size.0 as f32, size.1 as f32, paint.origin.0 as f32, paint.origin.1 as f32];
            queue.write_buffer(&grid.globals, 0, bytemuck::cast_slice(&globals));
        }
        let state = Layout {
            lines: frame.lines(),
            columns: frame.columns(),
            cell: glyphs.atlas().cell(),
            background: frame.background(),
            generation: glyphs.generation(),
            text_offset: paint.text_offset,
        };
        let cursor = frame.cursor().map(|cursor| CursorKey {
            cursor,
            shape: paint.cursor_shape,
            color: paint.cursor_color,
            scale: paint.scale,
        });
        grid.dirty.clear();
        if state == grid.state {
            grid.dirty.extend_from_slice(frame.dirty());
        }
        grid.dirty.resize(state.lines, state != grid.state);
        if cursor != grid.cursor {
            for line in [grid.cursor, cursor].into_iter().flatten().map(|key| key.cursor.y) {
                if let Some(dirty) = grid.dirty.get_mut(line) {
                    *dirty = true;
                }
            }
        }
        let resources = Resources { device, queue, layout: &self.texture_layout };
        let images = grid.images.prepare(&resources, encoder, &mut grid.staging, frame, state.cell);
        if !grid.dirty.contains(&true) && cursor == grid.cursor && self.mask_texture.is_some() {
            if images {
                grid.staging.finish_and_recall_on_submit(encoder);
            }
            return;
        }
        grid.state = state;
        let slots = Slots { lines: state.lines, columns: state.columns };
        let resized = slots != grid.slots;
        if resized {
            grid.slots = slots;
            grid.quads.clear();
            grid.quads.resize(slots.len(), Quad::zeroed());
            grid.used.clear();
            grid.used.resize(slots.lines, [0; 4]);
            grid.instances = instance_buffer(device, slots.len().max(1));
        }
        grid.writes.clear();
        if resized || cursor != grid.cursor {
            grid.cursor = cursor;
            let start = slots.cursor();
            let quads = &mut grid.quads[start..start + CURSOR_SLOTS];
            quads.fill(Quad::zeroed());
            if let Some(key) = cursor {
                cursor_quads(quads, frame.row(key.cursor.y), key, state.cell);
            }
            grid.writes.push(start..start + CURSOR_SLOTS);
        }
        grid.build(frame, glyphs);
        grid.state.generation = glyphs.generation();
        self.upload_atlas(device, queue, glyphs);
        if resized {
            grid.writes.clear();
            grid.writes.push(0..slots.len());
        }
        grid.upload_instances(encoder);
    }

    /// Sets the rectangles `fills` draws in a target of `size` pixels, in
    /// RGBA blended over what is below.
    pub fn prepare_fills(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        fills: &mut Fills,
        rects: impl IntoIterator<Item = ([u32; 4], [u8; 4])>,
        size: (u32, u32),
    ) {
        let globals = [size.0 as f32, size.1 as f32, 0.0, 0.0];
        queue.write_buffer(&fills.globals, 0, bytemuck::cast_slice(&globals));
        fills.quads.clear();
        fills.quads.extend(rects.into_iter().map(|([x, y, width, height], color)| Quad {
            rect: [x as f32, y as f32, width as f32, height as f32],
            uv: [0.0; 4],
            color,
        }));
        let bytes: &[u8] = bytemuck::cast_slice(&fills.quads);
        if fills.instances.as_ref().is_none_or(|buffer| buffer.size() < bytes.len() as u64) {
            fills.instances = Some(instance_buffer(device, fills.quads.len().next_power_of_two()));
        }
        if let Some(buffer) = &fills.instances {
            queue.write_buffer(buffer, 0, bytes);
        }
    }

    /// Draws `grid` into `target`, cleared to the frame's background first.
    pub fn render(&self, encoder: &mut wgpu::CommandEncoder, grid: &Grid, target: &wgpu::TextureView) {
        let mut pass = Self::pass(encoder, target, grid.background());
        self.draw(&mut pass, grid);
    }

    /// A pass that draws into `target`, cleared to `background`.
    pub fn pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        background: Rgb,
    ) -> wgpu::RenderPass<'a> {
        let channel = |value: u8| f64::from(value) / 255.0;
        let clear =
            wgpu::Color { r: channel(background.r), g: channel(background.g), b: channel(background.b), a: 1.0 };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("terminal"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            })],
            ..wgpu::RenderPassDescriptor::default()
        })
    }

    /// Draws the frame `grid` was prepared with last, within its clip.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, grid: &Grid) {
        let Some(mask) = &self.mask_texture else {
            return;
        };
        let [x, y, width, height] = grid.clip;
        if width == 0 || height == 0 {
            return;
        }
        pass.set_scissor_rect(x, y, width, height);
        pass.set_bind_group(0, &grid.globals_group, &[]);
        let slots = grid.slots;
        let cursor = slots.range(Part::Backgrounds).end;
        let solid = |pass: &mut wgpu::RenderPass<'_>, quads: Range<u32>| {
            pass.set_vertex_buffer(0, grid.instances.slice(..));
            pass.set_bind_group(1, &mask.group, &[]);
            pass.set_pipeline(&self.solid);
            pass.draw(0..4, quads);
        };
        grid.images.draw(pass, &self.color, Layer::BelowBackground);
        solid(pass, 0..cursor);
        grid.images.draw(pass, &self.color, Layer::BelowText);
        solid(pass, cursor..cursor + CURSOR_SLOTS as u32);
        if let Some(color) = &self.color_texture {
            pass.set_pipeline(&self.color);
            pass.set_bind_group(1, &color.group, &[]);
            pass.draw(0..4, slots.range(Part::Colors));
            pass.set_bind_group(1, &mask.group, &[]);
        }
        pass.set_pipeline(&self.mask);
        pass.draw(0..4, slots.range(Part::Underlines).start..slots.range(Part::Glyphs).end);
        grid.images.draw(pass, &self.color, Layer::AboveText);
    }

    /// Draws the rectangles `fills` was prepared with.
    pub fn draw_fills(&self, pass: &mut wgpu::RenderPass<'_>, fills: &Fills, size: (u32, u32)) {
        let (Some(instances), Some(mask)) = (&fills.instances, &self.mask_texture) else { return };
        if fills.quads.is_empty() || size.0 == 0 || size.1 == 0 {
            return;
        }
        pass.set_scissor_rect(0, 0, size.0, size.1);
        pass.set_bind_group(0, &fills.globals_group, &[]);
        pass.set_bind_group(1, &mask.group, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.set_pipeline(&self.fill);
        pass.draw(0..4, 0..fills.quads.len() as u32);
    }

    fn upload_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, glyphs: &mut Glyphs) {
        let atlas = glyphs.atlas_mut();
        let dirty = atlas.take_dirty();
        let format = wgpu::TextureFormat::R8Unorm;
        let texture = self.mask_texture.take();
        self.mask_texture = self.sync(device, queue, texture, atlas.size(), atlas.pixels(), dirty, format);
        let dirty = atlas.take_color_dirty();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let (side, pixels) = (atlas.color_size(), atlas.color_pixels());
        let texture = self.color_texture.take();
        self.color_texture = self.sync(device, queue, texture, side, pixels, dirty, format);
    }

    #[allow(clippy::too_many_arguments)]
    fn sync(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: Option<Texture>,
        side: u32,
        pixels: &[u8],
        dirty: Option<Region>,
        format: wgpu::TextureFormat,
    ) -> Option<Texture> {
        if side == 0 {
            return None;
        }
        let channels = format.block_copy_size(None).unwrap_or(1);
        let write = |texture: &wgpu::Texture, region: Region| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: region.x, y: region.y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: u64::from((region.y * side + region.x) * channels),
                    bytes_per_row: Some(side * channels),
                    rows_per_image: None,
                },
                wgpu::Extent3d { width: region.width, height: region.height, depth_or_array_layers: 1 },
            );
        };
        if let Some(texture) = texture
            && texture.side == side
        {
            if let Some(region) = dirty {
                write(&texture.pixels, region);
            }
            return Some(texture);
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        write(&texture, Region { x: 0, y: 0, width: side, height: side });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        Some(Texture { pixels: texture, group, side })
    }
}

impl Grid {
    /// The background of the frame prepared last.
    pub fn background(&self) -> Rgb {
        self.state.background
    }

    /// Rebuilds the dirty rows. A full atlas is reset once and every row
    /// rebuilt; if it fills again, it may grow larger, and a glyph that
    /// still does not fit is left out.
    fn build(&mut self, frame: &Frame, glyphs: &mut Glyphs) {
        let mut reset = false;
        'rebuild: loop {
            for line in 0..self.state.lines {
                if !self.dirty[line] {
                    continue;
                }
                let builder = RowBuilder {
                    cells: frame.row(line),
                    top: line,
                    cell: self.state.cell,
                    text_offset: self.state.text_offset,
                    background: self.state.background,
                    cursor: self.cursor.filter(|key| key.cursor.y == line),
                    reset,
                };
                let starts = PARTS.map(|part| self.slots.start(part, line));
                let Ok(used) = builder.build(&mut self.quads, starts, glyphs) else {
                    glyphs.reset(glyphs.atlas().allow_large());
                    reset = true;
                    self.dirty.fill(true);
                    continue 'rebuild;
                };
                for ((start, used), old) in starts.into_iter().zip(used).zip(self.used[line]) {
                    self.quads[start + used..start + old.max(used)].fill(Quad::zeroed());
                    self.writes.push(start..start + old.max(used));
                }
                self.used[line] = used;
            }
            return;
        }
    }

    /// Writes the changed slots, merging writes less than a row apart.
    fn upload_instances(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.writes.sort_by_key(|range| range.start);
        let limit = STAGING_CHUNK / size_of::<Quad>();
        let mut pending: Option<Range<usize>> = None;
        let mut writes = std::mem::take(&mut self.writes);
        for range in writes.drain(..).filter(|range| !range.is_empty()) {
            match &mut pending {
                Some(merged) if range.start <= merged.end + self.slots.columns && range.end - merged.start <= limit => {
                    merged.end = merged.end.max(range.end);
                }
                _ => {
                    if let Some(merged) = pending.replace(range) {
                        self.write(encoder, merged);
                    }
                }
            }
        }
        if let Some(merged) = pending {
            self.write(encoder, merged);
        }
        self.writes = writes;
        self.staging.finish_and_recall_on_submit(encoder);
    }

    fn write(&mut self, encoder: &mut wgpu::CommandEncoder, range: Range<usize>) {
        let bytes: &[u8] = bytemuck::cast_slice(&self.quads[range.clone()]);
        let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) else { return };
        let offset = (range.start * size_of::<Quad>()) as u64;
        self.staging.write_buffer(encoder, &self.instances, offset, size).copy_from_slice(bytes);
    }
}

fn instance_buffer(device: &wgpu::Device, quads: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("quads"),
        size: (quads * size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn cursor_quads(out: &mut [Quad], cells: &[FrameCell], key: CursorKey, cell: (u32, u32)) {
    let (width, height) = (cell.0 as f32, cell.1 as f32);
    let thickness = key.scale.max(1.0);
    let count = match key.shape {
        CursorShape::Bar => 1,
        CursorShape::Block | CursorShape::Underline => key.cursor.width,
    };
    for ((x, cell), out) in cells.iter().enumerate().skip(key.cursor.x).take(count).zip(out) {
        let left = x as f32 * width;
        let top = key.cursor.y as f32 * height;
        let rect = match key.shape {
            CursorShape::Block => [left, top, width, height],
            CursorShape::Underline => [left, top + height - thickness, width, thickness],
            CursorShape::Bar => [left, top, thickness, height],
        };
        *out = Quad::solid(rect, key.color.unwrap_or(cell.fg));
    }
}

struct RowBuilder<'a> {
    cells: &'a [FrameCell],
    top: usize,
    cell: (u32, u32),
    text_offset: u32,
    background: Rgb,
    cursor: Option<CursorKey>,
    /// Whether the atlas was reset during this update: a glyph that does
    /// not fit then grows it past its usual limit, or is left out.
    reset: bool,
}

impl RowBuilder<'_> {
    /// Writes the row's quads into the slots of each part that start at
    /// `starts`, and returns how many each part took.
    fn build(&self, quads: &mut [Quad], starts: [usize; 4], glyphs: &mut Glyphs) -> Result<[usize; 4], Full> {
        let mut used = [0; 4];
        let mut push = |part: Part, quad: Quad| {
            let part = part as usize;
            quads[starts[part] + used[part]] = quad;
            used[part] += 1;
        };
        let (width, height) = (self.cell.0 as f32, self.cell.1 as f32);
        let top = self.top as f32 * height;
        let mut x = 0;
        while x < self.cells.len() {
            let bg = self.cells[x].bg;
            let end = x + self.cells[x..].iter().take_while(|cell| cell.bg == bg).count();
            if bg != self.background {
                push(Part::Backgrounds, Quad::solid([x as f32 * width, top, (end - x) as f32 * width, height], bg));
            }
            x = end;
        }
        let top = top + self.text_offset as f32;
        for (x, cell) in self.cells.iter().enumerate() {
            let found = self.lookup(glyphs, cell)?;
            let left = x as f32 * width;
            let atlas = glyphs.atlas();
            let (side, color_side) = (atlas.size() as f32, atlas.color_size() as f32);
            if let Some(index) = found.underline {
                let slot = atlas.entry(index).mask;
                push(Part::Underlines, quad(left, top, slot, slot, side, cell.underline_color, u8::MAX));
            }
            let Some(index) = found.text else { continue };
            let entry = atlas.entry(index);
            let slot = entry.mask;
            if entry.has_mask {
                let ink = self.ink(x);
                let spacer = self.cells.get(x + 1).filter(|next| cell.width == 2 && next.width == 0);
                if spacer.is_some() && self.ink(x + 1) != ink {
                    let split = width / slot.width as f32;
                    let mut first = quad(left, top, slot, slot, side, ink, u8::MAX);
                    let mut second = quad(left, top, slot, slot, side, self.ink(x + 1), u8::MAX);
                    first.rect[2] = width;
                    first.uv[2] = first.uv[0] + (first.uv[2] - first.uv[0]) * split;
                    second.rect[0] += width;
                    second.rect[2] -= width;
                    second.uv[0] = first.uv[2];
                    push(Part::Glyphs, first);
                    push(Part::Glyphs, second);
                } else {
                    push(Part::Glyphs, quad(left, top, slot, slot, side, ink, u8::MAX));
                }
            }
            if let Some(color) = entry.color {
                let opacity = if cell.style.contains(crate::Style::FAINT) { 0x80 } else { u8::MAX };
                let white = Rgb::new(u8::MAX, u8::MAX, u8::MAX);
                push(Part::Colors, quad(left, top, slot, color, color_side, white, opacity));
            }
        }
        Ok(used)
    }

    fn lookup(&self, glyphs: &mut Glyphs, cell: &FrameCell) -> Result<CellGlyphs, Full> {
        match glyphs.cell(cell) {
            Err(Full) if self.reset && !glyphs.atlas().allow_large() => {
                glyphs.atlas_mut().set_allow_large(true);
                Ok(glyphs.cell(cell).unwrap_or_default())
            }
            Err(Full) if self.reset => Ok(CellGlyphs::default()),
            found => found,
        }
    }

    /// The text color of the cell at `x`: its background under a block cursor.
    fn ink(&self, x: usize) -> Rgb {
        let cell = &self.cells[x];
        match self.cursor {
            Some(key)
                if key.shape == CursorShape::Block && (key.cursor.x..key.cursor.x + key.cursor.width).contains(&x) =>
            {
                cell.bg
            }
            _ => cell.fg,
        }
    }
}

/// A glyph quad at `left`, `top` the size of `slot`, sampling `source` of
/// a texture `side` pixels wide.
fn quad(left: f32, top: f32, slot: Region, source: Region, side: f32, color: Rgb, alpha: u8) -> Quad {
    let uv = [
        source.x as f32 / side,
        source.y as f32 / side,
        (source.x + source.width) as f32 / side,
        (source.y + source.height) as f32 / side,
    ];
    Quad { rect: [left, top, slot.width as f32, slot.height as f32], uv, color: [color.r, color.g, color.b, alpha] }
}
