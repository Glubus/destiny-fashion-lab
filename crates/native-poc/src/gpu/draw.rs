//! One frame: the scene's passes, the weapon's mount and the flat maps.

use super::uniforms::{BonesUniform, CameraUniform};
use super::{GpuBatch, GpuScene, Map, Renderer};
use crate::item::{MAX_BONES, Stage};
use crate::log::detail;
use crate::math::{Camera, normalize, transform_direction, transform_point};

impl Renderer {
    #[expect(
        clippy::too_many_arguments,
        reason = "a frame's knobs, as the renderer takes them"
    )]
    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
        only: Option<usize>,
        queries: Option<&wgpu::QuerySet>,
    ) {
        self.render_with(
            encoder,
            target,
            depth,
            size,
            scene,
            camera,
            time,
            only,
            queries,
            Map::Off,
        );
    }

    /// Poses the weapon: its base vertices through the grip's world frame,
    /// rewritten in place, so the shadow, occlusion and gear passes all
    /// read the same buffers.
    fn mount_weapon(&self, scene: &GpuScene, grip: &[[f32; 4]; 4]) {
        let mut scratch = self.scratch.borrow_mut();
        for &index in &scene.weapon {
            let Some(batch) = scene.batches.get(index) else {
                continue;
            };
            scratch.clear();
            scratch.extend(batch.positions.iter().map(|vertex| {
                let mut posed = *vertex;
                posed.position = transform_point(grip, vertex.position);
                posed.normal = normalize(transform_direction(grip, vertex.normal));
                let tangent = transform_direction(
                    grip,
                    [vertex.tangent[0], vertex.tangent[1], vertex.tangent[2]],
                );
                posed.tangent = [tangent[0], tangent[1], tangent[2], vertex.tangent[3]];
                posed
            }));
            self.queue
                .write_buffer(&batch.vertices, 0, bytemuck::cast_slice(&scratch));
        }
    }

    /// The weapon's posed bbox and the grip it rides, for the mount check.
    fn report_weapon(&self, scene: &GpuScene, grip: &[[f32; 4]; 4]) {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut nearest = f32::INFINITY;
        let origin = [grip[3][0], grip[3][1], grip[3][2]];
        for &index in &scene.weapon {
            for vertex in &scene.batches[index].positions {
                let point = transform_point(grip, vertex.position);
                for axis in 0..3 {
                    low[axis] = low[axis].min(point[axis]);
                    high[axis] = high[axis].max(point[axis]);
                }
                let offset = [0, 1, 2].map(|axis| (point[axis] - origin[axis]).powi(2));
                nearest = nearest.min(offset[0] + offset[1] + offset[2]);
            }
        }
        detail!(
            "weapon: grip origin {origin:?}, bbox {low:?}..{high:?}, nearest vertex {:.4} m from the bone",
            nearest.sqrt()
        );
    }

    /// The camera's matrices for a target of `aspect`.
    fn write_camera(&self, camera: &Camera, aspect: f32) {
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(camera, aspect)),
        );
    }

    /// The frame as a flat diagnostic map: ids or normals, no studio.
    #[allow(clippy::too_many_arguments)]
    fn draw_map(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
        map: Map,
    ) {
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        self.write_camera(camera, aspect);
        // The pose, so the id map matches what is on screen.
        if let Some(bones) = scene.uniforms(time) {
            self.queue
                .write_buffer(&self.bones_buffer, 0, bytemuck::bytes_of(&bones));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("id map"),
            multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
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
        });
        pass.set_pipeline(if map == Map::Ids {
            &self.ids
        } else {
            &self.normals
        });
        pass.set_bind_group(1, &self.shared, &[]);
        for batch in &scene.batches {
            pass.set_bind_group(0, &batch.bind_group, &[]);
            pass.set_vertex_buffer(0, batch.vertices.slice(..));
            pass.draw(0..batch.vertex_count, 0..1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_with(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        scene: &GpuScene,
        camera: &Camera,
        time: f32,
        only: Option<usize>,
        queries: Option<&wgpu::QuerySet>,
        map: Map,
    ) {
        if map != Map::Off {
            self.draw_map(encoder, target, depth, size, scene, camera, time, map);
            return;
        }
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        let eye = camera.eye();
        self.write_camera(camera, aspect);
        self.studio
            .update(&self.queue, camera, aspect, self.self_shadow, self.ssao_on);
        if !scene.weapon.is_empty()
            && let Some(grip) = scene.grip(time)
        {
            if self.mounted.get() != Some(grip) {
                self.mounted.set(Some(grip));
                self.mount_weapon(scene, &grip);
                self.report_weapon(scene, &grip);
            }
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 0);
        }
        if self.ssao_on {
            self.ssao.write(&self.queue, camera, aspect);
            self.ssao.draw_depth(encoder, &scene.batches);
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 1);
        }
        if self.ssao_on {
            self.ssao.draw(encoder);
        }
        if let Some(queries) = queries {
            encoder.write_timestamp(queries, 2);
        }
        // The bones: the clip's locals at this time, or the static pose's
        // matrices (walked once). Uploading 72 matrices is all a frame costs
        // on the CPU.
        if let Some(uniform) = scene.uniforms(time) {
            let started = std::time::Instant::now();
            report_pose(scene, &uniform, time);
            self.queue
                .write_buffer(&self.bones_buffer, 0, bytemuck::bytes_of(&uniform));
            scene.pose_micros.set(started.elapsed().as_secs_f32() * 1e6);
            // The key light's shadow follows the pose: redraw its map first,
            // in its own encoder so the main pass stays one submission.
            let mut shadow = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("shadow"),
                });
            self.studio.draw_shadow(&mut shadow, &scene.batches);
            self.queue.submit(Some(shadow.finish()));
        }
        self.write_game_constants(scene, time, camera);
        // The animated dyes' programs rewrite the layers at this time; the
        // batches whose dyes never move keep the frozen frame.
        if let Some(animations) = &scene.animations {
            for batch in scene.batches.iter().filter(|batch| batch.animated) {
                let mut uniform = batch.uniform;
                uniform.layers = batch
                    .material
                    .layers_at(Some(animations), time)
                    .map(Into::into);
                self.queue
                    .write_buffer(&batch.material_buffer, 0, bytemuck::bytes_of(&uniform));
            }
        }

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
        // The vignette first: everything else draws over it.
        if only.is_none() {
            self.studio.draw_backdrop(&mut pass);
        }
        // Opaque queue: plates and cut-out parts, depth written.
        pass.set_bind_group(1, &self.shared, &[]);
        pass.set_pipeline(&self.pipeline);
        for (index, batch) in scene.batches.iter().enumerate() {
            if batch.stage != Stage::Opaque || only.is_some_and(|only| only != index) {
                continue;
            }
            match &batch.game {
                Some(game) => {
                    pass.set_pipeline(&game.pipeline);
                    pass.set_bind_group(0, &game.bind, &[]);
                    pass.set_bind_group(1, &*self.game_frame.borrow(), &[]);
                    pass.set_vertex_buffer(0, batch.vertices.slice(..));
                    pass.draw(0..batch.vertex_count, 0..1);
                    // The next batch is drawn by the gear pipeline again.
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(1, &self.shared, &[]);
                }
                None => draw(&mut pass, batch),
            }
        }
        // Decals over the plate they decorate: equal depth, no write.
        pass.set_pipeline(&self.decal);
        for (index, batch) in scene.batches.iter().enumerate() {
            if batch.stage != Stage::Decal || only.is_some_and(|only| only != index) {
                continue;
            }
            draw(&mut pass, batch);
        }
        // The floor catches the key light's shadow; glows draw over it.
        if only.is_none() {
            self.studio.draw_floor(&mut pass);
        }
        // Hologram sheets and glow cards, farthest batch first so overlaps
        // layer the way they would without depth writes.
        pass.set_pipeline(&self.transparent);
        let mut order = self.order.borrow_mut();
        order.clear();
        order.extend(
            scene
                .batches
                .iter()
                .enumerate()
                .filter(|(_, batch)| match batch.stage {
                    Stage::Transparent => true,
                    Stage::Decal | Stage::Opaque => false,
                })
                .map(|(index, _)| index as u32),
        );
        let distance = |batch: &GpuBatch| {
            let centre = batch.centre;
            (centre[0] - eye[0]).powi(2)
                + (centre[1] - eye[1]).powi(2)
                + (centre[2] - eye[2]).powi(2)
        };
        order.sort_by(|&near, &far| {
            distance(&scene.batches[far as usize])
                .total_cmp(&distance(&scene.batches[near as usize]))
        });
        for &index in order.iter() {
            if only.is_some_and(|only| only != index as usize) {
                continue;
            }
            let batch = &scene.batches[index as usize];
            pass.set_pipeline(if batch.emissive {
                &self.emissive
            } else {
                &self.transparent
            });
            draw(&mut pass, batch);
        }
    }
}

fn draw(pass: &mut wgpu::RenderPass<'_>, batch: &GpuBatch) {
    pass.set_bind_group(0, &batch.bind_group, &[]);
    pass.set_vertex_buffer(0, batch.vertices.slice(..));
    pass.draw(0..batch.vertex_count, 0..1);
}

/// Once: what the pose costs on the CPU and what it covers, so a broken
/// skin (an exploded vertex, a zero weight) is visible.
fn report_pose(scene: &GpuScene, uniform: &BonesUniform, time: f32) {
    if !scene.reported.get()
        && let (Some(skeleton), Some(clip)) = (&scene.skeleton, &scene.clip)
    {
        scene.reported.set(true);
        let started = std::time::Instant::now();
        for _ in 0..20 {
            let locals = clip.at(time);
            let rig = viewer::Rig::animated(skeleton, &locals);
            std::hint::black_box(rig.matrices());
        }
        let mut bind_low = [f32::INFINITY; 3];
        let mut bind_high = [f32::NEG_INFINITY; 3];
        let mut posed_low = [f32::INFINITY; 3];
        let mut posed_high = [f32::NEG_INFINITY; 3];
        for batch in &scene.batches {
            for vertex in &batch.positions {
                let skin = &uniform.matrices;
                let mut skinned = [0.0f32; 3];
                let mut total = 0.0f32;
                for i in 0..4 {
                    let weight = vertex.weights[i];
                    if weight <= 0.0 {
                        continue;
                    }
                    total += weight;
                    let bone = usize::from(vertex.bones[i].min(MAX_BONES as u16 - 1));
                    let matrix = skin[bone];
                    for axis in 0..3 {
                        skinned[axis] += weight
                            * (matrix[0][axis] * vertex.position[0]
                                + matrix[1][axis] * vertex.position[1]
                                + matrix[2][axis] * vertex.position[2]
                                + matrix[3][axis]);
                    }
                }
                let point = if total > 0.0 {
                    skinned
                } else {
                    vertex.position
                };
                for axis in 0..3 {
                    bind_low[axis] = bind_low[axis].min(vertex.position[axis]);
                    bind_high[axis] = bind_high[axis].max(vertex.position[axis]);
                    posed_low[axis] = posed_low[axis].min(point[axis]);
                    posed_high[axis] = posed_high[axis].max(point[axis]);
                }
            }
        }
        detail!(
            "pose: {:.1} µs cpu (20 runs {:.1} µs), bind {bind_low:?}..{bind_high:?}, posed {posed_low:?}..{posed_high:?}",
            started.elapsed().as_secs_f32() * 1e6 / 20.0,
            started.elapsed().as_secs_f32() * 1e6,
        );
    }
}
