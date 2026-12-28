//! Draws meshes of the core with wgpu, and the interface over them.
//!
//! Meshes are drawn with 4x MSAA; ink uses a depth test, so that overlapping
//! triangles of one stroke never blend twice.

use notation_core::{Mesh, Vertex};
use std::sync::Arc;
use wgpu::util::DeviceExt;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PAPER_SIZE: u32 = 512;
/// Of the uniforms of one mesh in their buffer.
const UNIFORM_STRIDE: u64 = 256;

/// Maps page points to pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

pub struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    /// Drawn with this picture.
    image: Option<wgpu::BindGroup>,
}

/// A mesh to draw in the next frame.
pub struct Draw {
    pub mesh: Arc<GpuMesh>,
    pub place: Place,
    pub ink: bool,
    /// Pixels: x, y, width, height.
    pub clip: Option<[f32; 4]>,
}

/// The interface, as egui left it.
pub struct Overlay<'a> {
    /// Under the ink: the tables, drawn with the pages.
    pub under: Under<'a>,
    pub renderer: &'a mut egui_wgpu::Renderer,
    pub jobs: &'a [egui::ClippedPrimitive],
    pub textures: &'a egui::TexturesDelta,
    pub pixels_per_point: f32,
}

/// What egui draws between the meshes, after the first `after` of them.
pub struct Under<'a> {
    pub renderer: &'a mut egui_wgpu::Renderer,
    pub jobs: &'a [egui::ClippedPrimitive],
    pub after: usize,
}

struct Targets {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct Gfx {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    /// Name of the graphics card and of the interface used to reach it.
    pub adapter: String,
    pub present_adapter: wgpu::Adapter,
    flat: wgpu::RenderPipeline,
    ink: wgpu::RenderPipeline,
    image: wgpu::RenderPipeline,
    image_layout: wgpu::BindGroupLayout,
    image_sampler: wgpu::Sampler,
    uniform_layout: wgpu::BindGroupLayout,
    paper: wgpu::BindGroup,
    uniforms: (wgpu::Buffer, wgpu::BindGroup),
    targets: Option<Targets>,
}

impl Gfx {
    /// `surface`: what it has to be able to draw on, if anything.
    pub fn new(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> Result<Gfx, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        // Colors are blended as in the other apps, without a linear target.
        let wanted = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm];
        let format = match surface.map(|s| s.get_capabilities(&adapter).formats) {
            Some(formats) => wanted.into_iter().find(|f| formats.contains(f)).or(formats.first().copied()).ok_or("The window can not be drawn on.")?,
            None => wgpu::TextureFormat::Rgba8Unorm,
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ink"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ink.wgsl").into()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                count: None,
            }],
        });
        let paper_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
            label: None,
            bind_group_layouts: &[Some(&uniform_layout), Some(&paper_layout)],
            ..Default::default()
        });
        let blend = |src_factor| wgpu::BlendComponent { src_factor, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add };
        let pipeline = |ink: bool, image: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if image { "image" } else if ink { "ink" } else { "flat" }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if image { "image_vertex" } else { "mesh_vertex" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Unorm8x4, 3 => Uint32, 4 => Float32, 5 => Float32],
                    })],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(ink),
                    depth_compare: Some(if ink { wgpu::CompareFunction::Less } else { wgpu::CompareFunction::Always }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if image { "image_fragment" } else { "mesh_fragment" }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState { color: blend(wgpu::BlendFactor::SrcAlpha), alpha: blend(wgpu::BlendFactor::One) }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (flat, ink, image) = (pipeline(false, false), pipeline(true, false), pipeline(false, true));

        let size = wgpu::Extent3d { width: PAPER_SIZE, height: PAPER_SIZE, depth_or_array_layers: 1 };
        let texture = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("paper"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &paper_heights(PAPER_SIZE as usize),
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let paper = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &paper_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let image_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = uniform_buffer(&device, &uniform_layout, 64);
        let info = adapter.get_info();
        let name = format!("{} ({:?})", info.name, info.backend);
        Ok(Gfx { device, queue, format, adapter: name, present_adapter: adapter, flat, ink, image, image_layout: paper_layout, image_sampler, uniform_layout, paper, uniforms, targets: None })
    }

    /// For `Under`: draws with the samples and the depth of the pages.
    pub fn under_renderer(&self) -> egui_wgpu::Renderer {
        let options = egui_wgpu::RendererOptions { msaa_samples: SAMPLES, depth_stencil_format: Some(DEPTH), ..Default::default() };
        egui_wgpu::Renderer::new(&self.device, self.format, options)
    }

    /// None for an empty mesh.
    pub fn upload(&self, mesh: &Mesh) -> Option<Arc<GpuMesh>> {
        if mesh.is_empty() {
            return None;
        }
        // SAFETY: `Vertex` is `repr(C)`, made of seven fields of four bytes: no padding.
        let bytes = unsafe { std::slice::from_raw_parts(mesh.vertices.as_ptr().cast::<u8>(), size_of_val(mesh.vertices.as_slice())) };
        let make = |contents, usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        Some(Arc::new(GpuMesh {
            vertices: make(bytes, wgpu::BufferUsages::VERTEX),
            indices: make(bytemuck::cast_slice(&mesh.indices), wgpu::BufferUsages::INDEX),
            count: mesh.indices.len() as u32,
            image: None,
        }))
    }

    /// A picture (RGBA, not premultiplied, `size` pixels) covering `rect` (points: x, y, width, height).
    pub fn upload_image(&self, pixels: &[u8], size: (u32, u32), rect: [f32; 4]) -> Option<Arc<GpuMesh>> {
        if size.0 == 0 || size.1 == 0 || pixels.len() != (size.0 * size.1 * 4) as usize {
            return None;
        }
        let most = self.device.limits().max_texture_dimension_2d;
        if size.0 > most || size.1 > most {
            return None;
        }
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("picture"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            pixels,
        );
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.image_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.image_sampler) },
            ],
        });
        let [x, y, w, h] = rect;
        let corner = |px: f32, py: f32, u: f32, v: f32| Vertex { x: px, y: py, z: 0.5, color: 0, material: 0, edge: u, texture_scale: v };
        let vertices = [corner(x, y, 0.0, 0.0), corner(x + w, y, 1.0, 0.0), corner(x + w, y + h, 1.0, 1.0), corner(x, y + h, 0.0, 1.0)];
        let mut mesh = self.upload(&Mesh { vertices: vertices.to_vec(), indices: vec![0, 1, 2, 0, 2, 3] })?;
        Arc::get_mut(&mut mesh)?.image = Some(group);
        Some(mesh)
    }

    fn prepare(&mut self, size: (u32, u32), draws: &[Draw]) {
        if draws.is_empty() {
            self.targets = None;
            return;
        }
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let make = |format| {
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: None,
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        // Never kept: some cards need no memory for them.
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            self.targets = Some(Targets { size, color: make(self.format), depth: make(DEPTH) });
        }
        if self.uniforms.0.size() < draws.len() as u64 * UNIFORM_STRIDE {
            self.uniforms = uniform_buffer(&self.device, &self.uniform_layout, draws.len().next_power_of_two() as u64);
        }
        let mut bytes = vec![0u8; draws.len() * UNIFORM_STRIDE as usize];
        for (d, out) in draws.iter().zip(bytes.chunks_mut(UNIFORM_STRIDE as usize)) {
            let u = [d.place.scale, 0.0, d.place.x, d.place.y, size.0 as f32, size.1 as f32, 0.0, 0.0];
            out[..32].copy_from_slice(bytemuck::cast_slice(&u));
        }
        self.queue.write_buffer(&self.uniforms.0, 0, &bytes);
    }

    /// Draws a frame: the meshes over `clear` (sRGB), then the interface. One of them there must be.
    pub fn render(&mut self, target: &wgpu::TextureView, size: (u32, u32), clear: [f64; 3], draws: &[Draw], overlay: Option<Overlay>) {
        self.render_over(target, size, wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: 1.0 }, draws, overlay);
    }

    /// Meshes alone, for the interface to show over something else.
    pub fn render_ink(&mut self, target: &wgpu::TextureView, size: (u32, u32), draws: &[Draw]) {
        self.render_over(target, size, wgpu::Color::TRANSPARENT, draws, None);
    }

    /// Meshes alone in a picture `size` pixels large, RGBA not premultiplied;
    /// `transparent`: where nothing is drawn, else on white.
    pub fn draw_picture(&mut self, size: (u32, u32), draws: &[Draw], transparent: bool) -> Result<Vec<u8>, String> {
        let texture = self.picture(size);
        let clear = if transparent { wgpu::Color::TRANSPARENT } else { wgpu::Color::WHITE };
        self.render_over(&texture.create_view(&Default::default()), size, clear, draws, None);
        let mut pixels = self.read(&texture)?;
        for p in pixels.chunks_mut(4) {
            let a = p[3] as u32;
            if a > 0 && a < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Ok(pixels)
    }

    fn render_over(&mut self, target: &wgpu::TextureView, size: (u32, u32), clear: wgpu::Color, draws: &[Draw], mut overlay: Option<Overlay>) {
        self.prepare(size, draws);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let clear = wgpu::LoadOp::Clear(clear);
        if let Some(o) = &mut overlay {
            let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: o.pixels_per_point };
            // Only texts and plain shapes: of the textures it needs that of the letters.
            for (id, deltas) in o.textures.set.iter().filter(|t| *t.0 == egui::TextureId::default()) {
                for delta in deltas {
                    o.under.renderer.update_texture(&self.device, &self.queue, *id, delta);
                }
            }
            o.under.renderer.update_buffers(&self.device, &self.queue, &mut encoder, o.under.jobs, &screen);
        }
        if let Some(targets) = &self.targets {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("page"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color,
                    depth_slice: None,
                    resolve_target: Some(target),
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let mut pass = pass.forget_lifetime();
            pass.set_bind_group(1, &self.paper, &[]);
            for (i, d) in draws.iter().enumerate() {
                if let Some(o) = overlay.as_ref().filter(|o| o.under.after == i && !o.under.jobs.is_empty()) {
                    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: o.pixels_per_point };
                    o.under.renderer.render(&mut pass, o.under.jobs, &screen);
                    pass.set_viewport(0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0);
                }
                let Some([x, y, w, h]) = pixels(d.clip, size) else { continue };
                pass.set_scissor_rect(x, y, w, h);
                match &d.mesh.image {
                    Some(group) => {
                        pass.set_pipeline(&self.image);
                        pass.set_bind_group(1, group, &[]);
                    }
                    None => {
                        pass.set_pipeline(if d.ink { &self.ink } else { &self.flat });
                        pass.set_bind_group(1, &self.paper, &[]);
                    }
                }
                pass.set_bind_group(0, &self.uniforms.1, &[i as u32 * UNIFORM_STRIDE as u32]);
                pass.set_vertex_buffer(0, d.mesh.vertices.slice(..));
                pass.set_index_buffer(d.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..d.mesh.count, 0, 0..1);
            }
            if let Some(o) = overlay.as_ref().filter(|o| o.under.after >= draws.len() && !o.under.jobs.is_empty()) {
                let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: o.pixels_per_point };
                o.under.renderer.render(&mut pass, o.under.jobs, &screen);
            }
        }
        if let Some(o) = overlay {
            let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: o.pixels_per_point };
            for (id, deltas) in &o.textures.set {
                for delta in deltas {
                    o.renderer.update_texture(&self.device, &self.queue, *id, delta);
                }
            }
            o.renderer.update_buffers(&self.device, &self.queue, &mut encoder, o.jobs, &screen);
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("interface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: if self.targets.is_some() { wgpu::LoadOp::Load } else { clear }, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            o.renderer.render(&mut pass.forget_lifetime(), o.jobs, &screen);
            for id in &o.textures.free {
                o.renderer.free_texture(id);
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    /// A texture to draw a picture in, which `read` can take from the card.
    pub fn picture(&self, size: (u32, u32)) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// A texture to draw a picture in, for the interface to show.
    pub fn small_picture(&self, size: (u32, u32)) -> wgpu::TextureView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        texture.create_view(&Default::default())
    }

    /// Its pixels, RGBA.
    pub fn read(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let (w, h) = (texture.width(), texture.height());
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: row as u64 * h as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        let data = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for line in data.chunks(row as usize) {
            out.extend_from_slice(&line[..w as usize * 4]);
        }
        if self.format == wgpu::TextureFormat::Bgra8Unorm {
            out.chunks_mut(4).for_each(|p| p.swap(0, 2));
        }
        Ok(out)
    }
}

/// The clip in whole pixels inside the target; None if nothing is left.
fn pixels(clip: Option<[f32; 4]>, size: (u32, u32)) -> Option<[u32; 4]> {
    let Some([x, y, w, h]) = clip else { return Some([0, 0, size.0, size.1]) };
    let side = |from: f32, length: f32, most: u32| {
        let start = from.floor().clamp(0.0, most as f32) as u32;
        let end = (from + length).ceil().clamp(0.0, most as f32) as u32;
        (end > start).then(|| (start, end - start))
    };
    let ((x, w), (y, h)) = (side(x, w, size.0)?, side(y, h, size.1)?);
    Some([x, y, w, h])
}

fn uniform_buffer(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, meshes: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: meshes * UNIFORM_STRIDE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &buffer, offset: 0, size: std::num::NonZeroU64::new(32) }),
        }],
    });
    (buffer, group)
}

/// Tooth of the paper: a tileable height map with a uniform distribution, the same
/// as in apple/Notation/Canvas/PaperTexture.swift, so that pencils look alike.
fn paper_heights(n: usize) -> Vec<u8> {
    let mut state: u64 = 0x6E6F746174696F6E;
    let mut random = move || {
        state = state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    };
    let mut height = vec![0f32; n * n];
    // Cells, stretch along the fibres, amplitude.
    for (cells, stretch, amplitude) in [(512, 1, 1.0), (256, 1, 0.8), (256, 4, 0.3), (64, 1, 0.2), (16, 1, 0.12f32)] {
        let (cx, cy): (usize, usize) = (cells / stretch, cells);
        let lattice: Vec<f32> = (0..cx * cy).map(|_| (random() >> 40) as f32 / (1 << 24) as f32).collect();
        let at = |i: usize, cells: usize| {
            let f = i as f32 * cells as f32 / n as f32;
            let (a, t) = (f as usize % cells, f - f.floor());
            (a, (a + 1) % cells, t * t * (3.0 - 2.0 * t))
        };
        for y in 0..n {
            let (y0, y1, ty) = at(y, cy);
            for x in 0..n {
                let (x0, x1, tx) = at(x, cx);
                let row = |y: usize| lattice[y * cx + x0] + (lattice[y * cx + x1] - lattice[y * cx + x0]) * tx;
                height[y * n + x] += amplitude * (row(y0) + (row(y1) - row(y0)) * ty);
            }
        }
    }
    // Each value becomes its rank.
    let mut order: Vec<usize> = (0..n * n).collect();
    order.sort_by(|a, b| height[*a].total_cmp(&height[*b]));
    let mut bytes = vec![0u8; n * n];
    for (rank, i) in order.into_iter().enumerate() {
        bytes[i] = (rank * 256 / (n * n)) as u8;
    }
    bytes
}
