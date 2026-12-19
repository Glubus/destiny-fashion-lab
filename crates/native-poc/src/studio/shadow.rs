//! The key light's shadow pass.

use super::Studio;
use crate::gpu::GpuBatch;
use crate::item::Stage;

impl Studio {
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
}
