//! A decoded scene on the device: buffers, bindings and uniforms per batch.

use std::cell::Cell;

use wgpu::util::DeviceExt;

use super::uniforms::{DyeLayerUniform, MaterialUniform};
use super::{GpuBatch, GpuScene, Renderer};
use crate::item::{Batch, Scene, Stage, Vertex};
use crate::log::detail;
use crate::math::rest_frame;

/// The batch's material block: flags, iridescence and the six dye layers.
fn material_uniform(scene: &Scene, batch: &Batch, index: usize) -> MaterialUniform {
    let material = &batch.material;
    // x: sample gearstack, y: clip threshold, z: glow, w: blend
    // (the fragment shader writes the sampled alpha out).
    let flags = match batch.stage {
        Stage::Opaque => [
            f32::from(batch.alpha_clip),
            0.5,
            f32::from(!batch.alpha_clip && !material.undyed),
            0.0,
        ],
        Stage::Decal => [1.0, 0.0, 0.0, 1.0],
        Stage::Transparent => [1.0, 0.0, 1.0, 1.0],
    };
    let emissive = f32::from(batch.emissive);
    let iridescence_rows = scene.iridescence.as_ref().map_or([0; 4], |(_, rows)| *rows);
    let iridescence = f32::from(
        scene.iridescence.is_some() && !material.undyed && batch.stage != Stage::Transparent,
    );
    MaterialUniform {
        layers: material.layers.map(DyeLayerUniform::from),
        flags,
        iridescence_rows,
        options: [
            iridescence,
            f32::from(material.undyed),
            emissive,
            f32::from(batch.stage == Stage::Opaque),
        ],
        debug_id: [index as f32, 0.0, 0.0, 0.0],
    }
}

/// The corners of the vertices' bounding box.
fn bounds(vertices: &[Vertex]) -> ([f32; 3], [f32; 3]) {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for vertex in vertices {
        for axis in 0..3 {
            low[axis] = low[axis].min(vertex.position[axis]);
            high[axis] = high[axis].max(vertex.position[axis]);
        }
    }
    (low, high)
}

impl Renderer {
    /// The batch's bind group: camera, material, sampler, its textures, the
    /// studio's probe and rig, and the bones.
    fn batch_bind_group(
        &self,
        material_buffer: &wgpu::Buffer,
        textures: &[wgpu::TextureView],
    ) -> wgpu::BindGroup {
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
        let (probe, rig) = self.studio.bindings();
        entries.push(wgpu::BindGroupEntry {
            binding: 14,
            resource: wgpu::BindingResource::TextureView(probe),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 15,
            resource: rig.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 16,
            resource: self.bones_buffer.as_entire_binding(),
        });
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("batch"),
            layout: &self.layout,
            entries: &entries,
        })
    }

    pub fn upload(&mut self, scene: &Scene) -> GpuScene {
        let mut batches = Vec::with_capacity(scene.batches.len());
        let mut missing_diffuse = 0usize;
        for (index, batch) in scene.batches.iter().enumerate() {
            let material = &batch.material;
            let lookup = scene.iridescence.as_ref().map(|(image, _)| image);
            let textures = self.textures(material, lookup);
            let game = batch.game.as_ref().and_then(|effect| {
                let draw = self.game_draw(effect, &textures);
                match &draw {
                    Some(_) => detail!(
                        "game material: {} on {} triangles (program {})",
                        batch.item,
                        batch.vertices.len() / 3,
                        effect.shader
                    ),
                    None => detail!(
                        "game material: {} fell back to the gear material (program {})",
                        batch.item,
                        effect.shader
                    ),
                }
                draw
            });
            let uniform = material_uniform(scene, batch, index);
            let material_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("material"),
                        contents: bytemuck::bytes_of(&uniform),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });
            let bind_group = self.batch_bind_group(&material_buffer, &textures);
            let vertices = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("vertices"),
                    contents: bytemuck::cast_slice(&batch.vertices),
                    usage: wgpu::BufferUsages::VERTEX
                        | if batch.weapon {
                            wgpu::BufferUsages::COPY_DST
                        } else {
                            wgpu::BufferUsages::empty()
                        },
                });
            let (low, high) = bounds(&batch.vertices);
            let centre = [0, 1, 2].map(|axis| (low[axis] + high[axis]) * 0.5);
            let animations = scene.animations.as_deref();
            let animated = animations.is_some_and(|animations| {
                material
                    .dyes
                    .iter()
                    .flatten()
                    .any(|(hash, _)| animations.get(*hash).is_some())
            });
            let diffuse = material
                .diffuse
                .as_ref()
                .map(|image| format!("{}x{}", image.width, image.height));
            let diffuse_label = diffuse.clone().unwrap_or_else(|| "fallback".to_owned());
            if diffuse.is_none() {
                missing_diffuse += 1;
            }
            detail!(
                "batch {index}: {:?}, {} vertices, undyed {}, animated {}, diffuse {:?}",
                batch.stage,
                batch.vertices.len(),
                material.undyed,
                animated,
                diffuse
            );
            batches.push(GpuBatch {
                vertices,
                vertex_count: batch.vertices.len() as u32,
                bind_group,
                stage: batch.stage,
                emissive: batch.emissive,
                positions: batch.vertices.clone(),
                item: batch.item.clone(),
                geometry: batch.geometry,
                origin: batch.origin.label(),
                triangles: u32::try_from(batch.vertices.len() / 3).expect("few triangles"),
                low,
                high,
                diffuse: diffuse_label,
                undyed: material.undyed,
                centre,
                material: batch.material.clone(),
                uniform,
                animated,
                material_buffer,
                game,
                _textures: textures,
            });
        }
        detail!(
            "textures: {} uploaded for {} batches, {missing_diffuse} with the white diffuse fallback",
            self.uploads.get(),
            batches.len()
        );
        self.studio
            .prepare(&self.device, &self.queue, scene, &batches);
        let grip_rest = scene.skeleton.as_ref().and_then(|skeleton| {
            let bone = skeleton.bones.get(skeleton.index("b_r_grip")?)?;
            Some(rest_frame(bone.translation, bone.rotation))
        });
        GpuScene {
            batches,
            animations: scene.animations.clone(),
            skeleton: scene.skeleton.clone(),
            clip: scene.clip.clone(),
            pose: scene.pose.clone(),
            pose_bones: Cell::new(None),
            pose_micros: Cell::new(0.0),
            reported: Cell::new(false),
            weapon: scene.weapon.clone(),
            grip_rest,
        }
    }
}
