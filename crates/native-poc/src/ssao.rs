//! Screen-space ambient occlusion, ported from `viewer::ssao.rs`: a depth
//! pre-pass of the opaque queue at the target's resolution, a hemisphere
//! sampling pass, then a 5×5 box blur. The gear material reads the result
//! at its own pixel (`gear_common.frag::screen_occlusion`).

use bytemuck::{Pod, Zeroable};

use crate::gpu::GpuBatch;
use crate::item::Stage;
use crate::math::Camera;

const SHADER: &str = include_str!("ssao.wgsl");
/// Samples of the spiral: `Quality::Full.occlusion_samples()`.
const SAMPLES: f32 = 16.0;
/// Sampling radius around each pixel, in meters: `ssao.rs::RADIUS`.
const RADIUS: f32 = 0.2;

/// The occlusion uniforms, mirroring `ssao.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    resolution: [f32; 2],
    aspect: f32,
    tan_half_fov: f32,
    z_near: f32,
    z_far: f32,
    radius: f32,
    samples: f32,
}

/// The targets of one viewport size.
struct Targets {
    // Views keep their textures alive.
    depth_view: wgpu::TextureView,
    raw_view: wgpu::TextureView,
    blurred_view: wgpu::TextureView,
    occlusion_bind: wgpu::BindGroup,
    blur_bind: wgpu::BindGroup,
}

/// The depth pre-pass, the occlusion pass and the blur.
pub struct Ssao {
    white: wgpu::TextureView,
    targets: Option<Targets>,
    uniform: wgpu::Buffer,
    depth_pipeline: wgpu::RenderPipeline,
    occlusion_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    occlusion_layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    size: [u32; 2],
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    size: [u32; 2],
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Ssao {
    /// `gear_layout` is the per-batch layout the depth pre-pass draws with:
    /// the gear vertex shader needs the camera and the bones.
    pub fn new(
        device: &wgpu::Device,
        gear_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssao"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture_entry =
            |binding: u32, sample_type: wgpu::TextureSampleType| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            };
        let occlusion_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssao occlusion"),
            entries: &[
                uniform_entry(0),
                texture_entry(1, wgpu::TextureSampleType::Depth),
            ],
        });
        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssao blur"),
            entries: &[
                uniform_entry(0),
                texture_entry(2, wgpu::TextureSampleType::Float { filterable: true }),
            ],
        });
        let fullscreen = |layout: &wgpu::BindGroupLayout,
                          entry: &'static str,
                          label: &'static str| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let occlusion_pipeline = fullscreen(&occlusion_layout, "fs_occlusion", "ssao occlusion");
        let blur_pipeline = fullscreen(&blur_layout, "fs_blur", "ssao blur");

        // The depth pre-pass draws the gear vertex shader with no fragment
        // target: it needs only the per-batch group.
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gear"),
            source: wgpu::ShaderSource::Wgsl(crate::gpu::shader::gear_shader().into()),
        });
        let depth_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ssao depth"),
                bind_group_layouts: &[Some(gear_layout)],
                immediate_size: 0,
            });
        let attributes: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x4,
            3 => Float32x2,
            4 => Float32x2,
            5 => Float32,
            6 => Uint16x4,
            7 => Float32x4,
        ];
        let depth_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssao depth"),
            layout: Some(&depth_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<crate::item::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssao"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Open everywhere: the stand-in while the pass is off or before the
        // first frame.
        let white = texture(
            device,
            "ssao open",
            wgpu::TextureFormat::R8Unorm,
            [1, 1],
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let white = white.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            white,
            targets: None,
            uniform,
            depth_pipeline,
            occlusion_pipeline,
            blur_pipeline,
            occlusion_layout,
            blur_layout,
            format,
            size: [0, 0],
        }
    }

    /// Creates the targets for `size`; call again when the viewport changes.
    pub fn resize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2]) {
        if size == self.size {
            return;
        }
        self.size = size;
        let format = self.format;
        let depth = texture(
            device,
            "ssao depth",
            wgpu::TextureFormat::Depth32Float,
            size,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let raw = texture(
            device,
            "ssao raw",
            format,
            size,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let blurred = texture(
            device,
            "ssao blurred",
            format,
            size,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let raw_view = raw.create_view(&wgpu::TextureViewDescriptor::default());
        let blurred_view = blurred.create_view(&wgpu::TextureViewDescriptor::default());
        let occlusion_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssao occlusion"),
            layout: &self.occlusion_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
            ],
        });
        let blur_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssao blur"),
            layout: &self.blur_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&raw_view),
                },
            ],
        });
        let _ = queue;
        self.targets = Some(Targets {
            depth_view,
            raw_view,
            blurred_view,
            occlusion_bind,
            blur_bind,
        });
    }

    /// The uniforms of this frame: the camera's cone and the target size.
    pub fn write(&self, queue: &wgpu::Queue, camera: &Camera, aspect: f32) {
        let uniform = Uniform {
            resolution: [self.size[0] as f32, self.size[1] as f32],
            aspect,
            tan_half_fov: (crate::math::FOV * 0.5).tan(),
            z_near: camera.near(),
            z_far: camera.far(),
            radius: RADIUS,
            samples: SAMPLES,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    /// The depth pre-pass: the opaque queue into the occlusion depth map.
    pub fn draw_depth(&self, encoder: &mut wgpu::CommandEncoder, batches: &[GpuBatch]) {
        let Some(targets) = &self.targets else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssao depth"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.depth_pipeline);
        for batch in batches.iter().filter(|batch| batch.stage == Stage::Opaque) {
            pass.set_bind_group(0, &batch.bind_group, &[]);
            pass.set_vertex_buffer(0, batch.vertices.slice(..));
            pass.draw(0..batch.vertex_count, 0..1);
        }
    }

    /// The occlusion pass and its blur, into the target read by the gear.
    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(targets) = &self.targets else {
            return;
        };
        for (pipeline, bind, view, label) in [
            (
                &self.occlusion_pipeline,
                &targets.occlusion_bind,
                &targets.raw_view,
                "ssao occlusion",
            ),
            (
                &self.blur_pipeline,
                &targets.blur_bind,
                &targets.blurred_view,
                "ssao blur",
            ),
        ] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// The blurred occlusion, or the open 1×1 when the pass is off.
    #[must_use]
    pub fn occlusion(&self) -> &wgpu::TextureView {
        self.targets
            .as_ref()
            .map_or(&self.white, |targets| &targets.blurred_view)
    }
}
