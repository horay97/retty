use retty_terminal::Image;

use crate::gpu::Quad;
use crate::{Frame, FrameImage};

/// Where an image is drawn among the terminal's layers, by its z-index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    BelowBackground,
    BelowText,
    AboveText,
}

impl Layer {
    fn of(z: i32) -> Self {
        if z < i32::MIN / 2 {
            Self::BelowBackground
        } else if z < 0 {
            Self::BelowText
        } else {
            Self::AboveText
        }
    }
}

#[derive(Debug)]
struct Texture {
    image: Image,
    group: wgpu::BindGroup,
}

#[derive(Debug, Clone)]
struct Drawn {
    image: Image,
    quad: Quad,
    layer: Layer,
}

/// The images of a frame: a texture for each, kept while a placement
/// shows it, and a quad for each placement on the viewport.
#[derive(Debug)]
pub(crate) struct Images {
    sampler: wgpu::Sampler,
    textures: Vec<Texture>,
    drawn: Vec<Drawn>,
    next: Vec<Drawn>,
    instances: Option<wgpu::Buffer>,
}

/// What [`Images::prepare`] needs from the renderer.
pub(crate) struct Resources<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
    pub(crate) layout: &'a wgpu::BindGroupLayout,
}

impl Images {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self { sampler, textures: Vec::new(), drawn: Vec::new(), next: Vec::new(), instances: None }
    }

    /// Lays out the frame's images in cells of `cell` pixels and uploads
    /// what changed. Returns whether it wrote to `staging`.
    pub(crate) fn prepare(
        &mut self,
        resources: &Resources<'_>,
        encoder: &mut wgpu::CommandEncoder,
        staging: &mut wgpu::util::StagingBelt,
        frame: &Frame,
        cell: (u32, u32),
    ) -> bool {
        let viewport = ((frame.columns() as u32 * cell.0) as f32, (frame.lines() as u32 * cell.1) as f32);
        let limit = resources.device.limits().max_texture_dimension_2d;
        self.next.clear();
        for image in frame.images() {
            let source = &image.placement.image;
            if source.width() > limit || source.height() > limit {
                continue;
            }
            let quad = quad(image, cell);
            let [x, y, width, height] = quad.rect;
            if x < viewport.0 && y < viewport.1 && x + width > 0.0 && y + height > 0.0 {
                self.next.push(Drawn { image: source.clone(), quad, layer: Layer::of(image.placement.z) });
            }
        }
        let unchanged = self.next.len() == self.drawn.len()
            && self
                .next
                .iter()
                .zip(&self.drawn)
                .all(|(a, b)| a.image.same(&b.image) && a.quad == b.quad && a.layer == b.layer);
        if unchanged {
            return false;
        }
        std::mem::swap(&mut self.drawn, &mut self.next);
        self.textures.retain(|texture| self.drawn.iter().any(|drawn| drawn.image.same(&texture.image)));
        for drawn in &self.drawn {
            if !self.textures.iter().any(|texture| texture.image.same(&drawn.image)) {
                let group = self.upload(resources, &drawn.image);
                self.textures.push(Texture { image: drawn.image.clone(), group });
            }
        }
        let quads: Vec<Quad> = self.drawn.iter().map(|drawn| drawn.quad).collect();
        let bytes: &[u8] = bytemuck::cast_slice(&quads);
        let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) else {
            return false;
        };
        if self.instances.as_ref().is_none_or(|buffer| buffer.size() < size.get()) {
            self.instances = Some(resources.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("images"),
                size: size.get().next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let buffer = self.instances.as_ref().expect("an image buffer");
        staging.write_buffer(encoder, buffer, 0, size).copy_from_slice(bytes);
        true
    }

    /// Draws the images in `layer` with `pipeline`, which blends
    /// premultiplied colors.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline, layer: Layer) {
        let Some(instances) = &self.instances else { return };
        let mut bound = false;
        for (index, drawn) in (0u32..).zip(&self.drawn).filter(|(_, drawn)| drawn.layer == layer) {
            let Some(texture) = self.textures.iter().find(|texture| texture.image.same(&drawn.image)) else {
                continue;
            };
            if !bound {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, instances.slice(..));
                bound = true;
            }
            pass.set_bind_group(1, &texture.group, &[]);
            pass.draw(0..4, index..index + 1);
        }
    }

    fn upload(&self, resources: &Resources<'_>, image: &Image) -> wgpu::BindGroup {
        let size = wgpu::Extent3d { width: image.width(), height: image.height(), depth_or_array_layers: 1 };
        let texture = resources.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let premultiplied;
        let data = if image.is_opaque() {
            image.data()
        } else {
            premultiplied = premultiply(image.data());
            &premultiplied
        };
        resources.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(image.width() * 4), rows_per_image: None },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        resources.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image"),
            layout: resources.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }
}

/// The quad of `image` in cells of `cell` pixels.
fn quad(image: &FrameImage, cell: (u32, u32)) -> Quad {
    let placement = &image.placement;
    let x = placement.column as f32 * cell.0 as f32 + placement.offset.0 as f32;
    let y = image.line as f32 * cell.1 as f32 + placement.offset.1 as f32;
    let (width, height) = placement.size(cell);
    Quad {
        rect: [x, y, width as f32, height as f32],
        uv: [0.0, 0.0, 1.0, 1.0],
        color: [255, 255, 255, placement.opacity],
    }
}

fn premultiply(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    for pixel in out.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    out
}
