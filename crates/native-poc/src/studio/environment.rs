//! The equirect probe and its GGX prefilter chain.

use wgpu::util::DeviceExt;

use super::{ENV_MIPS, EQUIRECT, EnvParams, PREFILTER_SAMPLES, SHADER_ENV, Studio};

impl Studio {
    /// The equirect probe and its GGX prefilter chain, on the GPU.
    pub(super) fn environment(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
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
}
