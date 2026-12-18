//! The game's own materials: one layout, a pipeline per program, and the
//! constants each batch writes per frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::pipeline::{texture_entry, uniform_entry, vertex_layout};
use super::textures::make_view;
use super::{GpuScene, Renderer};
use crate::log::detail;
use crate::math::Camera;

/// The game material of one batch: its program's pipeline, constants and
/// textures, on the shared studio, camera and bones.
pub(super) struct GameDraw {
    pub(super) pipeline: Arc<wgpu::RenderPipeline>,
    pub(super) bind: wgpu::BindGroup,
    cb0: wgpu::Buffer,
    cb7: wgpu::Buffer,
    cb12: wgpu::Buffer,

    effect: tgx::Effect,
    table: Arc<tgx::EffectTable>,
}

/// Every game material of the scene shares one layout and its programs'
/// pipelines, built on first use.
pub(super) struct GameLayout {
    group0: wgpu::BindGroupLayout,
    pub(super) group1: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    pipelines: RefCell<HashMap<usize, Arc<wgpu::RenderPipeline>>>,
}

impl GameLayout {
    /// The bindings `game_host.glsl` and its programs declare.
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let vertex = wgpu::ShaderStages::VERTEX;
        let mut entries = vec![
            uniform_entry(0, fragment),
            uniform_entry(1, fragment),
            uniform_entry(2, fragment),
            uniform_entry(3, fragment),
            wgpu::BindGroupLayoutEntry {
                binding: 30,
                visibility: fragment,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            uniform_entry(40, fragment),
            uniform_entry(41, vertex),
            uniform_entry(42, vertex),
            uniform_entry(43, fragment),
        ];
        for binding in 10..20 {
            entries.push(texture_entry(binding, fragment));
        }
        for binding in 110..114 {
            entries.push(texture_entry(binding, fragment));
        }
        let group0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("game material"),
            entries: &entries,
        });
        // The occlusion map: group 1, as the gear's shared group binds it.
        let group1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("game frame"),
            entries: &[texture_entry(2, fragment)],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("game material"),
            bind_group_layouts: &[Some(&group0), Some(&group1)],
            immediate_size: 0,
        });
        Self {
            group0,
            group1,
            layout,
            pipelines: RefCell::new(HashMap::new()),
        }
    }

    /// The pipeline of the table's program `index`: the game's own pixel
    /// shader (translated here) over the gear's vertex stage.
    fn pipeline(
        &self,
        device: &wgpu::Device,
        index: usize,
        table: &tgx::EffectTable,
        format: wgpu::TextureFormat,
    ) -> Result<Arc<wgpu::RenderPipeline>, String> {
        if let Some(pipeline) = self.pipelines.borrow().get(&index) {
            return Ok(pipeline.clone());
        }
        let wgsl = crate::game::translate(table, index)?;
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("game vs"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../bones.wgsl"),
                    "\n",
                    include_str!("../shaders/game_vs.wgsl")
                )
                .into(),
            ),
        });
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("game ps"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("game"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &vertex,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout())],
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
                module: &fragment,
                entry_point: Some("main"),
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
        let pipeline = Arc::new(pipeline);
        self.pipelines.borrow_mut().insert(index, pipeline.clone());
        Ok(pipeline)
    }
}

impl Renderer {
    /// The game material of a batch: its program's pipeline (compiled on
    /// first use), its constant buffers, and the plates, detail and own
    /// textures the program reads.
    pub(super) fn game_draw(
        &self,
        effect: &crate::item::GameEffect,
        textures: &[wgpu::TextureView],
    ) -> Option<GameDraw> {
        let pipeline = match self.game.pipeline(
            &self.device,
            effect.shader,
            &effect.table,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ) {
            Ok(pipeline) => pipeline,
            Err(error) => {
                detail!("game material: {error}");
                return None;
            }
        };
        let uniform = |label: &str, size: u64| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // The game's constant buffers: 35 rows of material constants, 63 of
        // dyes, 14 of view and 2 of frame, each sized with room to spare.
        let cb0 = uniform("game cb0", 64 * 16);
        let cb7 = uniform("game cb7", 64 * 16);
        let cb12 = uniform("game cb12", 64 * 16);
        let cb13 = uniform("game cb13", 64 * 16);
        let flags = uniform("game flags", 16);
        self.queue.write_buffer(
            &flags,
            0,
            bytemuck::cast_slice(&[[effect.srgb as f32, 0.0, 0.0, 0.0]]),
        );
        // The frame constants: the game's exposure of emission (row 1).
        let mut frame = [[0.0f32; 4]; 2];
        frame[1] = [4.0, 0.0, 0.0, 1.0];
        self.queue
            .write_buffer(&cb13, 0, bytemuck::cast_slice(&frame));
        let black = make_view(
            &self.device,
            &self.queue,
            "game black",
            1,
            1,
            &[0, 0, 0, 255],
            false,
        );
        let mut own: Vec<wgpu::TextureView> = Vec::new();
        for register in [10u8, 11, 12, 13] {
            let found = effect.textures.iter().find(|(known, _)| *known == register);
            own.push(found.map_or_else(
                || black.clone(),
                |(_, image)| self.view("game own", Some(image), [0, 0, 0, 255], true),
            ));
        }
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cb0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: cb7.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cb12.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cb13.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 30,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 40,
                resource: self.studio.uniform().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 41,
                resource: self.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 42,
                resource: self.bones_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 43,
                resource: flags.as_entire_binding(),
            },
        ];
        for (index, texture) in textures.iter().take(10).enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 10 + u32::try_from(index).expect("few plates"),
                resource: wgpu::BindingResource::TextureView(texture),
            });
        }
        for (index, texture) in own.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 110 + u32::try_from(index).expect("few textures"),
                resource: wgpu::BindingResource::TextureView(texture),
            });
        }
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("game material"),
            layout: &self.game.group0,
            entries: &entries,
        });
        Some(GameDraw {
            pipeline,
            bind,
            cb0,
            cb7,
            cb12,
            effect: effect.effect.clone(),
            table: effect.table.clone(),
        })
    }
}

impl Renderer {
    /// The game constants of every game batch at `time`: the effect's own
    /// (cb0), the dyes' (cb7) and the view's (cb12); the frame's exposure
    /// rides the studio's uniform.
    pub(super) fn write_game_constants(&self, scene: &GpuScene, time: f32, camera: &Camera) {
        if !scene.batches.iter().any(|batch| batch.game.is_some()) {
            return;
        }
        let eye = camera.eye();
        let mut view = [[0.0f32; 4]; 14];
        // Bungie's axes (Z up) of the viewer's camera, as `viewer::game`.
        view[7] = [eye[2], eye[0], eye[1], 1.0];
        let mut constants = self.game_constants.borrow_mut();
        for batch in &scene.batches {
            let Some(game) = &batch.game else {
                continue;
            };
            game.effect.constants(time, |_| false, &mut constants);
            self.queue
                .write_buffer(&game.cb0, 0, bytemuck::cast_slice(&constants));
            let mut properties = batch.material.dyes.clone().map(|dye| {
                dye.map(|(hash, mut properties)| {
                    if let Some(program) = scene
                        .animations
                        .as_deref()
                        .and_then(|animations| animations.get(hash))
                    {
                        program.run(time, &mut properties);
                    }
                    (hash, properties)
                })
            });
            let dyes = tgx::dye_constants(std::array::from_fn(|channel| {
                let (hash, properties) = properties[channel].as_ref()?;
                Some((properties, game.table.detail_normal_remap(*hash)))
            }));
            properties = [None, None, None];
            self.queue
                .write_buffer(&game.cb7, 0, bytemuck::cast_slice(&dyes));
            self.queue
                .write_buffer(&game.cb12, 0, bytemuck::cast_slice(&view));
        }
    }
}
