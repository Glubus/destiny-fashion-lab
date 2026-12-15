//! The wgpu renderer: one PBR gear pipeline with the full D2 material state
//! (plates, dye layers, detail textures) bound per batch, depth-tested
//! triangles drawn straight from the decoded TGX parts.

use std::error::Error;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::item::{Material, Scene, Vertex};
use crate::math::Camera;
use viewer::Image;

const SHADER: &str = include_str!("scene.wgsl");

const WHITE: [u8; 4] = [235, 235, 235, 255];
const FLAT_NORMAL: [u8; 4] = [128, 128, 255, 255];
const GRAY: [u8; 4] = [128, 128, 128, 255];
const NO_DYE_SLOT: [u8; 4] = [0, 0, 0, 0];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DyeLayerUniform {
    color: [f32; 4],
    emissive: [f32; 4],
    params: [f32; 4],
    advanced: [f32; 4],
    detail_diffuse: [f32; 4],
    detail_normal: [f32; 4],
    wear_remap: [f32; 4],
    worn_color: [f32; 4],
    worn_params: [f32; 4],
    roughness_remap: [f32; 4],
    worn_roughness_remap: [f32; 4],
}

impl From<tgx::DyeLayer> for DyeLayerUniform {
    fn from(layer: tgx::DyeLayer) -> Self {
        let vec3 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        Self {
            color: vec3(layer.color),
            emissive: vec3(layer.emissive_color),
            params: layer.params,
            advanced: layer.advanced_params,
            detail_diffuse: layer.detail_diffuse_transform,
            detail_normal: layer.detail_normal_transform,
            wear_remap: layer.wear_remap,
            worn_color: vec3(layer.worn_color),
            worn_params: layer.worn_params,
            roughness_remap: layer.roughness_remap,
            worn_roughness_remap: layer.worn_roughness_remap,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialUniform {
    layers: [DyeLayerUniform; 6],
    flags: [f32; 4],
}

pub struct GpuBatch {
    vertices: wgpu::Buffer,
    vertex_count: u32,
    bind_group: wgpu::BindGroup,
    _material: wgpu::Buffer,
    _textures: Vec<wgpu::TextureView>,
}

pub struct GpuScene {
    batches: Vec<GpuBatch>,
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    camera_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
}

fn make_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn view_for(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    image: Option<&Rc<Image>>,
    fallback: [u8; 4],
    srgb: bool,
) -> wgpu::TextureView {
    match image {
        Some(image)
            if image.width > 0
                && image.height > 0
                && image.rgba.len() == image.width as usize * image.height as usize * 4 =>
        {
            make_view(
                device,
                queue,
                label,
                image.width,
                image.height,
                &image.rgba,
                srgb,
            )
        }
        _ => make_view(device, queue, label, 1, 1, &fallback, srgb),
    }
}

fn depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

pub fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    depth_view(device, width, height)
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gear"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform_entry =
            |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            };
        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let mut entries = Vec::with_capacity(13);
        entries.push(uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT));
        entries.push(uniform_entry(1, wgpu::ShaderStages::FRAGMENT));
        entries.push(sampler_entry);
        for binding in 3..=12 {
            entries.push(texture_entry(binding));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gear"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gear"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        const ATTRIBUTES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x4,
            3 => Float32x2,
            4 => Float32x2,
            5 => Float32,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gear"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device,
            queue,
            pipeline,
            layout,
            camera_buffer,
            sampler,
        }
    }

    fn textures(&self, material: &Material) -> Vec<wgpu::TextureView> {
        let device = &self.device;
        let queue = &self.queue;
        vec![
            view_for(
                device,
                queue,
                "diffuse",
                material.diffuse.as_ref(),
                WHITE,
                true,
            ),
            view_for(
                device,
                queue,
                "normal",
                material.normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            view_for(
                device,
                queue,
                "gearstack",
                material.gearstack.as_ref(),
                GRAY,
                false,
            ),
            view_for(
                device,
                queue,
                "dyeslot",
                material.dyeslot.as_ref(),
                NO_DYE_SLOT,
                false,
            ),
            view_for(
                device,
                queue,
                "armor diffuse",
                material.details[0].diffuse.as_ref(),
                WHITE,
                true,
            ),
            view_for(
                device,
                queue,
                "armor normal",
                material.details[0].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            view_for(
                device,
                queue,
                "cloth diffuse",
                material.details[1].diffuse.as_ref(),
                WHITE,
                true,
            ),
            view_for(
                device,
                queue,
                "cloth normal",
                material.details[1].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
            view_for(
                device,
                queue,
                "suit diffuse",
                material.details[2].diffuse.as_ref(),
                WHITE,
                true,
            ),
            view_for(
                device,
                queue,
                "suit normal",
                material.details[2].normal.as_ref(),
                FLAT_NORMAL,
                false,
            ),
        ]
    }

    pub fn upload(&self, scene: &Scene) -> GpuScene {
        let mut batches = Vec::with_capacity(scene.batches.len());
        for (index, batch) in scene.batches.iter().enumerate() {
            let material = &batch.material;
            let textures = self.textures(material);
            let uniform = MaterialUniform {
                layers: material.layers.map(DyeLayerUniform::from),
                flags: [
                    f32::from(batch.alpha_clip),
                    0.5,
                    f32::from(!batch.alpha_clip),
                    0.0,
                ],
            };
            let material_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("material"),
                        contents: bytemuck::bytes_of(&uniform),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: material_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ];
            entries.extend(
                textures
                    .iter()
                    .enumerate()
                    .map(|(i, view)| wgpu::BindGroupEntry {
                        binding: 3 + u32::try_from(i).expect("few textures"),
                        resource: wgpu::BindingResource::TextureView(view),
                    }),
            );
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("batch"),
                layout: &self.layout,
                entries: &entries,
            });
            let vertices = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("vertices"),
                    contents: bytemuck::cast_slice(&batch.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            eprintln!("batch {index}: {} vertices", batch.vertices.len());
            batches.push(GpuBatch {
                vertices,
                vertex_count: batch.vertices.len() as u32,
                bind_group,
                _material: material_buffer,
                _textures: textures,
            });
        }
        GpuScene { batches }
    }

    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
    ) {
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        let eye = camera.eye();
        let uniform = CameraUniform {
            view_proj: camera.view_proj(aspect),
            eye: [eye[0], eye[1], eye[2], 1.0],
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.045,
                        g: 0.05,
                        b: 0.06,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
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
        pass.set_pipeline(&self.pipeline);
        for batch in &scene.batches {
            pass.set_bind_group(0, &batch.bind_group, &[]);
            pass.set_vertex_buffer(0, batch.vertices.slice(..));
            pass.draw(0..batch.vertex_count, 0..1);
        }
    }
}

/// Headless render: no window or surface, one frame into a PNG.
pub fn snapshot(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("native-poc-snapshot"),
        ..Default::default()
    }))?;
    eprintln!("adapter: {:?}", adapter.get_info());
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let renderer = Renderer::new(device, queue, format);
    let gpu_scene = renderer.upload(scene);
    let depth = depth_view(&renderer.device, width, height);

    let color = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snapshot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("snapshot"),
        });
    renderer.render(
        &mut encoder,
        &color_view,
        &depth,
        [width, height],
        &gpu_scene,
        camera,
    );

    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let output = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot readback"),
        size: u64::from(padded * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &output,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit(Some(encoder.finish()));

    let (tx, rx) = std::sync::mpsc::channel();
    output
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    renderer.device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let data = output.slice(..).get_mapped_range()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    output.unmap();
    let image = image::RgbaImage::from_raw(width, height, pixels).ok_or("bad snapshot size")?;
    image.save(path)?;
    eprintln!("snapshot written to {path}");
    Ok(())
}
