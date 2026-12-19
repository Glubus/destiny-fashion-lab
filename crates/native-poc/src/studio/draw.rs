//! The backdrop and the floor, drawn into the frame's pass.

use super::Studio;

impl Studio {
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
