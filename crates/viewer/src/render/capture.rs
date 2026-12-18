//! Offscreen drawing: targets, the silhouette measuring the guardian, and
//! the snapshot averaging.

use three_d::{
    Context, Cull, DepthTest, DepthTexture2D, EffectMaterialId, Interpolation, Light, Material,
    MaterialType, Program, RenderStates, RenderTarget, Texture2D, Viewer, Wrapping, WriteMask,
};

/// Snapshots are drawn this many times larger on each axis, then averaged
/// down: the offscreen target has no multisampling, the canvas does.
pub(super) const SNAPSHOT_SUPERSAMPLING: u32 = 2;

/// An RGBA8 colour target with a 32-bit float depth target, both renderable
/// on WebGL2.
pub(super) struct Offscreen {
    color: Texture2D,
    depth: DepthTexture2D,
}

impl Offscreen {
    pub(super) fn new(context: &Context, width: u32, height: u32) -> Self {
        Self {
            color: Texture2D::new_empty::<[u8; 4]>(
                context,
                width,
                height,
                Interpolation::Nearest,
                Interpolation::Nearest,
                None,
                Wrapping::ClampToEdge,
                Wrapping::ClampToEdge,
            ),
            depth: DepthTexture2D::new::<f32>(
                context,
                width,
                height,
                Wrapping::ClampToEdge,
                Wrapping::ClampToEdge,
            ),
        }
    }

    pub(super) fn target(&self) -> RenderTarget<'_> {
        RenderTarget::new(
            self.color.as_color_target(None),
            self.depth.as_depth_target(),
        )
    }
}

/// Custom id for the silhouette pass that measures the guardian.
const SILHOUETTE_ID: u16 = 0x0130;

/// Writes white where a part is, for measuring what the camera shows.
pub(super) struct Silhouette;

impl Material for Silhouette {
    fn fragment_shader_source(&self, _lights: &[&dyn Light]) -> String {
        "layout (location = 0) out vec4 outColor;\nvoid main() { outColor = vec4(1.0); }".to_owned()
    }

    fn id(&self) -> EffectMaterialId {
        EffectMaterialId(SILHOUETTE_ID)
    }

    fn use_uniforms(&self, _program: &Program, _viewer: &dyn Viewer, _lights: &[&dyn Light]) {}

    fn render_states(&self) -> RenderStates {
        RenderStates {
            depth_test: DepthTest::Less,
            write_mask: WriteMask::COLOR,
            cull: Cull::None,
            ..Default::default()
        }
    }

    fn material_type(&self) -> MaterialType {
        MaterialType::Opaque
    }
}

/// The bounds of the lit pixels of a `width` × `height` silhouette (rows
/// top-first), as fractions of its size (x, y, width, height); `None` when
/// nothing is lit.
pub(super) fn mask_bounds(pixels: &[[u8; 4]], width: u32, height: u32) -> Option<[f32; 4]> {
    let mut frame: Option<(u32, u32, u32, u32)> = None;
    for (index, pixel) in pixels.iter().enumerate() {
        if pixel[0] <= 127 {
            continue;
        }
        let Ok(index) = u32::try_from(index) else {
            continue;
        };
        let x = index % width;
        let y = index / width;
        frame = Some(match frame {
            None => (x, y, x, y),
            Some((left, top, right, bottom)) => {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }
        });
    }
    let (left, top, right, bottom) = frame?;
    #[expect(clippy::cast_precision_loss, reason = "a small mask")]
    let [left, top, right, bottom] = [left as f32, top as f32, right as f32, bottom as f32];
    #[expect(clippy::cast_precision_loss, reason = "a small mask")]
    let (width, height) = (width as f32, height as f32);
    Some([
        left / width,
        top / height,
        (right - left + 1.0) / width,
        (bottom - top + 1.0) / height,
    ])
}

/// `big`, drawn [`SNAPSHOT_SUPERSAMPLING`] times larger than `width` ×
/// `height`, averaged down to opaque RGBA8 bytes.
pub(super) fn average_down(big: &[[u8; 4]], width: u32, height: u32) -> Vec<u8> {
    const K: u32 = SNAPSHOT_SUPERSAMPLING;
    let (width, height) = (width as usize, height as usize);
    let k = K as usize;
    let row = width * k;
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0_u32; 3];
            for dy in 0..k {
                for dx in 0..k {
                    let pixel = big[(y * k + dy) * row + x * k + dx];
                    for (total, channel) in sum.iter_mut().zip(pixel) {
                        *total += u32::from(channel);
                    }
                }
            }
            let samples = K * K;
            #[expect(clippy::cast_possible_truncation, reason = "an average of bytes")]
            out.extend(sum.map(|total| (total / samples) as u8));
            out.push(u8::MAX);
        }
    }
    out
}
