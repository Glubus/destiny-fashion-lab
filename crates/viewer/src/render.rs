//! GPU side: the gear geometry and materials for three-d, and the scene
//! holding the five armor slots. Port of `TGXMLoader.makeGeometries`,
//! `makeModel` / `selectMaterial` (armor parts) and the D2 gear materials.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use tgx::{
    ARMOR_CHANNELS, CoopTable, DYE_CONSTANTS, DyeAnimations, DyeLayer, DyeSource, EffectStage,
    EffectTable, Layer, MaterialProperties, Mesh, Part, PartKey, Vertices, dye_constants,
    resolve_dyes,
};
use three_d::{
    AxisAlignedBoundingBox, Blend, Camera, ClearState, ColorMapping, Context, Cull, DepthTest,
    DepthTexture2D, EffectMaterialId, ElementBuffer, Geometry, GeometryId, Gm, Interpolation,
    Light, Mat4, Material, MaterialType, Mipmap, Program, RenderStates, RenderTarget, Texture2D,
    Texture2DArray, ToneMapping, Vec2, Vec3, Vec4, VertexBuffer, Viewer, Viewport, Wrapping,
    WriteMask, degrees, lights_shader_source, render_with_effect, render_with_material, vec3,
};
use three_d::{ColorTexture, DepthTexture, Effect, InnerSpace, SquareMatrix};

use crate::Quality;
use crate::game::{GameInputs, GameMaterial, GameShared};
use crate::load::{Image, LoadedItem, Plates, SHADER_HOLOGRAM, STAGE_TRANSPARENTS};
use crate::pose::{BoneTexture, Rig, SharedBones};
use crate::ssao::{SharedOcclusion, Ssao, use_occlusion};
use crate::studio::{self, Backdrop, Floor};
use crate::textures::{self, Layer as ArrayLayer};

/// Armor slots: helmet, arms, chest, legs, class item.
pub const SLOTS: usize = 5;
/// Dye layers: primary and secondary of each armor channel.
const LAYERS: usize = ARMOR_CHANNELS * 2;
/// `flags` bit of parts drawn with alpha clipping.
const ALPHA_CLIP_FLAG: u32 = 0x8;
/// Render stages that pick a material.
const STAGE_DECALS: u8 = 1;
/// Custom shader ids, in the ranges three-d leaves to users.
const GEOMETRY_ID: u16 = 0x0100;
const MATERIAL_ID: u16 = 0x0100;
/// Vertical field of view of the camera.
const FIELD_OF_VIEW_DEGREES: f32 = 35.0;
/// How far a pose may move a part out of its rest bounds, in meters:
/// three-d culls (and fits shadows to) the bounds, which do not follow
/// the pose.
const POSE_MARGIN: f32 = 0.6;

/// Vertex buffers shared by the parts of a render mesh.
struct MeshBuffers {
    positions: VertexBuffer<Vec3>,
    normals: VertexBuffer<Vec3>,
    tangents: VertexBuffer<Vec4>,
    uvs: VertexBuffer<Vec2>,
    uvs2: VertexBuffer<Vec2>,
    slots: VertexBuffer<f32>,
    /// From the data-driven vertex buffer, for the game's shaders.
    colors: VertexBuffer<Vec4>,
    bones: VertexBuffer<Vec4>,
    weights: VertexBuffer<Vec4>,
    /// In the rest pose.
    aabb: AxisAlignedBoundingBox,
}

impl MeshBuffers {
    fn new(context: &Context, v: &Vertices) -> Self {
        let positions: Vec<Vec3> = v.positions.iter().map(|&p| Vec3::from(p)).collect();
        Self {
            aabb: AxisAlignedBoundingBox::new_with_positions(&positions),
            positions: VertexBuffer::new_with_data(context, &positions),
            normals: VertexBuffer::new_with_data(
                context,
                &v.normals.iter().map(|&n| Vec3::from(n)).collect::<Vec<_>>(),
            ),
            tangents: VertexBuffer::new_with_data(
                context,
                &v.tangents
                    .iter()
                    .map(|&t| Vec4::from(t))
                    .collect::<Vec<_>>(),
            ),
            bones: VertexBuffer::new_with_data(
                context,
                &v.skin
                    .iter()
                    .map(|s| Vec4::from(s.bones.map(f32::from)))
                    .collect::<Vec<_>>(),
            ),
            weights: VertexBuffer::new_with_data(
                context,
                &v.skin
                    .iter()
                    .map(|s| Vec4::from(s.weights))
                    .collect::<Vec<_>>(),
            ),
            uvs: VertexBuffer::new_with_data(
                context,
                &v.uv0.iter().map(|&t| Vec2::from(t)).collect::<Vec<_>>(),
            ),
            uvs2: VertexBuffer::new_with_data(
                context,
                &v.uv2.iter().map(|&t| Vec2::from(t)).collect::<Vec<_>>(),
            ),
            slots: VertexBuffer::new_with_data(
                context,
                &v.dye_slots
                    .iter()
                    .map(|&s| f32::from(s))
                    .collect::<Vec<_>>(),
            ),
            colors: VertexBuffer::new_with_data(
                context,
                &v.colors.iter().map(|&c| Vec4::from(c)).collect::<Vec<_>>(),
            ),
        }
    }
}

/// Binds a vertex attribute unless the compiler dropped it.
fn use_attribute<T: three_d::BufferDataType>(
    program: &Program,
    name: &str,
    buffer: &VertexBuffer<T>,
) {
    if program.requires_attribute(name) {
        program.use_vertex_attribute(name, buffer);
    }
}

/// Where a weapon is: model to world, `None` while hidden.
type SharedMount = Rc<Cell<Option<Mat4>>>;

/// How a part follows the guardian.
#[derive(Clone)]
enum Placement {
    /// Skinned to the skeleton: armor.
    Skinned(SharedBones),
    /// Rigid, wherever the mount says: a weapon in hand. `rest` is a rest
    /// pose bone texture, so that the weapon's own skin weights do nothing.
    Mounted {
        mount: SharedMount,
        rest: SharedBones,
    },
}

/// The triangles of one stage part over its mesh's shared vertices.
struct PartGeometry {
    context: Context,
    buffers: Rc<MeshBuffers>,
    indices: ElementBuffer<u32>,
    placement: Placement,
    /// Which part of its item it is, for the cross-item rules.
    key: PartKey,
    /// Whether the cross-item rules let it show: a part reading a channel
    /// no equipped item broadcasts is discarded whole in game.
    drawn: bool,
}

impl PartGeometry {
    fn model(&self) -> Mat4 {
        match &self.placement {
            Placement::Skinned(_) => Mat4::identity(),
            Placement::Mounted { mount, .. } => mount.get().unwrap_or_else(Mat4::identity),
        }
    }

    /// Bounds for culling and shadows: skinned parts get their rest bounds
    /// widened for poses, mounted ones their bounds where they are.
    fn posed_aabb(&self) -> AxisAlignedBoundingBox {
        let mut aabb = self.buffers.aabb;
        if aabb.is_empty() {
            return aabb;
        }
        match &self.placement {
            Placement::Skinned(_) => {
                let margin = Vec3::new(POSE_MARGIN, POSE_MARGIN, POSE_MARGIN);
                AxisAlignedBoundingBox::new_with_positions(&[
                    aabb.min() - margin,
                    aabb.max() + margin,
                ])
            }
            Placement::Mounted { .. } => {
                aabb.transform(self.model());
                aabb
            }
        }
    }
}

impl Geometry for PartGeometry {
    fn draw(&self, viewer: &dyn Viewer, program: &Program, render_states: RenderStates) {
        program.use_uniform("viewProjection", viewer.projection() * viewer.view());
        let model = self.model();
        program.use_uniform("modelMatrix", model);
        // Rigid: the rotation part carries normals as it is.
        program.use_uniform_if_required("normalMatrix", model);
        let b = &self.buffers;
        program.use_vertex_attribute("position", &b.positions);
        use_attribute(program, "normal", &b.normals);
        use_attribute(program, "tangent", &b.tangents);
        use_attribute(program, "uv_coordinates", &b.uvs);
        use_attribute(program, "uv2", &b.uvs2);
        use_attribute(program, "slot", &b.slots);
        use_attribute(program, "color", &b.colors);
        use_attribute(program, "bones", &b.bones);
        use_attribute(program, "weights", &b.weights);
        match &self.placement {
            Placement::Skinned(bones) | Placement::Mounted { rest: bones, .. } => {
                bones.borrow().use_uniforms(program);
            }
        }
        program.draw_elements(render_states, viewer.viewport(), &self.indices);
    }

    fn vertex_shader_source(&self) -> String {
        include_str!("shaders/gear.vert").to_owned()
    }

    fn id(&self) -> GeometryId {
        GeometryId(GEOMETRY_ID)
    }

    fn render_with_material(
        &self,
        material: &dyn Material,
        viewer: &dyn Viewer,
        lights: &[&dyn Light],
    ) {
        if let Err(error) = render_with_material(&self.context, viewer, self, material, lights) {
            report_shader_error(&error);
        }
    }

    fn render_with_effect(
        &self,
        effect: &dyn Effect,
        viewer: &dyn Viewer,
        lights: &[&dyn Light],
        color_texture: Option<ColorTexture>,
        depth_texture: Option<DepthTexture>,
    ) {
        if let Err(error) = render_with_effect(
            &self.context,
            viewer,
            self,
            effect,
            lights,
            color_texture,
            depth_texture,
        ) {
            report_shader_error(&error);
        }
    }

    fn aabb(&self) -> AxisAlignedBoundingBox {
        self.posed_aabb()
    }
}

/// Which gear material a part gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shading {
    /// Opaque, alpha-clipped by `gstack.b` when the part's flag says so.
    /// An alpha-clipped part reads `gstack.b` as opacity only: its glow is
    /// off (the white hood of a hologram cloak would turn blue otherwise).
    Main { alpha_clip: bool },
    /// Translucent sheet of a hologram (shader type 2, alpha-clipped):
    /// `gstack.b` is both the opacity and the glow, and the glyph pattern
    /// the shader names is lit by the glow color.
    Hologram,
    /// Decal stage: blended over the parts below by `gstack.b`.
    Decal,
    /// Transparent stage: additive glow, colored by the item's own dyes.
    Emissive { alpha_clip: bool },
    /// Parts of plate-less geometries, textured by name (diffuse, normal,
    /// metalness / roughness / cavity): the gloves and collar every
    /// gauntlet shares. Not in the original, which skips them.
    Static,
}

impl Shading {
    /// The armor branch of `selectMaterial`. Special materials (FOTC
    /// decals, Brave Tiger, textures overriding emissive parts) are not
    /// ported: those parts get these materials.
    fn of(part: &Part) -> Self {
        let alpha_clip = part.flags & ALPHA_CLIP_FLAG != 0;
        if part.render_stages.contains(&STAGE_TRANSPARENTS) {
            Self::Emissive { alpha_clip }
        } else if part.render_stages.contains(&STAGE_DECALS) {
            Self::Decal
        } else if alpha_clip && part.shader_type == Some(SHADER_HOLOGRAM) {
            Self::Hologram
        } else {
            Self::Main { alpha_clip }
        }
    }

    /// Whether `gstack.b` of the part glows.
    const fn glows(self) -> bool {
        !matches!(self, Self::Main { alpha_clip: true })
    }
}

/// The game's programs of the animated dyes, once given. Shared by every
/// part, so parts loaded before it get it too.
type SharedAnimations = Rc<RefCell<DyeAnimations>>;

/// Textures and uniforms of the dyes coloring a part.
pub(crate) struct DyeSet {
    /// The layers as the gear files freeze them.
    layers: [DyeLayer; LAYERS],
    /// The investment hash and material properties of each armor channel's
    /// dye, for its animation.
    dyes: [Option<(u32, MaterialProperties)>; ARMOR_CHANNELS],
    animations: SharedAnimations,
    /// Detail diffuse and normal of each armor channel.
    details: [(Rc<Texture2D>, Rc<Texture2D>); ARMOR_CHANNELS],
    /// For the game's shaders (registers t4..t9), when the item has any:
    /// the detail textures as one array, and each channel's detail normal
    /// remap, which the gear files lack.
    game: Option<(Texture2DArray, [[f32; 4]; ARMOR_CHANNELS])>,
}

impl DyeSet {
    /// Each channel's material properties at `time` seconds: the animated
    /// dyes' programs run over their frozen properties.
    fn properties_at(&self, time: f32) -> [Option<MaterialProperties>; ARMOR_CHANNELS] {
        let animations = self.animations.borrow();
        self.dyes.each_ref().map(|dye| {
            dye.as_ref().map(|(hash, properties)| {
                let mut properties = properties.clone();
                if let Some(program) = animations.get(*hash) {
                    program.run(time, &mut properties);
                }
                properties
            })
        })
    }

    /// The layers at `time` seconds.
    fn layers_at(&self, time: f32) -> [DyeLayer; LAYERS] {
        let mut layers = self.layers;
        for (channel, properties) in self.properties_at(time).iter().enumerate() {
            if let Some(properties) = properties {
                layers[channel * 2] = properties.layer(Layer::Primary);
                layers[channel * 2 + 1] = properties.layer(Layer::Secondary);
            }
        }
        layers
    }

    /// The dye constant buffer of the game's shaders (`cb7`) at `time`
    /// seconds.
    pub(crate) fn dye_constants(&self, time: f32) -> [[f32; 4]; DYE_CONSTANTS] {
        let properties = self.properties_at(time);
        let remaps = self
            .game
            .as_ref()
            .map_or([[0.0; 4]; ARMOR_CHANNELS], |(_, r)| *r);
        dye_constants(std::array::from_fn(|channel| {
            properties[channel].as_ref().map(|p| (p, remaps[channel]))
        }))
    }

    /// The detail textures as one array, for the game's shaders.
    pub(crate) fn detail_array(&self) -> Option<&Texture2DArray> {
        self.game.as_ref().map(|(array, _)| array)
    }

    /// Whether a dye of the set is animated.
    pub(crate) fn animated(&self) -> bool {
        let animations = self.animations.borrow();
        self.dyes
            .iter()
            .flatten()
            .any(|(hash, _)| animations.get(*hash).is_some())
    }
}

/// The plated textures of a geometry.
struct PlateTextures {
    diffuse: Rc<Texture2D>,
    normal: Rc<Texture2D>,
    gearstack: Rc<Texture2D>,
    dyeslot: Rc<Texture2D>,
}

/// The iridescence lookup once given: a row per iridescence id, across the
/// view angle; with the rows it knows (bit `id % 32` of word `id / 32`).
/// Shared by every part, so parts loaded before it get it too.
pub(crate) type SharedLookup = Rc<RefCell<Option<(Rc<Texture2D>, [u32; 4])>>>;

struct GearMaterial {
    shading: Shading,
    plates: Rc<PlateTextures>,
    /// See [`SharedLookup`]; read by dyed parts, holograms excepted.
    iridescence: SharedLookup,
    /// Seconds of the scene's clock, which moves replaced glows.
    clock: Rc<Cell<f32>>,
    /// The glyph pattern of a hologram sheet, or the texture replacing the
    /// glow of a transparent part; black elsewhere.
    glyphs: Rc<Texture2D>,
    /// The noise streaking a replaced glow; white without one.
    glow_mask: Rc<Texture2D>,
    /// Whether `glyphs` replaces the part's glow.
    glow_override: bool,
    dyes: Rc<DyeSet>,
    occlusion: SharedOcclusion,
    double_sided: bool,
}

impl GearMaterial {
    fn uses_lights(&self) -> bool {
        !matches!(self.shading, Shading::Emissive { .. })
    }
}

/// Texture units WebGL2 guarantees a fragment program; desktop GL has more
/// and hides overruns, the browser fails to link.
#[cfg(test)]
const MAX_SAMPLERS: usize = 16;

/// The fragment program of a shading: three-d's light chunks (`lights`),
/// tone and color mapping, the shared part, then the material's own.
fn program_source(shading: Shading, lights: &str) -> String {
    let material = match shading {
        Shading::Main { .. } | Shading::Hologram | Shading::Decal => {
            include_str!("shaders/gear_main.frag")
        }
        Shading::Emissive { .. } => include_str!("shaders/gear_emissive.frag"),
        Shading::Static => include_str!("shaders/gear_static.frag"),
    };
    let mut source = lights.to_owned();
    source.push_str(ToneMapping::fragment_shader_source());
    source.push_str(ColorMapping::fragment_shader_source());
    source.push_str(include_str!("shaders/gear_common.frag"));
    source.push_str(material);
    source
}

thread_local! {
    /// The first gear shader that failed to build, until taken.
    static SHADER_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Records a shader failure for [`take_shader_error`] instead of panicking:
/// the part is skipped, the rest of the scene still draws.
fn report_shader_error(error: &impl std::fmt::Display) {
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
enum PartMaterial {
    Gear(GearMaterial),
    Game(GameMaterial),
}

impl PartMaterial {
    /// Whether the part moves by itself (an effect shader, an animated dye):
    /// frames should keep coming while it is in view.
    fn animated(&self) -> bool {
        match self {
            Self::Gear(material) => material.dyes.animated(),
            Self::Game(material) => material.animated(),
        }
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

/// Neutral textures standing in for missing plates and dye textures
/// (tgxm-loader's `dummy*` textures), and what every part of the scene
/// shares.
struct Fallbacks {
    black: Rc<Texture2D>,
    white: Rc<Texture2D>,
    iridescence: SharedLookup,
    animations: SharedAnimations,
    clock: Rc<Cell<f32>>,
    diffuse: Rc<Texture2D>,
    normal: Rc<Texture2D>,
    dyeslot: Rc<Texture2D>,
    /// The game's materials of gear parts.
    game: Rc<GameShared>,
}

/// Solid colors of the missing plates and detail textures, in the game's
/// texture arrays: the same as [`Fallbacks`].
const GRAY: [u8; 4] = [127, 127, 127, 255];
const FLAT_NORMAL: [u8; 4] = [127, 127, 255, 255];
const NO_DYE_SLOT: [u8; 4] = [0, 0, 0, 0];

/// The texture of `item` named `name`, uploaded once through `named`.
fn named_upload(
    context: &Context,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
    name: &str,
) -> Option<Rc<Texture2D>> {
    if let Some(texture) = named.get(name) {
        return Some(texture.clone());
    }
    let texture = Rc::new(texture(context, &*item.image(name)?, Wrapping::Repeat));
    named.insert(name.to_owned(), texture.clone());
    Some(texture)
}

impl Fallbacks {
    fn new(context: &Context) -> Self {
        let solid = |rgba: [u8; 4]| {
            Rc::new(texture(
                context,
                &Image {
                    width: 1,
                    height: 1,
                    rgba: rgba.to_vec(),
                },
                Wrapping::Repeat,
            ))
        };
        Self {
            black: solid([0, 0, 0, 255]),
            white: solid([255, 255, 255, 255]),
            iridescence: SharedLookup::default(),
            animations: SharedAnimations::default(),
            clock: Rc::default(),
            diffuse: solid(GRAY),
            normal: solid(FLAT_NORMAL),
            dyeslot: solid(NO_DYE_SLOT),
            game: Rc::default(),
        }
    }
}

/// `image` as a mipmapped texture.
fn texture(context: &Context, image: &Image, wrap: Wrapping) -> Texture2D {
    textures::texture(context, image, wrap, Some(Mipmap::default()))
}

type GpuPart = Gm<PartGeometry, PartMaterial>;

/// What the uploads of one scene share.
#[derive(Clone, Copy)]
struct Upload<'a> {
    context: &'a Context,
    fallbacks: &'a Fallbacks,
    occlusion: &'a SharedOcclusion,
    placement: &'a Placement,
}

/// Builds the GPU objects of an item, dyed by `shader` (the item's own
/// dyes without one).
fn upload(upload: &Upload<'_>, item: &LoadedItem, shader: Option<&LoadedItem>) -> Vec<GpuPart> {
    let Upload {
        context, fallbacks, ..
    } = *upload;
    fn source(loaded: &LoadedItem) -> DyeSource<'_> {
        DyeSource {
            gear: &loaded.gear,
            channels: &loaded.dye_slots,
        }
    }
    // The game's materials: of the plated geometries only, the others
    // having no plates to bind.
    let table = fallbacks.game.table();
    let has_effects = |geometry: &crate::load::ItemGeometry| {
        geometry.plates.is_some()
            && geometry.meshes.iter().any(|mesh| {
                mesh.parts
                    .iter()
                    .any(|part| !table.effects(&part_key(geometry.pattern, part)).is_empty())
            })
    };
    let effects = item.geometries.iter().any(has_effects).then_some(&*table);
    // The game's materials take the dyes of the shader when there is one.
    let item_dyes = Rc::new(dye_set(
        context,
        fallbacks,
        item,
        resolve_dyes(source(item), None),
        item,
        effects.filter(|_| shader.is_none()),
    ));
    let shader_dyes = match shader {
        Some(shader) => Rc::new(dye_set(
            context,
            fallbacks,
            item,
            resolve_dyes(source(item), Some(source(shader))),
            shader,
            effects,
        )),
        None => item_dyes.clone(),
    };

    let mut parts = Vec::new();
    let mut named = HashMap::new();
    for geometry in &item.geometries {
        let pattern = geometry.pattern;
        match &geometry.plates {
            Some(plates) => {
                let plate_array =
                    has_effects(geometry).then(|| Rc::new(plate_array(context, plates)));
                let plates = Rc::new(plate_textures(context, fallbacks, plates));
                for mesh in &geometry.meshes {
                    let materials = |part: &Part| {
                        let patterns = part_patterns(context, fallbacks, part, item, &mut named);
                        let games = plate_array.as_ref().map_or_else(Vec::new, |plates| {
                            let textures = |count: usize, named: &mut HashMap<_, _>| {
                                part.static_textures
                                    .iter()
                                    .take(count)
                                    .map(|name| named_upload(context, item, named, name))
                                    .collect::<Vec<_>>()
                            };
                            table
                                .effects(&part_key(pattern, part))
                                .iter()
                                .filter_map(|effect| {
                                    let inputs = GameInputs {
                                        shared: &fallbacks.game,
                                        plates,
                                        dyes: &shader_dyes,
                                        clock: &fallbacks.clock,
                                        iridescence: &fallbacks.iridescence,
                                        occlusion: upload.occlusion,
                                        black: &fallbacks.black,
                                        double_sided: part.double_sided,
                                    };
                                    let textures = textures(effect.textures.len(), &mut named);
                                    GameMaterial::new(inputs, effect, &textures)
                                })
                                .collect()
                        });
                        (patterns, games)
                    };
                    upload_mesh(
                        upload,
                        pattern,
                        mesh,
                        &plates,
                        &shader_dyes,
                        materials,
                        &mut parts,
                    );
                }
            }
            None => {
                for mesh in &geometry.meshes {
                    let textures =
                        |part: &Part| static_textures(context, fallbacks, part, item, &mut named);
                    upload_static_mesh(upload, pattern, mesh, textures, &item_dyes, &mut parts);
                }
            }
        }
    }
    parts
}

/// The cross-item key of `part`, drawn with pattern `pattern`.
const fn part_key(pattern: u32, part: &Part) -> PartKey {
    PartKey {
        pattern,
        start_index: part.start_index,
        index_count: part.index_count,
    }
}

/// Picks a part's base texture among its named ones: detail textures,
/// tiled over the base, are left out.
fn named_texture<'a>(names: &'a [String], suffixes: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find(|name| !name.contains("detail") && suffixes.iter().any(|s| name.ends_with(s)))
        .map(String::as_str)
}

/// The textures of a plate-less part, `None` when it names no diffuse
/// texture we have (nothing to draw). Uploads are shared through `named`.
fn static_textures(
    context: &Context,
    fallbacks: &Fallbacks,
    part: &Part,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
) -> Option<Rc<PlateTextures>> {
    let mut upload = |suffixes: &[&str]| -> Option<Rc<Texture2D>> {
        let name = named_texture(&part.static_textures, suffixes)?;
        named_upload(context, item, named, name)
    };
    Some(Rc::new(PlateTextures {
        diffuse: upload(&["_dif", "_diffuse"])?,
        normal: upload(&["_norm", "_normal"]).unwrap_or_else(|| fallbacks.normal.clone()),
        // Metalness, roughness, cavity: no metal, mid roughness, no cavity.
        gearstack: upload(&["_mrc"]).unwrap_or_else(|| fallbacks.diffuse.clone()),
        dyeslot: fallbacks.dyeslot.clone(),
    }))
}

fn upload_static_mesh(
    upload: &Upload<'_>,
    pattern: u32,
    mesh: &Mesh,
    mut textures: impl FnMut(&Part) -> Option<Rc<PlateTextures>>,
    dyes: &Rc<DyeSet>,
    parts: &mut Vec<GpuPart>,
) {
    let context = upload.context;
    let drawn: Vec<_> = mesh
        .parts
        .iter()
        .filter(|p| !p.triangles.is_empty())
        .map(|part| (part, textures(part)))
        .collect();
    // Parts naming no texture fill the gaps between the glove pieces
    // (palms, between fingers) and share the mesh's glove atlas.
    let Some(shared) = drawn.iter().find_map(|(_, textures)| textures.clone()) else {
        return;
    };
    let buffers = Rc::new(MeshBuffers::new(context, &mesh.vertices));
    for (part, textures) in drawn {
        parts.push(Gm::new(
            PartGeometry {
                context: context.clone(),
                buffers: buffers.clone(),
                indices: ElementBuffer::new_with_data(context, &part.triangles),
                placement: upload.placement.clone(),
                key: part_key(pattern, part),
                drawn: true,
            },
            PartMaterial::Gear(GearMaterial {
                shading: Shading::Static,
                iridescence: upload.fallbacks.iridescence.clone(),
                clock: upload.fallbacks.clock.clone(),
                glyphs: upload.fallbacks.black.clone(),
                glow_mask: upload.fallbacks.white.clone(),
                glow_override: false,
                plates: textures.unwrap_or_else(|| shared.clone()),
                dyes: dyes.clone(),
                occlusion: upload.occlusion.clone(),
                double_sided: part.double_sided,
            }),
        ));
    }
}

/// Textures replacing the glow of a transparent part that names one: the
/// original's `destiny2AllowedTransparentTextures`. Without one, a part
/// naming warp maps is a distortion card (Chromacloak Crest), invisible as
/// a plain glow.
const GLOW_TEXTURES: [&str; 13] = [
    "_hud_",
    "tech_square",
    "star_wisp_plate",
    "flash_star_streaked",
    "rasputin_firewall",
    "cabal_carrier_shield_energy_a",
    "energy_vertical",
    "raputin_nn_tiling_plex_01_lines",
    "vfx_vex_evileye_illum",
    "stasis_cymatics_blast_pattern_illum",
    "ghost_preorder_dif",
    "ghost_fotc_eye_decal_iris_wipe",
    "player_ship_illum_dif",
];

/// Whether `part` is a distortion card: a transparent part warping what is
/// behind it (Chromacloak Crest's shimmer), which names warp maps. It shows
/// nothing of its own, and drawn as a glow it would be an opaque-looking
/// sheet.
fn is_distortion(part: &Part) -> bool {
    matches!(Shading::of(part), Shading::Emissive { .. })
        && part
            .static_textures
            .iter()
            .any(|name| name.contains("warp"))
        && !part
            .static_textures
            .iter()
            .any(|name| GLOW_TEXTURES.iter().any(|glow| name.contains(glow)))
}

/// The textures a plated part draws besides its plates.
struct Patterns {
    /// See [`GearMaterial::glyphs`].
    glyphs: Rc<Texture2D>,
    /// See [`GearMaterial::glow_mask`].
    glow_mask: Rc<Texture2D>,
    glow_override: bool,
}

/// The glyph pattern a hologram sheet part names (its diffuse-like static
/// texture), or the texture replacing the glow of a transparent part with
/// the noise it names to streak it; black and white for any other part.
fn part_patterns(
    context: &Context,
    fallbacks: &Fallbacks,
    part: &Part,
    item: &LoadedItem,
    named: &mut HashMap<String, Rc<Texture2D>>,
) -> Patterns {
    let mut upload = |name: &str| named_upload(context, item, named, name);
    let find = |patterns: &[&str]| {
        part.static_textures
            .iter()
            .find(|name| patterns.iter().any(|pattern| name.contains(pattern)))
    };
    let plain = || Patterns {
        glyphs: fallbacks.black.clone(),
        glow_mask: fallbacks.white.clone(),
        glow_override: false,
    };
    match Shading::of(part) {
        Shading::Hologram => named_texture(&part.static_textures, &["_dif", "_diffuse"])
            .and_then(&mut upload)
            .map_or_else(plain, |glyphs| Patterns { glyphs, ..plain() }),
        Shading::Emissive { .. } => match find(&GLOW_TEXTURES).and_then(|name| upload(name)) {
            Some(glyphs) => Patterns {
                glyphs,
                glow_mask: find(&["_noise_"])
                    .and_then(|name| upload(name))
                    .unwrap_or_else(|| fallbacks.white.clone()),
                glow_override: true,
            },
            None => plain(),
        },
        _ => plain(),
    }
}

fn upload_mesh(
    upload: &Upload<'_>,
    pattern: u32,
    mesh: &Mesh,
    plates: &Rc<PlateTextures>,
    dyes: &Rc<DyeSet>,
    mut materials: impl FnMut(&Part) -> (Patterns, Vec<GameMaterial>),
    parts: &mut Vec<GpuPart>,
) {
    let context = upload.context;
    let buffers = Rc::new(MeshBuffers::new(context, &mesh.vertices));
    for part in mesh
        .parts
        .iter()
        .filter(|p| !p.triangles.is_empty() && !is_distortion(p))
    {
        let shading = Shading::of(part);
        let (
            Patterns {
                glyphs,
                glow_mask,
                glow_override,
            },
            mut games,
        ) = materials(part);
        let geometry = || PartGeometry {
            context: context.clone(),
            buffers: buffers.clone(),
            indices: ElementBuffer::new_with_data(context, &part.triangles),
            placement: upload.placement.clone(),
            key: part_key(pattern, part),
            drawn: true,
        };
        let material = |shading: Shading| GearMaterial {
            shading,
            iridescence: upload.fallbacks.iridescence.clone(),
            clock: upload.fallbacks.clock.clone(),
            glyphs: glyphs.clone(),
            glow_mask: glow_mask.clone(),
            glow_override,
            plates: plates.clone(),
            dyes: dyes.clone(),
            occlusion: upload.occlusion.clone(),
            double_sided: part.double_sided,
        };
        // The game's own material of the pass the part draws in replaces
        // the ported one; its other passes draw too.
        let stage = if matches!(shading, Shading::Emissive { .. }) {
            EffectStage::Transparent
        } else {
            EffectStage::Opaque
        };
        match games.iter().position(|game| game.stage() == stage) {
            Some(own) => parts.push(Gm::new(
                geometry(),
                PartMaterial::Game(games.swap_remove(own)),
            )),
            None => parts.push(Gm::new(geometry(), PartMaterial::Gear(material(shading)))),
        }
        for game in games {
            parts.push(Gm::new(geometry(), PartMaterial::Game(game)));
        }
    }
}

/// The plates of a geometry as one texture array (registers t0..t3 of the
/// game's shaders), the missing ones neutral.
fn plate_array(context: &Context, plates: &Plates) -> Texture2DArray {
    textures::texture_array(
        context,
        &[
            ArrayLayer::or_solid(plates.diffuse.as_ref(), GRAY),
            ArrayLayer::or_solid(plates.normal.as_ref(), FLAT_NORMAL),
            ArrayLayer::or_solid(plates.gearstack.as_ref(), GRAY),
            ArrayLayer::or_solid(plates.dyeslot.as_ref(), NO_DYE_SLOT),
        ],
        Wrapping::ClampToEdge,
    )
}

fn plate_textures(context: &Context, fallbacks: &Fallbacks, plates: &Plates) -> PlateTextures {
    let plate = |image: &Option<Image>, fallback: &Rc<Texture2D>| {
        image.as_ref().map_or_else(
            || fallback.clone(),
            |image| Rc::new(texture(context, image, Wrapping::ClampToEdge)),
        )
    };
    PlateTextures {
        diffuse: plate(&plates.diffuse, &fallbacks.diffuse),
        normal: plate(&plates.normal, &fallbacks.normal),
        gearstack: plate(&plates.gearstack, &fallbacks.diffuse),
        dyeslot: plate(&plates.dyeslot, &fallbacks.dyeslot),
    }
}

/// Uniforms and detail textures for resolved dyes. `textures` holds the
/// images the dyes name: the item for its own dyes, the shader otherwise;
/// dyes falling back to the item's look there too. With `effects`, what
/// the game's shaders need as well.
fn dye_set(
    context: &Context,
    fallbacks: &Fallbacks,
    item: &LoadedItem,
    resolved: [Option<&tgx::Dye>; ARMOR_CHANNELS],
    textures: &LoadedItem,
    effects: Option<&EffectTable>,
) -> DyeSet {
    let mut layers = [DyeLayer::default(); LAYERS];
    for (channel, dye) in resolved.iter().enumerate() {
        if let Some(dye) = dye {
            layers[channel * 2] = dye.material_properties.layer(Layer::Primary);
            layers[channel * 2 + 1] = dye.material_properties.layer(Layer::Secondary);
        }
    }
    let dyes = resolved.map(|dye| dye.map(|d| (d.investment_hash, d.material_properties.clone())));
    let image = |name: Option<&str>| {
        name.and_then(|n| textures.images.get(n).or_else(|| item.images.get(n)))
    };
    // Detail diffuse and normal images of each channel.
    let images = resolved.map(|dye| {
        let names = dye.map(|d| &d.textures);
        (
            image(
                names
                    .and_then(|t| t.diffuse.as_ref())
                    .map(|t| t.name.as_str()),
            ),
            image(
                names
                    .and_then(|t| t.normal.as_ref())
                    .map(|t| t.name.as_str()),
            ),
        )
    });
    let upload = |image: Option<&Image>, fallback: &Rc<Texture2D>| {
        image.map_or_else(
            || fallback.clone(),
            |image| Rc::new(texture(context, image, Wrapping::Repeat)),
        )
    };
    let details = images.map(|(diffuse, normal)| {
        (
            upload(diffuse, &fallbacks.diffuse),
            upload(normal, &fallbacks.normal),
        )
    });
    let game = effects.map(|table| {
        let layers: Vec<_> = images
            .iter()
            .flat_map(|&(diffuse, normal)| {
                [
                    ArrayLayer::or_solid(diffuse, GRAY),
                    ArrayLayer::or_solid(normal, FLAT_NORMAL),
                ]
            })
            .collect();
        let remaps = resolved
            .map(|dye| dye.map_or([0.0; 4], |d| table.detail_normal_remap(d.investment_hash)));
        (
            textures::texture_array(context, &layers, Wrapping::Repeat),
            remaps,
        )
    });
    DyeSet {
        layers,
        dyes,
        animations: fallbacks.animations.clone(),
        details,
        game,
    }
}

/// Camera orbiting a target point.
#[derive(Debug, Clone, Copy)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
    target: Vec3,
}

impl Orbit {
    const MIN_DISTANCE: f32 = 0.5;
    const MAX_DISTANCE: f32 = 8.0;
    const MAX_PITCH: f32 = 1.4;

    fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        self.target + vec3(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw) * self.distance
    }
}

impl Default for Orbit {
    /// Facing a standing guardian, whole body in view.
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.1,
            distance: 3.2,
            target: vec3(0.0, 1.0, 0.0),
        }
    }
}

/// Moves the image inside the canvas with the camera where the user left
/// it: `offset` is where the camera's own top-left corner lands, as
/// fractions of the canvas from its top-left corner (x right, y down),
/// and `scale` is how much smaller the image is than the camera's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewShift {
    /// Where the camera's own top-left corner lands, as fractions of the
    /// canvas.
    pub offset: [f32; 2],
    /// How much smaller the image is than the camera's.
    pub scale: f32,
}

impl ViewShift {
    /// The camera's own framing.
    pub const NONE: Self = Self {
        offset: [0.0, 0.0],
        scale: 1.0,
    };

    /// Air left around `content` when it has to shrink, as a fraction of
    /// the free room.
    const AIR: f32 = 0.96;

    /// The shift that centers `content` (x, y, width, height, as fractions
    /// of the canvas from its top-left corner) in `free` (same), shrunk
    /// whole into it when it is larger.
    #[must_use]
    pub fn framing(content: [f32; 4], free: [f32; 4]) -> Self {
        let [cx, cy, width, height] = content;
        let [fx, fy, free_width, free_height] = free;
        if width <= 0.0 || height <= 0.0 || free_width <= 0.0 || free_height <= 0.0 {
            return Self::NONE;
        }
        let fit = (free_width / width).min(free_height / height).min(1.0);
        let scale = if fit < 1.0 { fit * Self::AIR } else { 1.0 };
        let center = [cx + width / 2.0, cy + height / 2.0];
        let free_center = [fx + free_width / 2.0, fy + free_height / 2.0];
        Self {
            offset: [
                free_center[0] - scale * center[0],
                free_center[1] - scale * center[1],
            ],
            scale,
        }
    }

    /// The shift `progress` of the way (0 to 1) from `self` toward `to`.
    #[must_use]
    pub fn lerp(self, to: Self, progress: f32) -> Self {
        if progress <= 0.0 {
            return self;
        }
        if progress >= 1.0 {
            return to;
        }
        Self {
            offset: [
                self.offset[0] + (to.offset[0] - self.offset[0]) * progress,
                self.offset[1] + (to.offset[1] - self.offset[1]) * progress,
            ],
            scale: self.scale + (to.scale - self.scale) * progress,
        }
    }

    /// `projection` moved as this shift says.
    fn shifted(self, projection: Mat4) -> Mat4 {
        let [x, y] = self.offset;
        let scale = self.scale;
        // The canvas goes down, the projection up: the vertical offset flips.
        let translate = vec3(2.0 * x + scale - 1.0, 1.0 - scale - 2.0 * y, 0.0);
        Mat4::from_translation(translate)
            * Mat4::from_nonuniform_scale(scale, scale, 1.0)
            * projection
    }
}

/// The camera with a [`ViewShift`] applied to its projection.
struct ShiftedViewer<'a> {
    camera: &'a Camera,
    projection: Mat4,
}

impl Viewer for ShiftedViewer<'_> {
    fn position(&self) -> Vec3 {
        self.camera.position()
    }

    fn view(&self) -> Mat4 {
        self.camera.view()
    }

    fn projection(&self) -> Mat4 {
        self.projection
    }

    fn viewport(&self) -> Viewport {
        self.camera.viewport()
    }

    fn z_near(&self) -> f32 {
        self.camera.z_near()
    }

    fn z_far(&self) -> f32 {
        self.camera.z_far()
    }

    fn color_mapping(&self) -> ColorMapping {
        self.camera.color_mapping()
    }

    fn tone_mapping(&self) -> ToneMapping {
        self.camera.tone_mapping()
    }
}

/// Custom id for the silhouette pass that measures the guardian.
const SILHOUETTE_ID: u16 = 0x0130;

/// Writes white where a part is, for measuring what the camera shows.
struct Silhouette;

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

/// Side of the key light's shadow map, in texels.
const SHADOW_MAP_SIZE: u32 = 2048;

/// Snapshots are drawn this many times larger on each axis, then averaged
/// down: the offscreen target has no multisampling, the canvas does.
const SNAPSHOT_SUPERSAMPLING: u32 = 2;

/// The fitting room: up to one item per armor slot, lit like a studio
/// (warm key light casting shadows, cool fill, rim light from behind) on a
/// fading floor before a vignette backdrop, orbitable.
pub struct Scene {
    context: Context,
    camera: Camera,
    orbit: Orbit,
    /// How the projection moves the image on the canvas.
    view: ViewShift,
    lights: studio::Lights,
    backdrop: Backdrop,
    floor: Floor,
    ssao: Ssao,
    /// The key light's shadow map no longer matches the loaded parts.
    shadows_stale: bool,
    fallbacks: Fallbacks,
    bones: SharedBones,
    slots: [Vec<GpuPart>; SLOTS],
    /// The art arrangement patterns of each slot's item.
    slot_patterns: [Vec<u32>; SLOTS],
    /// Which items broadcast which channels, and which parts need them.
    coop: CoopTable,
    weapon: Vec<GpuPart>,
    /// Where the weapon is: in the right hand, once the guardian is posed.
    weapon_mount: SharedMount,
    rest_bones: SharedBones,
}

/// Rows of an iridescence lookup (128 rows, one per id) that hold data: a
/// row with pure magenta in it is filler for an id nobody knows.
fn known_rows(image: &Image) -> [u32; 4] {
    let width = image.width as usize;
    let mut rows = [0u32; 4];
    for (row, pixels) in image.rgba.chunks_exact(width * 4).take(128).enumerate() {
        let filler = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 230 && p[1] < 25 && p[2] > 230);
        if !filler {
            rows[row / 32] |= 1 << (row % 32);
        }
    }
    rows
}

/// The parts to draw: the armor the cross-item rules let show, and the
/// weapon once it has a hand.
fn shown<'a>(
    slots: &'a [Vec<GpuPart>; SLOTS],
    weapon: &'a [GpuPart],
    mount: &SharedMount,
) -> impl Iterator<Item = &'a GpuPart> + Clone {
    let weapon = if mount.get().is_some() { weapon } else { &[] };
    slots
        .iter()
        .flatten()
        .filter(|part| part.geometry.drawn)
        .chain(weapon)
}

impl Scene {
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.context
    }

    #[must_use]
    pub fn new(context: Context, quality: Quality) -> Self {
        let orbit = Orbit::default();
        let camera = Camera::new_perspective(
            Viewport::new_at_origo(1, 1),
            orbit.eye(),
            orbit.target,
            vec3(0.0, 1.0, 0.0),
            degrees(FIELD_OF_VIEW_DEGREES),
            0.05,
            50.0,
        );
        let ssao = Ssao::new(&context, quality);
        Self {
            lights: studio::Lights::new(&context),
            backdrop: Backdrop::default(),
            floor: studio::floor(&context, ssao.occlusion()),
            ssao,
            shadows_stale: false,
            fallbacks: Fallbacks::new(&context),
            bones: Rc::new(RefCell::new(BoneTexture::new(&context))),
            slots: Default::default(),
            slot_patterns: Default::default(),
            coop: CoopTable::default(),
            weapon: Vec::new(),
            weapon_mount: Rc::new(Cell::new(None)),
            rest_bones: Rc::new(RefCell::new(BoneTexture::new(&context))),
            camera,
            orbit,
            view: ViewShift::NONE,
            context,
        }
    }

    /// Sets the clock of the ported effect shaders and of the animated dyes
    /// (the game time of their bytecode), in seconds.
    pub fn set_time(&mut self, seconds: f32) {
        self.fallbacks.clock.set(seconds);
    }

    /// Whether a shown part moves by itself (a ported effect shader or an
    /// animated dye): frames should keep coming while it is in view.
    #[must_use]
    pub fn animated(&self) -> bool {
        shown(&self.slots, &self.weapon, &self.weapon_mount).any(|part| part.material.animated())
    }

    /// Gives the game's own materials of gear parts to the parts loaded
    /// from now on: put the items back in their slots for the loaded ones.
    /// Without them, the parts get the ported gear materials.
    pub fn set_effects(&mut self, effects: Rc<EffectTable>) {
        self.fallbacks.game.set_table(effects);
    }

    /// Gives the game's programs of the animated dyes to every part,
    /// loaded or to come. Without them, dyes keep the frozen frame of the
    /// gear files.
    pub fn set_dye_animations(&mut self, animations: DyeAnimations) {
        *self.fallbacks.animations.borrow_mut() = animations;
    }

    /// Gives the cross-item rules to the scene: which items broadcast which
    /// channels, and which parts show only while one is equipped. Without
    /// them, every part shows.
    pub fn set_coop(&mut self, coop: CoopTable) {
        self.coop = coop;
        self.apply_coop();
    }

    /// Shows the parts whose channels the equipped items broadcast, and
    /// hides the others.
    fn apply_coop(&mut self) {
        let broadcast: HashSet<u32> = self
            .slot_patterns
            .iter()
            .flatten()
            .flat_map(|&pattern| self.coop.broadcasts(pattern))
            .copied()
            .collect();
        for part in self.slots.iter_mut().flatten() {
            part.geometry.drawn = self
                .coop
                .needs(&part.geometry.key)
                .iter()
                .all(|channel| broadcast.contains(channel));
        }
        // The game's shaders read the same channels.
        *self.fallbacks.game.channels.borrow_mut() = broadcast;
        self.shadows_stale = true;
    }

    /// Gives the iridescence lookup (a row per iridescence id, 128 rows,
    /// across the view angle) to every part, loaded or to come. Without it,
    /// iridescent dyes are drawn as plain ones.
    pub fn set_iridescence_lookup(&mut self, lookup: &Image) {
        let texture = Rc::new(texture(&self.context, lookup, Wrapping::Repeat));
        *self.fallbacks.iridescence.borrow_mut() = Some((texture, known_rows(lookup)));
    }

    /// Puts `item`, dyed by `shader`, in `slot`; `None` empties the slot.
    ///
    /// # Panics
    /// When `slot` is not below [`SLOTS`].
    pub fn set_slot(
        &mut self,
        slot: usize,
        item: Option<&LoadedItem>,
        shader: Option<&LoadedItem>,
    ) {
        assert!(slot < SLOTS, "slot {slot} out of range");
        let shared = Upload {
            context: &self.context,
            fallbacks: &self.fallbacks,
            occlusion: self.ssao.occlusion(),
            placement: &Placement::Skinned(self.bones.clone()),
        };
        self.slots[slot] = item.map_or_else(Vec::new, |item| upload(&shared, item, shader));
        self.slot_patterns[slot] = item.map_or_else(Vec::new, |item| item.patterns.clone());
        self.apply_coop();
    }

    /// Puts `weapon`, dyed by `shader` (its own dyes without one), in the
    /// guardian's right hand; `None` empties it. Shown only while posed:
    /// the hand needs the skeleton.
    pub fn set_weapon(&mut self, weapon: Option<&LoadedItem>, shader: Option<&LoadedItem>) {
        let shared = Upload {
            context: &self.context,
            fallbacks: &self.fallbacks,
            occlusion: self.ssao.occlusion(),
            placement: &Placement::Mounted {
                mount: self.weapon_mount.clone(),
                rest: self.rest_bones.clone(),
            },
        };
        self.weapon = weapon.map_or_else(Vec::new, |weapon| upload(&shared, weapon, shader));
        self.shadows_stale = true;
    }

    /// Poses everything shown, now and later; `None` is the rest pose the
    /// armor is modeled in. Cheap: only the bone matrices change.
    pub fn set_pose(&mut self, rig: Option<&Rig>) {
        self.bones.borrow_mut().set(&self.context, rig);
        // Weapon models sit in the grip bone's axes, grip at the origin.
        self.weapon_mount.set(rig.and_then(Rig::right_grip));
        self.shadows_stale = true;
    }

    /// Rotates the camera by a drag of `dx`, `dy` pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        const RADIANS_PER_PIXEL: f32 = 0.01;
        self.orbit.yaw -= dx * RADIANS_PER_PIXEL;
        self.orbit.pitch =
            (self.orbit.pitch + dy * RADIANS_PER_PIXEL).clamp(-Orbit::MAX_PITCH, Orbit::MAX_PITCH);
    }

    /// Points the camera at everything loaded, whole in view, keeping its
    /// direction. No-op on an empty scene.
    pub fn frame(&mut self) {
        let mut aabb = AxisAlignedBoundingBox::EMPTY;
        for part in self.slots.iter().flatten() {
            aabb.expand_with_aabb(part.geometry.buffers.aabb);
        }
        if aabb.is_empty() {
            return;
        }
        let radius = aabb.size().magnitude() / 2.0;
        let half_fov = FIELD_OF_VIEW_DEGREES.to_radians() / 2.0;
        self.orbit.target = aabb.center();
        self.orbit.distance =
            (radius / half_fov.sin() * 1.1).clamp(Orbit::MIN_DISTANCE, Orbit::MAX_DISTANCE);
    }

    /// Points the camera at `point`, keeping its angle and distance.
    pub fn focus(&mut self, point: [f32; 3]) {
        self.orbit.target = point.into();
    }

    /// Moves the image on the canvas as `view` says, the camera staying
    /// where the user left it. Snapshots keep their own framing.
    pub fn set_view_shift(&mut self, view: ViewShift) {
        self.view = view;
    }

    /// The bounds of everything the camera shows, as fractions of the
    /// canvas (x, y, width, height from its top-left corner), for fitting
    /// it beside panels; `None` with nothing drawn.
    ///
    /// Drawn offscreen as a white silhouette at a small size: measuring
    /// bounds from vertices would include effects the frame never shows.
    #[must_use]
    pub fn content_frame(&mut self) -> Option<[f32; 4]> {
        const SIDE: u32 = 128;
        let viewport = self.camera.viewport();
        let (on_screen_width, on_screen_height) = (viewport.width, viewport.height);
        if on_screen_width == 0 || on_screen_height == 0 {
            return None;
        }
        let width = SIDE;
        let height = (SIDE * on_screen_height / on_screen_width).max(1);
        let color = Texture2D::new_empty::<[u8; 4]>(
            &self.context,
            width,
            height,
            Interpolation::Nearest,
            Interpolation::Nearest,
            None,
            Wrapping::ClampToEdge,
            Wrapping::ClampToEdge,
        );
        let depth = DepthTexture2D::new::<f32>(
            &self.context,
            width,
            height,
            Wrapping::ClampToEdge,
            Wrapping::ClampToEdge,
        );
        let target = RenderTarget::new(color.as_color_target(None), depth.as_depth_target());
        self.camera
            .set_viewport(Viewport::new_at_origo(width, height));
        let opaque = |part: &&GpuPart| {
            part.geometry.drawn && matches!(part.material.material_type(), MaterialType::Opaque)
        };
        let geometry = shown(&self.slots, &self.weapon, &self.weapon_mount)
            .filter(opaque)
            .map(|part| &part.geometry as &dyn Geometry);
        target
            .clear(ClearState::color_and_depth(0.0, 0.0, 0.0, 0.0, 1.0))
            .render_with_material(&Silhouette, &self.camera, geometry, &[]);
        self.camera.set_viewport(viewport);
        // Rows come back top-first, like the canvas.
        let pixels: Vec<[u8; 4]> = target.read_color();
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

    /// Where `point` showed in the last frame, as fractions of the canvas
    /// width and height from its top-left corner; `None` behind the camera.
    #[must_use]
    pub fn screen_position(&self, point: [f32; 3]) -> Option<[f32; 2]> {
        let point = Vec3::from(point);
        let in_front = (point - self.camera.position()).dot(self.camera.view_direction()) > 0.0;
        in_front.then(|| {
            let uv = self.camera.uv_coordinates_at_position(point);
            let scale = self.view.scale;
            [
                scale * uv.u + self.view.offset[0],
                scale * (1.0 - uv.v) + self.view.offset[1],
            ]
        })
    }

    /// The point under `screen` (as [`Self::screen_position`] gives it) in
    /// the last frame, on the plane through `through` facing the camera;
    /// `None` when that plane is not ahead.
    #[must_use]
    pub fn point_under(&self, [x, y]: [f32; 2], through: [f32; 3]) -> Option<[f32; 3]> {
        let origin = self.camera.position();
        let [u, v] = [
            (x - self.view.offset[0]) / self.view.scale,
            (y - self.view.offset[1]) / self.view.scale,
        ];
        let ray = self.camera.view_direction_at_uv_coordinates((u, 1.0 - v));
        let normal = self.camera.view_direction();
        let along = ray.dot(normal);
        let distance = (Vec3::from(through) - origin).dot(normal) / along;
        (along > f32::EPSILON && distance > 0.0).then(|| (origin + ray * distance).into())
    }

    /// Moves the camera closer (`factor` < 1) or farther (> 1).
    pub fn zoom(&mut self, factor: f32) {
        self.orbit.distance =
            (self.orbit.distance * factor).clamp(Orbit::MIN_DISTANCE, Orbit::MAX_DISTANCE);
    }

    /// The scene as it stands (camera included) as an opaque RGBA8 image of
    /// `width` × `height` pixels, rows top-first: `width * height * 4` bytes.
    ///
    /// Drawn offscreen, with the camera's aspect set for this size, so the
    /// canvas on screen is untouched. Works on WebGL2: an RGBA8 colour
    /// target and a 32-bit float depth target, both renderable there.
    ///
    /// # Panics
    /// When `width` or `height` is zero.
    pub fn snapshot(&mut self, width: u32, height: u32) -> Vec<u8> {
        assert!(width > 0 && height > 0, "empty snapshot");
        const K: u32 = SNAPSHOT_SUPERSAMPLING;
        let (big_width, big_height) = (width * K, height * K);
        let on_screen = self.camera.viewport();
        let view = std::mem::replace(&mut self.view, ViewShift::NONE);
        let color = Texture2D::new_empty::<[u8; 4]>(
            &self.context,
            big_width,
            big_height,
            Interpolation::Nearest,
            Interpolation::Nearest,
            None,
            Wrapping::ClampToEdge,
            Wrapping::ClampToEdge,
        );
        let depth = DepthTexture2D::new::<f32>(
            &self.context,
            big_width,
            big_height,
            Wrapping::ClampToEdge,
            Wrapping::ClampToEdge,
        );
        let target = RenderTarget::new(color.as_color_target(None), depth.as_depth_target());
        self.render(&target, big_width, big_height);
        // three-d flips rows on read, so these are already top-first.
        let big: Vec<[u8; 4]> = target.read_color();
        // The next frame on screen sets its own viewport; until then keep
        // `screen_position` and `point_under` valid.
        self.camera.set_viewport(on_screen);
        self.view = view;

        let (width, height) = (width as usize, height as usize);
        let k = K as usize;
        let row = big_width as usize;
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

    /// Draws a frame into `target`, `width` × `height` pixels.
    pub fn render(&mut self, target: &RenderTarget<'_>, width: u32, height: u32) {
        self.camera
            .set_viewport(Viewport::new_at_origo(width, height));
        let up = vec3(0.0, 1.0, 0.0);
        self.camera
            .set_view(self.orbit.eye(), self.orbit.target, up);
        let viewer = ShiftedViewer {
            camera: &self.camera,
            projection: self.view.shifted(self.camera.projection()),
        };
        if self.shadows_stale {
            self.shadows_stale = false;
            // Without a shadow map the key light still lights, unshadowed.
            let key = &mut self.lights.key;
            if key
                .generate_shadow_map(
                    SHADOW_MAP_SIZE,
                    shown(&self.slots, &self.weapon, &self.weapon_mount),
                )
                .is_err()
            {
                key.clear_shadow_map();
            }
        }
        // Translucent parts (decals, glows) neither occlude nor receive.
        let parts = shown(&self.slots, &self.weapon, &self.weapon_mount);
        let occluders = parts
            .clone()
            .filter(|part| matches!(part.material.material_type(), MaterialType::Opaque))
            .map(|part| &part.geometry as &dyn Geometry)
            .chain(std::iter::once(&self.floor.geometry as &dyn Geometry));
        self.ssao.update(
            &viewer,
            FIELD_OF_VIEW_DEGREES.to_radians(),
            self.view,
            occluders,
        );
        let lights = self.lights.all();
        let objects = parts
            .map(|part| part as &dyn three_d::Object)
            .chain(std::iter::once(&self.floor as &dyn three_d::Object));
        target
            .clear(ClearState::depth(1.0))
            .apply_screen_material(&self.backdrop, &viewer, &[])
            .render(&viewer, objects, &lights);
    }
}

#[cfg(test)]
mod tests {
    use tgx::DyeTarget;

    use super::*;

    fn part(stages: &[u8], flags: u32, shader_type: i32) -> Part {
        Part {
            index: 0,
            start_index: 0,
            index_count: 3,
            triangles: vec![0, 1, 2],
            dye: DyeTarget {
                slot: 0,
                primary: true,
                investment_decal: false,
            },
            shader_type: Some(shader_type),
            static_textures: Vec::new(),
            variant_shader_index: -1,
            flags,
            render_stages: stages.to_vec(),
            double_sided: false,
        }
    }

    #[test]
    fn alpha_clipped_parts_read_gstack_b_as_opacity_only() {
        // The hood of a hologram cloak: `gstack.b` is 0.5 there, which as a
        // glow would turn the white cloth blue.
        let hood = Shading::of(&part(&[0], 0x4008, 7));
        assert_eq!(hood, Shading::Main { alpha_clip: true });
        assert!(!hood.glows());
        assert!(Shading::of(&part(&[0], 0x4000, 7)).glows());
    }

    #[test]
    fn hologram_sheets_keep_their_glow() {
        let sheet = Shading::of(&part(&[0], 0x4008, SHADER_HOLOGRAM));
        assert_eq!(sheet, Shading::Hologram);
        assert!(sheet.glows());
        // Without the alpha clip flag a type 2 shader is plain armor.
        assert_eq!(
            Shading::of(&part(&[0], 0x4000, SHADER_HOLOGRAM)),
            Shading::Main { alpha_clip: false }
        );
    }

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

    #[test]
    fn stages_pick_the_emissive_and_decal_materials() {
        assert_eq!(
            Shading::of(&part(&[7], 0x4010, 8)),
            Shading::Emissive { alpha_clip: false }
        );
        assert_eq!(Shading::of(&part(&[1], 0x4000, 7)), Shading::Decal);
    }

    /// Where a shift puts a uv of the camera's image on the canvas (uv
    /// bottom up, as the projection sees it).
    fn image_of(view: ViewShift, uv: [f32; 2]) -> [f32; 2] {
        let clip = view.shifted(Mat4::identity())
            * three_d::vec4(2.0 * uv[0] - 1.0, 2.0 * uv[1] - 1.0, 0.0, 1.0);
        [(clip.x + 1.0) / 2.0, (clip.y + 1.0) / 2.0]
    }

    #[test]
    fn a_view_shift_moves_the_image_as_much_as_it_says() {
        let view = ViewShift {
            offset: [0.1, 0.2],
            scale: 0.5,
        };
        let shown = image_of(view, [0.3, 0.7]);
        assert!((shown[0] - (0.5 * 0.3 + 0.1)).abs() < 1e-6);
        // The canvas measures y down, the projection up.
        let screen_y = 0.5 * (1.0 - 0.7) + 0.2;
        assert!((1.0 - shown[1] - screen_y).abs() < 1e-6);
    }

    #[test]
    fn framing_centers_and_fits_the_content() {
        let content = [0.3, 0.1, 0.4, 0.8];
        let free = [0.6, 0.25, 0.4, 0.5];
        let view = ViewShift::framing(content, free);
        assert!((view.scale - 0.6).abs() < 1e-6);
        let center = image_of(view, [0.5, 0.5]);
        assert!((center[0] - 0.8).abs() < 1e-6);
        assert!((center[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn framing_never_enlarges() {
        let view = ViewShift::framing([0.4, 0.4, 0.2, 0.2], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(view, ViewShift::NONE);
    }

    #[test]
    fn a_lerp_between_shifts_ends_exactly() {
        let from = ViewShift {
            offset: [0.1, -0.2],
            scale: 0.5,
        };
        assert_eq!(from.lerp(ViewShift::NONE, 0.0), from);
        assert_eq!(from.lerp(ViewShift::NONE, 1.0), ViewShift::NONE);
        assert!((from.lerp(ViewShift::NONE, 0.5).scale - 0.75).abs() < 1e-6);
    }
}
