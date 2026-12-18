//! Draws what egui lays out with the app's wgpu device, blending in gamma
//! space as egui's colors are given.

use std::collections::HashMap;

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex};
use egui::{TextureId, TexturesDelta};

struct Texture {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

pub(crate) struct Painter {
    pipeline: wgpu::RenderPipeline,
    screen: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<TextureId, Texture>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

fn buffer(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("egui"),
        size: size.max(4).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Painter {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("egui.wgsl"));
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("egui screen"),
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
            label: Some("egui texture"),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("egui"),
            bind_group_layouts: &[Some(&screen_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("egui"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let screen = buffer(device, wgpu::BufferUsages::UNIFORM, 16);
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("egui screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: screen.as_entire_binding() }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("egui"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            pipeline,
            screen,
            screen_group,
            texture_layout,
            sampler,
            textures: HashMap::new(),
            vertices: buffer(device, wgpu::BufferUsages::VERTEX, 1 << 16),
            indices: buffer(device, wgpu::BufferUsages::INDEX, 1 << 16),
        }
    }

    fn set_textures(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, delta: &TexturesDelta) {
        for (id, images) in &delta.set {
            for image in images {
                let ImageData::Color(color) = &image.image;
                let [width, height] = color.resolution().map(|side| side as u32);
                let pixels: &[u8] = bytemuck::cast_slice(color.pixels());
                let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
                if image.pos.is_none() || !self.textures.contains_key(id) {
                    let texture = device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("egui"),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("egui texture"),
                        layout: &self.texture_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(&self.sampler),
                            },
                        ],
                    });
                    self.textures.insert(*id, Texture { texture, group });
                }
                let [x, y] = image.pos.unwrap_or([0, 0]).map(|at| at as u32);
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.textures[id].texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    pixels,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * width), rows_per_image: None },
                    size,
                );
            }
        }
    }

    /// Draws `primitives` over `target`, cleared to `clear` first when
    /// given, for a surface of `size` pixels at `pixels_per_point`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: [u32; 2],
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        delta: &TexturesDelta,
        clear: Option<wgpu::Color>,
    ) {
        self.set_textures(device, queue, delta);
        let points = [size[0] as f32 / pixels_per_point, size[1] as f32 / pixels_per_point, 0.0, 0.0];
        queue.write_buffer(&self.screen, 0, bytemuck::cast_slice(&points));
        let meshes: Vec<_> = primitives
            .iter()
            .filter_map(|clipped| match &clipped.primitive {
                Primitive::Mesh(mesh) => Some((clipped.clip_rect, mesh)),
                _ => None,
            })
            .collect();
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut draws = Vec::with_capacity(meshes.len());
        for (clip, mesh) in &meshes {
            let first = indices.len() as u32;
            let base = vertices.len() as i32;
            vertices.extend_from_slice(&mesh.vertices);
            indices.extend_from_slice(&mesh.indices);
            draws.push((*clip, mesh.texture_id, first..indices.len() as u32, base));
        }
        let vertex_bytes: &[u8] = bytemuck::cast_slice(&vertices);
        let index_bytes: &[u8] = bytemuck::cast_slice(&indices);
        if vertex_bytes.len() as u64 > self.vertices.size() {
            self.vertices = buffer(device, wgpu::BufferUsages::VERTEX, vertex_bytes.len() as u64 * 2);
        }
        if index_bytes.len() as u64 > self.indices.size() {
            self.indices = buffer(device, wgpu::BufferUsages::INDEX, index_bytes.len() as u64 * 2);
        }
        if !vertex_bytes.is_empty() {
            let padded = vertex_bytes.len().next_multiple_of(4);
            let mut bytes = vertex_bytes.to_vec();
            bytes.resize(padded, 0);
            queue.write_buffer(&self.vertices, 0, &bytes);
            queue.write_buffer(&self.indices, 0, index_bytes);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.screen_group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (clip, texture, range, base) in draws {
                let Some(texture) = self.textures.get(&texture) else { continue };
                let left = (clip.min.x * pixels_per_point).round().clamp(0.0, size[0] as f32) as u32;
                let top = (clip.min.y * pixels_per_point).round().clamp(0.0, size[1] as f32) as u32;
                let right = (clip.max.x * pixels_per_point).round().clamp(0.0, size[0] as f32) as u32;
                let bottom = (clip.max.y * pixels_per_point).round().clamp(0.0, size[1] as f32) as u32;
                if right <= left || bottom <= top {
                    continue;
                }
                pass.set_scissor_rect(left, top, right - left, bottom - top);
                pass.set_bind_group(1, &texture.group, &[]);
                pass.draw_indexed(range, base, 0..1);
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }
}
