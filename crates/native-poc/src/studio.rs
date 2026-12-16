//! The studio around the guardian: environment probe, key light shadow,
//! floor and backdrop, ported from `viewer::studio` (the web viewer's
//! character screen). Without it the POC clears to a flat colour and metals
//! have nothing to reflect.

use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::gpu::GpuBatch;
use crate::item::{Scene, Stage};
use crate::log::detail;
use crate::math::{self, Camera};

const SHADER_ENV: &str = include_str!("studio_env.wgsl");
const SHADER_BACKDROP: &str = concat!(
    include_str!("studio_uniform.wgsl"),
    include_str!("studio_backdrop.wgsl")
);
const SHADER_FLOOR: &str = concat!(
    include_str!("studio_uniform.wgsl"),
    include_str!("bones.wgsl"),
    include_str!("studio_floor.wgsl")
);

/// Radius of the floor, in meters; it fades out well before its edge.
const FLOOR_RADIUS: f32 = 2.2;
/// Side of the key light's shadow map.
const SHADOW_SIZE: u32 = 2048;
/// Side of the environment cube's first level, and its mip count.
const ENV_SIZE: u32 = 256;
const ENV_MIPS: u32 = 6;
/// Equirect the probe is drawn into, as `studio::environment`.
const EQUIRECT: (u32, u32) = (1024, 512);
/// Samples per prefiltered texel: `prefilter_sample_count` of the web viewer.
const PREFILTER_SAMPLES: u32 = 512;
/// How much of the probe's ambient reaches the material. The rig keeps the
/// web's intensities; the probe is scaled down because ours is the chain's
/// average radiance, not three-d's irradiance convolution, and at full
/// strength it washes the rig out: measured on `--shader 0`, mean luminance
/// 20 % over the unlit frame and no contrast gain. At 0.1 the studio sits
/// 7 % under that frame with 16 % more spread (see the calibration table in
/// this turn's report).
const AMBIENT_SCALE: f32 = 0.08;

/// The studio's uniform block, mirroring `studio_uniform.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StudioUniform {
    light_view_proj: [[f32; 4]; 4],
    key: [f32; 4],
    key_color: [f32; 4],
    fill: [f32; 4],
    fill_color: [f32; 4],
    rim0: [f32; 4],
    rim1: [f32; 4],
    rim_color: [f32; 4],
    ambient: [f32; 4],
    eye: [f32; 4],
    params: [f32; 4],
    center: [f32; 4],
    edge: [f32; 4],
    screen: [f32; 4],
    effects: [f32; 4],
}

/// Parameters of one environment pass.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EnvParams {
    face: u32,
    mips: u32,
    roughness: f32,
    samples: u32,
}

/// The studio's GPU state and the passes that draw it.
pub struct Studio {
    pub enabled: bool,
    uniform: wgpu::Buffer,
    values: StudioUniform,
    env: wgpu::TextureView,
    env_texture: wgpu::Texture,
    shadow: wgpu::TextureView,
    sampler: wgpu::Sampler,
    comparison: wgpu::Sampler,
    backdrop: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    backdrop_bind: wgpu::BindGroup,
    floor_bind: wgpu::BindGroup,
    shadow_bind: wgpu::BindGroup,
    floor_mesh: wgpu::Buffer,
    floor_vertices: u32,
}

/// Display sRGB to linear.
fn linear(color: [f32; 3]) -> [f32; 3] {
    color.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// An 8-bit sRGB colour as linear floats.
fn linear8(color: [u8; 3]) -> [f32; 3] {
    linear(color.map(|c| f32::from(c) / 255.0))
}

/// A triangle list of a flat disc of `radius`, at `centre`.
fn disc(centre: [f32; 3], radius: f32) -> Vec<[f32; 3]> {
    const SEGMENTS: usize = 64;
    let ring = |i: usize| {
        let angle = f32::from(u16::try_from(i % SEGMENTS).expect("few segments"))
            / f32::from(u16::try_from(SEGMENTS).expect("few segments"))
            * std::f32::consts::TAU;
        [
            centre[0] + radius * angle.cos(),
            centre[1],
            centre[2] + radius * angle.sin(),
        ]
    };
    (0..SEGMENTS)
        .flat_map(|i| [centre, ring(i), ring(i + 1)])
        .collect()
}

impl Studio {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        enabled: bool,
        camera: &wgpu::Buffer,
        bones: &wgpu::Buffer,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let env_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("environment"),
            size: wgpu::Extent3d {
                width: ENV_SIZE,
                height: ENV_SIZE,
                depth_or_array_layers: 6,
            },
            mip_level_count: ENV_MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let env = env_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("environment"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            mip_level_count: Some(ENV_MIPS),
            ..Default::default()
        });
        let shadow = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("shadow"),
                size: wgpu::Extent3d {
                    width: SHADOW_SIZE,
                    height: SHADOW_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("studio"),
            size: size_of::<StudioUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let floor_mesh = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("floor"),
            contents: bytemuck::cast_slice(&disc([0.0; 3], FLOOR_RADIUS)),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let fragment_uniform = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let vertex_uniform = |binding: u32| wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::VERTEX,
            ..fragment_uniform(binding)
        };

        let backdrop_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("backdrop"),
            entries: &[fragment_uniform(0)],
        });
        let floor_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("floor"),
            entries: &[
                fragment_uniform(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[vertex_uniform(0), vertex_uniform(6)],
        });
        let backdrop_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("backdrop"),
                bind_group_layouts: &[Some(&backdrop_layout)],
                immediate_size: 0,
            });
        let floor_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("floor"),
                bind_group_layouts: &[Some(&floor_layout)],
                immediate_size: 0,
            });
        let shadow_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow"),
                bind_group_layouts: &[Some(&shadow_layout)],
                immediate_size: 0,
            });

        let backdrop_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("backdrop"),
            source: wgpu::ShaderSource::Wgsl(SHADER_BACKDROP.into()),
        });
        let backdrop = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("backdrop"),
            layout: Some(&backdrop_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &backdrop_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &backdrop_module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let floor_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("floor"),
            source: wgpu::ShaderSource::Wgsl(SHADER_FLOOR.into()),
        });
        let floor = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("floor"),
            layout: Some(&floor_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &floor_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &floor_module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &floor_module,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<crate::item::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    // Position, then the skin at its offsets in `Vertex`.
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Uint16x4,
                            offset: 60,
                            shader_location: 6,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 68,
                            shader_location: 7,
                        },
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let floor_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("floor"),
            layout: &floor_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&env),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&shadow),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: camera.as_entire_binding(),
                },
            ],
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: bones.as_entire_binding(),
                },
            ],
        });
        let backdrop_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("backdrop"),
            layout: &backdrop_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });

        let mut values = StudioUniform {
            light_view_proj: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            key: [0.0; 4],
            key_color: [0.0; 4],
            fill: [0.0; 4],
            fill_color: [0.0; 4],
            rim0: [0.0; 4],
            rim1: [0.0; 4],
            rim_color: [0.0; 4],
            ambient: [0.0; 4],
            eye: [0.0; 4],
            params: [
                0.0,
                f32::from(u8::try_from(ENV_MIPS - 1).expect("few mips")),
                FLOOR_RADIUS,
                1.0,
            ],
            center: [0.0; 4],
            edge: [0.0; 4],
            screen: [1.0, 0.0, 0.0, 0.0],
            effects: [0.0; 4],
        };
        if enabled {
            // The web viewer's rig: warm key that casts, cool fill, two rims
            // from behind, and the probe's ambient.
            let light = |direction: [f32; 3], intensity: f32, color: [u8; 3]| {
                let direction = math::normalize(direction);
                let color = linear8(color);
                (
                    [direction[0], direction[1], direction[2], intensity],
                    [color[0], color[1], color[2], 1.0],
                )
            };
            let (key, key_color) = light([1.2, -1.4, -0.8], 4.2, [255, 244, 230]);
            let (fill, fill_color) = light([-1.5, -0.4, -1.0], 1.2, [185, 210, 255]);
            let (rim0, rim_color) = light([1.0, -0.6, 1.4], 5.0, [214, 228, 255]);
            let (rim1, _) = light([-1.0, -0.6, 1.4], 5.0, [214, 228, 255]);
            let ambient = linear8([200, 220, 255]);
            let center = linear([0.27, 0.28, 0.31]);
            let edge = linear([0.055, 0.06, 0.075]);
            values.key = key;
            values.key_color = key_color;
            values.fill = fill;
            values.fill_color = fill_color;
            values.rim0 = rim0;
            values.rim1 = rim1;
            values.rim_color = rim_color;
            values.ambient = [ambient[0], ambient[1], ambient[2], AMBIENT_SCALE];
            values.params[0] = 1.0;
            values.center = [center[0], center[1], center[2], 1.0];
            values.edge = [edge[0], edge[1], edge[2], 1.0];
        }
        queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&values));

        Self {
            enabled,
            uniform,
            values,
            env,
            env_texture,
            shadow,
            sampler,
            comparison: shadow_sampler,
            backdrop,
            floor,
            shadow_pipeline,
            backdrop_bind,
            floor_bind,
            shadow_bind,
            floor_mesh,
            floor_vertices: 0,
        }
    }

    /// The key light's shadow map, and the comparison sampler that PCFs it.
    #[must_use]
    pub fn shadow(&self) -> &wgpu::TextureView {
        &self.shadow
    }

    /// The comparison sampler of the shadow map.
    #[must_use]
    pub fn comparison(&self) -> &wgpu::Sampler {
        &self.comparison
    }

    /// The probe cube and the uniform buffer the gear material binds.
    pub fn bindings(&self) -> (&wgpu::TextureView, &wgpu::Buffer) {
        (&self.env, &self.uniform)
    }

    /// The studio's uniform buffer alone, for the game materials.
    #[must_use]
    pub fn uniform(&self) -> &wgpu::Buffer {
        &self.uniform
    }

    /// Builds the probe chain, the shadow map and the floor for `scene`.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        batches: &[GpuBatch],
    ) {
        if !self.enabled {
            return;
        }
        let started = Instant::now();
        self.environment(device, queue);
        let probe = started.elapsed();

        // The floor: a disc a hair under the soles, fading before its edge.
        let centre = [
            (scene.min[0] + scene.max[0]) * 0.5,
            scene.min[1] - 0.002,
            (scene.min[2] + scene.max[2]) * 0.5,
        ];
        let mesh = disc(centre, FLOOR_RADIUS);
        self.floor_vertices = u32::try_from(mesh.len()).expect("few floor vertices");
        queue.write_buffer(&self.floor_mesh, 0, bytemuck::cast_slice(&mesh));
        self.values.screen[1] = centre[0];
        self.values.screen[2] = centre[1];
        self.values.screen[3] = centre[2];

        // The key light's shadow: an orthographic map over the guardian.
        let direction =
            math::normalize([self.values.key[0], self.values.key[1], self.values.key[2]]);
        let body = [
            (scene.min[0] + scene.max[0]) * 0.5,
            (scene.min[1] + scene.max[1]) * 0.5,
            (scene.min[2] + scene.max[2]) * 0.5,
        ];
        let radius = (0.5
            * math::dot(
                math::sub(scene.max, scene.min),
                math::sub(scene.max, scene.min),
            )
            .sqrt())
        .max(0.5)
            * 1.1;
        let eye = math::sub(body, math::scale(direction, radius * 3.0));
        let view = math::look_at_rh(eye, body, [0.0, 1.0, 0.0]);
        let projection =
            math::orthographic_rh_zo(-radius, radius, -radius, radius, 0.0, radius * 6.0);
        self.values.light_view_proj = math::multiply(projection, view);
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&self.values));

        let shadow_begin = Instant::now();
        let mut shadow = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shadow"),
        });
        self.draw_shadow(&mut shadow, batches);
        queue.submit(Some(shadow.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        detail!(
            "studio: probe {:.1} ms, shadow {:.1} ms",
            probe.as_secs_f64() * 1000.0,
            shadow_begin.elapsed().as_secs_f64() * 1000.0
        );
    }

    /// The equirect probe and its GGX prefilter chain, on the GPU.
    fn environment(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let equirect = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("environment equirect"),
            size: wgpu::Extent3d {
                width: EQUIRECT.0,
                height: EQUIRECT.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let equirect_view = equirect.create_view(&wgpu::TextureViewDescriptor::default());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("environment"),
            source: wgpu::ShaderSource::Wgsl(SHADER_ENV.into()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("environment"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let prefilter_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("environment prefilter"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline = |layout: &wgpu::BindGroupLayout,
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
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let equirect_pipeline = pipeline(&uniform_layout, "fs_equirect", "equirect");
        let prefilter_pipeline = pipeline(&prefilter_layout, "fs_prefilter", "prefilter");

        let equirect_params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("equirect params"),
            contents: bytemuck::bytes_of(&EnvParams {
                face: 0,
                mips: ENV_MIPS,
                roughness: 0.0,
                samples: 1,
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let equirect_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("equirect"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: equirect_params.as_entire_binding(),
            }],
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("environment"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("equirect"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &equirect_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&equirect_pipeline);
            pass.set_bind_group(0, &equirect_bind, &[]);
            pass.draw(0..3, 0..1);
        }

        // One pass per face and level; the parameters of a pass are its own
        // buffer, so the whole chain is one submit.
        let texture = &self.env_texture;
        let mut prefilter_binds =
            Vec::with_capacity(usize::try_from(ENV_MIPS).expect("few mips") * 6);
        for mip in 0..ENV_MIPS {
            let roughness = f32::from(u16::try_from(mip).expect("few mips"))
                / f32::from(u16::try_from(ENV_MIPS - 1).expect("few mips"));
            for face in 0..6u32 {
                let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("prefilter params"),
                    contents: bytemuck::bytes_of(&EnvParams {
                        face,
                        mips: ENV_MIPS,
                        roughness,
                        samples: if mip == 0 { 1 } else { PREFILTER_SAMPLES },
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("prefilter"),
                    layout: &prefilter_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&equirect_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
                let view = texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("environment face"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    base_array_layer: face,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("prefilter"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&prefilter_pipeline);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.draw(0..3, 0..1);
                }
                prefilter_binds.push((params, bind, view));
            }
        }
        queue.submit(Some(encoder.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        // Keep the per-pass resources alive until the GPU is done.
        drop(prefilter_binds);
    }

    /// The key light's shadow map: the opaque batches seen from the key
    /// light, skinned by the bones buffer.
    pub fn draw_shadow(&self, encoder: &mut wgpu::CommandEncoder, batches: &[GpuBatch]) {
        if !self.enabled {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.shadow,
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
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &self.shadow_bind, &[]);
        for batch in batches.iter().filter(|batch| batch.stage == Stage::Opaque) {
            pass.set_vertex_buffer(0, batch.vertices.slice(..));
            pass.draw(0..batch.vertex_count, 0..1);
        }
    }

    /// Writes the values that change with the camera each frame.
    pub fn update(
        &self,
        queue: &wgpu::Queue,
        camera: &Camera,
        aspect: f32,
        self_shadow: bool,
        occlusion: bool,
    ) {
        if !self.enabled {
            return;
        }
        let mut values = self.values;
        values.effects = [f32::from(self_shadow), f32::from(occlusion), 0.0, 0.0];
        let eye = camera.eye();
        values.eye = [eye[0], eye[1], eye[2], 1.0];
        values.screen[0] = aspect;
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&values));
    }

    /// The vignette behind everything.
    pub fn draw_backdrop(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.enabled {
            return;
        }
        pass.set_pipeline(&self.backdrop);
        pass.set_bind_group(0, &self.backdrop_bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The floor and the key light's shadow on it.
    pub fn draw_floor(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.enabled || self.floor_vertices == 0 {
            return;
        }
        pass.set_pipeline(&self.floor);
        pass.set_bind_group(0, &self.floor_bind, &[]);
        pass.set_vertex_buffer(0, self.floor_mesh.slice(..));
        pass.draw(0..self.floor_vertices, 0..1);
    }
}
