//! Building the probe chain, the shadow map and the floor for a scene.

use std::time::Instant;

use super::{FLOOR_RADIUS, Studio, disc};
use crate::gpu::GpuBatch;
use crate::item::Scene;
use crate::log::detail;
use crate::math;

impl Studio {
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
}
