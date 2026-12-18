//! A renderer on a device: its layouts, pipelines and frame bindings.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use super::Renderer;
use super::game::GameLayout;
use super::pipeline::{pipeline, texture_entry, uniform_entry, with_fragment};
use super::shader::SHADER;
use super::uniforms::{BonesUniform, CameraUniform};
use crate::item::MAX_BONES;
use crate::ssao::Ssao;
use crate::studio::Studio;

/// The bindings of one batch: camera, material, sampler, the plates and
/// detail maps, the probe, the studio rig and the bones.
fn gear_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let sampler_entry = wgpu::BindGroupLayoutEntry {
        binding: 2,
        visibility: fragment,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    let mut entries = Vec::with_capacity(13);
    entries.push(uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT));
    entries.push(uniform_entry(1, fragment));
    entries.push(sampler_entry);
    for binding in 3..=13 {
        entries.push(texture_entry(binding, fragment));
    }
    entries.push(wgpu::BindGroupLayoutEntry {
        binding: 14,
        visibility: fragment,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::Cube,
            multisampled: false,
        },
        count: None,
    });
    entries.push(uniform_entry(15, fragment));
    entries.push(uniform_entry(16, wgpu::ShaderStages::VERTEX));
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gear"),
        entries: &entries,
    })
}

/// The frame-wide bindings: shadow map, comparison sampler, occlusion.
fn frame_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("frame"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// The game materials' frame group: the occlusion map.
fn game_frame_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    ssao: &Ssao,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("game frame"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 2,
            resource: wgpu::BindingResource::TextureView(ssao.occlusion()),
        }],
    })
}

/// The gear's frame group: shadow map, its comparison sampler, occlusion.
fn shared_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    studio: &Studio,
    ssao: &Ssao,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(studio.shadow()),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(studio.comparison()),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(ssao.occlusion()),
            },
        ],
    })
}

impl Renderer {
    #[allow(clippy::too_many_arguments, reason = "the pipeline set is flat")]
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        studio: bool,
        self_shadow: bool,
        ssao_on: bool,
        size: [u32; 2],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gear"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = gear_layout(&device);
        let shared_layout = frame_layout(&device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gear"),
            bind_group_layouts: &[Some(&layout), Some(&shared_layout)],
            immediate_size: 0,
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bones_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bones"),
            size: size_of::<BonesUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &bones_buffer,
            0,
            bytemuck::bytes_of(&BonesUniform {
                matrices: [[[0.0; 4]; 4]; MAX_BONES],
                count: [0; 4],
            }),
        );
        let opaque = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
        );
        // Decals sit on the plate they decorate: equal depth passes, and
        // blended so the plate shows through.
        let decal = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::LessEqual,
            false,
        );
        // Hologram sheets: tested, never written, blended.
        let transparent = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::CompareFunction::Less,
            false,
        );
        // The audit's id map: every batch flat in its own colour.
        let ids = with_fragment(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
            "fs_id",
        );
        let normals = with_fragment(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::REPLACE,
            wgpu::CompareFunction::Less,
            true,
            "fs_normal",
        );
        // Stage-7 glow cards: premultiplied and added, as the web's emissive
        // material (three-d's ADD ignores alpha, hence the premultiply).
        let emissive = pipeline(
            &device,
            &pipeline_layout,
            &shader,
            format,
            wgpu::BlendState::ADDITIVE,
            wgpu::CompareFunction::Less,
            false,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // The environment probe's chain reads its mips through this one.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let device_features = device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        );
        let studio = Studio::new(
            &device,
            &queue,
            format,
            studio,
            &camera_buffer,
            &bones_buffer,
        );
        let game = GameLayout::new(&device);
        let mut ssao = Ssao::new(&device, &layout, format);
        if ssao_on {
            ssao.resize(&device, &queue, size);
        }
        let game_frame_bind = game_frame_group(&device, &game.group1, &ssao);
        let shared = shared_group(&device, &shared_layout, &studio, &ssao);
        Self {
            device,
            queue,
            pipeline: opaque,
            ids,
            normals,
            decal,
            transparent,
            emissive,
            layout,
            camera_buffer,
            bones_buffer,
            sampler,
            views: RefCell::new(HashMap::new()),
            uploads: Cell::new(0),
            order: RefCell::new(Vec::new()),
            timestamps: device_features,
            game,
            game_frame: RefCell::new(game_frame_bind),
            game_constants: RefCell::new(Vec::new()),
            scratch: RefCell::new(Vec::new()),
            mounted: Cell::new(None),
            ssao,
            ssao_on,
            self_shadow,
            shared,
            shared_layout,
            studio,
        }
    }

    /// The viewport changed: the occlusion targets are the target's size, and both bindings that read them follow.
    pub fn resize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2]) {
        if self.ssao_on {
            self.ssao.resize(device, queue, size);
        }
        *self.game_frame.borrow_mut() = game_frame_group(device, &self.game.group1, &self.ssao);
        self.shared = shared_group(device, &self.shared_layout, &self.studio, &self.ssao);
    }
}
