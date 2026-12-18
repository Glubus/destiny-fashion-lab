//! Screen-space ambient occlusion: darkens creases, gaps between plates
//! and the floor around the feet. Computed from a depth pre-pass before the
//! main pass, which keeps drawing to the screen (and its antialiasing); the
//! materials read the result at their pixel. Not in the original.

use std::{cell::RefCell, rc::Rc};

use crate::Quality;
use crate::render::ViewShift;
use three_d::{
    ClearState, ColorTexture, Context, Cull, DepthTest, DepthTexture, DepthTexture2D, Effect,
    EffectMaterialId, Geometry, Interpolation, Light, Material, MaterialType, Program,
    RenderStates, Texture2D, Viewer, Wrapping, WriteMask, vec2,
};

/// Custom ids, next to the gear and studio materials'.
const DEPTH_ID: u16 = 0x0120;
const OCCLUSION_ID: u16 = 0x0121;
const BLUR_ID: u16 = 0x0122;
/// Sampling radius around each pixel, in meters.
const RADIUS: f32 = 0.2;

/// The blurred occlusion (1 = open, 0 = fully occluded), shared with the
/// materials that apply it; replaced when the viewport size changes.
pub type SharedOcclusion = Rc<RefCell<Texture2D>>;

/// Binds the occlusion for a material that applies it.
pub fn use_occlusion(program: &Program, occlusion: &SharedOcclusion) {
    if program.requires_uniform("ssaoMap") {
        let texture = occlusion.borrow();
        program.use_texture("ssaoMap", &texture);
        #[expect(clippy::cast_precision_loss, reason = "viewport sizes are small")]
        program.use_uniform(
            "ssaoResolution",
            vec2(texture.width() as f32, texture.height() as f32),
        );
    }
}

pub struct Ssao {
    context: Context,
    /// Samples around each pixel.
    samples: i32,
    size: (u32, u32),
    depth: DepthTexture2D,
    raw: Texture2D,
    blurred: SharedOcclusion,
}

impl Ssao {
    #[must_use]
    pub fn new(context: &Context, quality: Quality) -> Self {
        Self {
            context: context.clone(),
            samples: quality.occlusion_samples(),
            size: (1, 1),
            depth: depth_texture(context, 1, 1),
            raw: occlusion_texture(context, 1, 1),
            // Open everywhere until the first frame.
            blurred: Rc::new(RefCell::new(Texture2D::new(
                context,
                &three_d::CpuTexture {
                    data: three_d::TextureData::RU8(vec![255]),
                    width: 1,
                    height: 1,
                    ..Default::default()
                },
            ))),
        }
    }

    #[must_use]
    pub fn occlusion(&self) -> &SharedOcclusion {
        &self.blurred
    }

    /// Recomputes the occlusion for `viewer`, seeing `occluders`; `view`
    /// is the projection shift the canvas shows.
    pub fn update<'a>(
        &mut self,
        viewer: &dyn Viewer,
        field_of_view_radians: f32,
        view: ViewShift,
        occluders: impl IntoIterator<Item = &'a dyn Geometry>,
    ) {
        let viewport = viewer.viewport();
        let size = (viewport.width.max(1), viewport.height.max(1));
        if size != self.size {
            self.size = size;
            self.depth = depth_texture(&self.context, size.0, size.1);
            self.raw = occlusion_texture(&self.context, size.0, size.1);
            *self.blurred.borrow_mut() = occlusion_texture(&self.context, size.0, size.1);
        }

        self.depth
            .as_depth_target()
            .clear(ClearState::depth(1.0))
            .render_with_material(&DepthOnly, viewer, occluders, &[]);
        self.raw.as_color_target(None).apply_screen_effect(
            &Occlusion {
                tan_half_fov: (field_of_view_radians / 2.0).tan(),
                samples: self.samples,
                view,
            },
            viewer,
            &[],
            None,
            Some(DepthTexture::Single(&self.depth)),
        );
        let blurred = self.blurred.borrow();
        blurred.as_color_target(None).apply_screen_effect(
            &Blur,
            viewer,
            &[],
            Some(ColorTexture::Single(&self.raw)),
            None,
        );
    }
}

fn depth_texture(context: &Context, width: u32, height: u32) -> DepthTexture2D {
    DepthTexture2D::new::<f32>(
        context,
        width,
        height,
        Wrapping::ClampToEdge,
        Wrapping::ClampToEdge,
    )
}

fn occlusion_texture(context: &Context, width: u32, height: u32) -> Texture2D {
    Texture2D::new_empty::<u8>(
        context,
        width,
        height,
        Interpolation::Linear,
        Interpolation::Linear,
        None,
        Wrapping::ClampToEdge,
        Wrapping::ClampToEdge,
    )
}

/// Writes depth only.
struct DepthOnly;

impl Material for DepthOnly {
    fn fragment_shader_source(&self, _lights: &[&dyn Light]) -> String {
        "void main() {}".to_owned()
    }

    fn id(&self) -> EffectMaterialId {
        EffectMaterialId(DEPTH_ID)
    }

    fn use_uniforms(&self, _program: &Program, _viewer: &dyn Viewer, _lights: &[&dyn Light]) {}

    fn render_states(&self) -> RenderStates {
        RenderStates {
            write_mask: WriteMask::DEPTH,
            cull: Cull::None,
            ..Default::default()
        }
    }

    fn material_type(&self) -> MaterialType {
        MaterialType::Opaque
    }
}

/// Hemisphere sampling around each pixel's position, rebuilt from depth.
struct Occlusion {
    tan_half_fov: f32,
    samples: i32,
    /// The projection shift the depth texture was drawn with.
    view: ViewShift,
}

impl Effect for Occlusion {
    fn fragment_shader_source(
        &self,
        _lights: &[&dyn Light],
        _color_texture: Option<ColorTexture>,
        depth_texture: Option<DepthTexture>,
    ) -> String {
        let depth = depth_texture.expect("occlusion reads depth");
        format!(
            "{}\n{}",
            depth.fragment_shader_source(),
            include_str!("../../shaders/ssao.frag")
        )
    }

    fn id(
        &self,
        _color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) -> EffectMaterialId {
        EffectMaterialId(OCCLUSION_ID)
    }

    fn use_uniforms(
        &self,
        program: &Program,
        viewer: &dyn Viewer,
        _lights: &[&dyn Light],
        _color_texture: Option<ColorTexture>,
        depth_texture: Option<DepthTexture>,
    ) {
        let depth = depth_texture.expect("occlusion reads depth");
        depth.use_uniforms(program);
        let viewport = viewer.viewport();
        #[expect(clippy::cast_precision_loss, reason = "viewport sizes are small")]
        let resolution = vec2(viewport.width as f32, viewport.height as f32);
        program.use_uniform("resolution", resolution);
        program.use_uniform("aspect", resolution.x / resolution.y);
        program.use_uniform("tanHalfFov", self.tan_half_fov);
        program.use_uniform("zNear", viewer.z_near());
        program.use_uniform("zFar", viewer.z_far());
        program.use_uniform("radius", RADIUS);
        program.use_uniform("samples", self.samples);
        program.use_uniform("viewOffset", vec2(self.view.offset[0], self.view.offset[1]));
        program.use_uniform("viewScale", self.view.scale);
    }

    fn render_states(&self) -> RenderStates {
        screen_pass()
    }
}

/// Box blur that hides the per-pixel sampling noise.
struct Blur;

impl Effect for Blur {
    fn fragment_shader_source(
        &self,
        _lights: &[&dyn Light],
        color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) -> String {
        let color = color_texture.expect("blur reads the raw occlusion");
        format!(
            "{}\n{}",
            color.fragment_shader_source(),
            include_str!("../../shaders/ssao_blur.frag")
        )
    }

    fn id(
        &self,
        _color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) -> EffectMaterialId {
        EffectMaterialId(BLUR_ID)
    }

    fn use_uniforms(
        &self,
        program: &Program,
        _viewer: &dyn Viewer,
        _lights: &[&dyn Light],
        color_texture: Option<ColorTexture>,
        _depth_texture: Option<DepthTexture>,
    ) {
        let color = color_texture.expect("blur reads the raw occlusion");
        color.use_uniforms(program);
        #[expect(clippy::cast_precision_loss, reason = "texture sizes are small")]
        program.use_uniform(
            "resolution",
            vec2(color.width() as f32, color.height() as f32),
        );
    }

    fn render_states(&self) -> RenderStates {
        screen_pass()
    }
}

fn screen_pass() -> RenderStates {
    RenderStates {
        write_mask: WriteMask::COLOR,
        depth_test: DepthTest::Always,
        cull: Cull::None,
        ..Default::default()
    }
}
