//! The gear materials: the ported ones, with their shader source, and the
//! choice between them and the game's own.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use tgx::DyeLayer;
use three_d::{
    Blend, ColorMapping, Cull, DepthTest, EffectMaterialId, Light, Material, MaterialType, Program,
    RenderStates, Texture2D, ToneMapping, Vec3, Vec4, Viewer, WriteMask, lights_shader_source,
};

use super::game::GameMaterial;
use super::shading::Shading;
use crate::render::effects::ssao::{SharedOcclusion, use_occlusion};
use crate::render::textures::dye::DyeSet;
use crate::render::textures::fallbacks::SharedLookup;
use crate::render::textures::plates::PlateTextures;

/// Custom shader id, in the range three-d leaves to users.
const MATERIAL_ID: u16 = 0x0100;

pub(crate) struct GearMaterial {
    pub(crate) shading: Shading,
    pub(crate) plates: Rc<PlateTextures>,
    /// See [`SharedLookup`]; read by dyed parts, holograms excepted.
    pub(crate) iridescence: SharedLookup,
    /// Seconds of the scene's clock, which moves replaced glows.
    pub(crate) clock: Rc<Cell<f32>>,
    /// The glyph pattern of a hologram sheet, or the texture replacing the
    /// glow of a transparent part; black elsewhere.
    pub(crate) glyphs: Rc<Texture2D>,
    /// The noise streaking a replaced glow; white without one.
    pub(crate) glow_mask: Rc<Texture2D>,
    /// Whether `glyphs` replaces the part's glow.
    pub(crate) glow_override: bool,
    pub(crate) dyes: Rc<DyeSet>,
    pub(crate) occlusion: SharedOcclusion,
    pub(crate) double_sided: bool,
}

impl GearMaterial {
    fn uses_lights(&self) -> bool {
        !matches!(self.shading, Shading::Emissive { .. })
    }
}

/// The fragment program of a shading: three-d's light chunks (`lights`),
/// tone and color mapping, the shared part, then the material's own.
fn program_source(shading: Shading, lights: &str) -> String {
    let material = match shading {
        Shading::Main { .. } | Shading::Hologram | Shading::Decal => {
            include_str!("../../shaders/gear_main.frag")
        }
        Shading::Emissive { .. } => include_str!("../../shaders/gear_emissive.frag"),
        Shading::Static => include_str!("../../shaders/gear_static.frag"),
    };
    let mut source = lights.to_owned();
    source.push_str(ToneMapping::fragment_shader_source());
    source.push_str(ColorMapping::fragment_shader_source());
    source.push_str(include_str!("../../shaders/gear_common.frag"));
    source.push_str(material);
    source
}

thread_local! {
    /// The first gear shader that failed to build, until taken.
    static SHADER_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Records a shader failure for [`take_shader_error`] instead of panicking:
/// the part is skipped, the rest of the scene still draws.
pub(crate) fn report_shader_error(error: &impl std::fmt::Display) {
    SHADER_ERROR.with_borrow_mut(|slot| {
        slot.get_or_insert_with(|| error.to_string());
    });
}

/// The first gear shader build failure since the last call, if any. A
/// failing part is not drawn; the stage can show this instead of a blank
/// canvas.
#[must_use]
pub fn take_shader_error() -> Option<String> {
    SHADER_ERROR.with_borrow_mut(Option::take)
}

/// Sends an array uniform unless the compiler dropped it.
fn use_array<T: three_d::UniformDataType>(program: &Program, name: &str, data: &[T]) {
    if program.requires_uniform(name) {
        program.use_uniform_array(name, data);
    }
}

fn use_texture(program: &Program, name: &str, texture: &Texture2D) {
    if program.requires_uniform(name) {
        program.use_texture(name, texture);
    }
}

impl Material for GearMaterial {
    fn fragment_shader_source(&self, lights: &[&dyn Light]) -> String {
        let lights = if self.uses_lights() {
            lights_shader_source(lights)
        } else {
            String::new()
        };
        program_source(self.shading, &lights)
    }

    fn id(&self) -> EffectMaterialId {
        let variant = match self.shading {
            Shading::Emissive { .. } => 0,
            Shading::Main { .. } | Shading::Hologram | Shading::Decal => 1,
            Shading::Static => 2,
        };
        EffectMaterialId(MATERIAL_ID | variant)
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, lights: &[&dyn Light]) {
        viewer.tone_mapping().use_uniforms(program);
        viewer.color_mapping().use_uniforms(program);
        program.use_uniform_if_required("cameraPosition", viewer.position());
        if self.uses_lights() {
            for (i, light) in lights.iter().enumerate() {
                light.use_uniforms(program, u32::try_from(i).expect("few lights"));
            }
        }

        let (use_gstack, threshold) = match self.shading {
            Shading::Main { alpha_clip } => (alpha_clip, 0.5),
            Shading::Hologram => (true, 0.5),
            Shading::Decal => (true, 0.0),
            Shading::Static => (false, 0.5),
            Shading::Emissive { alpha_clip } => (true, if alpha_clip { 0.5 } else { 0.0 }),
        };
        program.use_uniform_if_required("useGstackTransparency", i32::from(use_gstack));
        program.use_uniform_if_required("alphaClipThreshold", threshold);
        let plates = &self.plates;
        program.use_uniform_if_required("gstackGlow", i32::from(self.shading.glows()));
        program.use_uniform_if_required(
            "useGlyphs",
            i32::from(matches!(self.shading, Shading::Hologram)),
        );
        // Holograms draw their glyphs with the pattern sampler; every other
        // part may read the iridescence lookup there (WebGL2's sampler
        // budget has no room for both).
        let lookup = self.iridescence.borrow();
        match (&*lookup, self.shading) {
            (Some((texture, rows)), Shading::Main { .. } | Shading::Decal) => {
                program.use_uniform_if_required("useIridescence", 1);
                use_array(program, "iridescenceRows", rows);
                use_texture(program, "patternMap", texture);
            }
            _ => {
                program.use_uniform_if_required("useIridescence", 0);
                use_texture(program, "patternMap", &self.glyphs);
            }
        }
        use_texture(program, "glowMask", &self.glow_mask);
        program.use_uniform_if_required("glowOverride", i32::from(self.glow_override));
        program.use_uniform_if_required("time", self.clock.get());

        use_occlusion(program, &self.occlusion);
        use_texture(program, "diffuseMap", &plates.diffuse);
        use_texture(program, "normalMap", &plates.normal);
        use_texture(program, "gearstack", &plates.gearstack);
        use_texture(program, "dyeMap", &plates.dyeslot);
        for (channel, (diffuse, normal)) in
            ["armor", "cloth", "suit"].iter().zip(&self.dyes.details)
        {
            use_texture(program, &format!("{channel}Diffuse"), diffuse);
            use_texture(program, &format!("{channel}Normal"), normal);
        }

        let layers = self.dyes.layers_at(self.clock.get());
        let v4 = |f: fn(&DyeLayer) -> [f32; 4]| layers.map(|l| Vec4::from(f(&l)));
        let v3 = |f: fn(&DyeLayer) -> [f32; 3]| layers.map(|l| Vec3::from(f(&l)));
        use_array(
            program,
            "dyeDetailDiffuseTransform",
            &v4(|l| l.detail_diffuse_transform),
        );
        use_array(
            program,
            "dyeDetailNormalTransform",
            &v4(|l| l.detail_normal_transform),
        );
        use_array(program, "dyeColor", &v3(|l| l.color));
        use_array(program, "dyeParams", &v4(|l| l.params));
        use_array(program, "dyeAdvancedParams", &v4(|l| l.advanced_params));
        use_array(program, "dyeEmissiveColor", &v3(|l| l.emissive_color));
        use_array(program, "dyeWearRemap", &v4(|l| l.wear_remap));
        use_array(program, "dyeWornColor", &v3(|l| l.worn_color));
        use_array(program, "dyeWornParams", &v4(|l| l.worn_params));
        use_array(program, "dyeRoughnessRemap", &v4(|l| l.roughness_remap));
        use_array(
            program,
            "dyeWornRoughnessRemap",
            &v4(|l| l.worn_roughness_remap),
        );
    }

    fn render_states(&self) -> RenderStates {
        let cull = if self.double_sided {
            Cull::None
        } else {
            Cull::Back
        };
        match self.shading {
            Shading::Main { .. } | Shading::Hologram | Shading::Static => RenderStates {
                cull,
                ..Default::default()
            },
            Shading::Decal => RenderStates {
                cull: Cull::Back,
                depth_test: DepthTest::LessOrEqual,
                blend: Blend::TRANSPARENCY,
                ..Default::default()
            },
            Shading::Emissive { .. } => RenderStates {
                cull: Cull::Back,
                depth_test: DepthTest::LessOrEqual,
                write_mask: WriteMask::COLOR,
                blend: Blend::ADD,
            },
        }
    }

    fn material_type(&self) -> MaterialType {
        match self.shading {
            Shading::Main { .. } | Shading::Hologram | Shading::Static => MaterialType::Opaque,
            Shading::Decal | Shading::Emissive { .. } => MaterialType::Transparent,
        }
    }
}

/// The material of a part: a ported gear material, or the game's own.
pub(crate) enum PartMaterial {
    Gear(GearMaterial),
    Game(GameMaterial),
}

impl PartMaterial {
    /// Whether the part moves by itself (an effect shader, an animated dye):
    /// frames should keep coming while it is in view.
    pub(crate) fn animated(&self) -> bool {
        match self {
            Self::Gear(material) => material.dyes.animated(),
            Self::Game(material) => material.animated(),
        }
    }

    /// Whether it draws without blending.
    pub(crate) fn is_opaque(&self) -> bool {
        matches!(self.material_type(), MaterialType::Opaque)
    }

    fn inner(&self) -> &dyn Material {
        match self {
            Self::Gear(material) => material,
            Self::Game(material) => material,
        }
    }
}

impl Material for PartMaterial {
    fn fragment_shader_source(&self, lights: &[&dyn Light]) -> String {
        self.inner().fragment_shader_source(lights)
    }

    fn id(&self) -> EffectMaterialId {
        self.inner().id()
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, lights: &[&dyn Light]) {
        self.inner().use_uniforms(program, viewer, lights);
    }

    fn render_states(&self) -> RenderStates {
        self.inner().render_states()
    }

    fn material_type(&self) -> MaterialType {
        self.inner().material_type()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texture units WebGL2 guarantees a fragment program; desktop GL has more
    /// and hides overruns, the browser fails to link.
    const MAX_SAMPLERS: usize = 16;

    /// Samplers of the lights the studio assembles: the ambient light's
    /// irradiance, prefilter and BRDF maps (`ambient_light.rs` of three-d), and
    /// the key light's shadow map (`directional_light.rs`); fill and rim
    /// lights have none.
    const LIGHT_SAMPLERS: usize = 3 + 1;

    #[test]
    fn every_gear_program_fits_the_samplers_webgl2_guarantees() {
        let shadings = [
            Shading::Main { alpha_clip: false },
            Shading::Main { alpha_clip: true },
            Shading::Hologram,
            Shading::Decal,
            Shading::Emissive { alpha_clip: false },
            Shading::Static,
        ];
        for shading in shadings {
            let source = program_source(shading, "");
            let own = source
                .lines()
                .filter(|line| line.trim_start().starts_with("uniform sampler"))
                .count();
            let lights = if matches!(shading, Shading::Emissive { .. }) {
                0
            } else {
                LIGHT_SAMPLERS
            };
            assert!(
                own + lights <= MAX_SAMPLERS,
                "{shading:?}: {own} samplers + {lights} for the lights, WebGL2 guarantees {MAX_SAMPLERS}"
            );
        }
    }
}
