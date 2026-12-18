//! The game's own materials of gear parts ([`tgx::EffectTable`]): their
//! pixel shaders, translated from DXBC, run with the inputs, constant
//! buffers and textures the game gives them. What an opaque one writes is
//! the game's G-buffer, decoded and lit by the studio like the other parts;
//! a transparent one blends its color, premultiplied, over the scene.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use tgx::{Effect, EffectStage, EffectTable};
use three_d::{
    Blend, BlendEquationType, BlendMultiplierType, ColorMapping, Cull, DepthTest, EffectMaterialId,
    Light, Material, MaterialType, Program, RenderStates, Texture2D, Texture2DArray, ToneMapping,
    Vec4, Viewer, WriteMask, lights_shader_source,
};

use crate::render::effects::ssao::{SharedOcclusion, use_occlusion};
use crate::render::textures::{dye::DyeSet, fallbacks::SharedLookup};

/// Material ids of the game's shaders: two per shader (opaque, then
/// transparent) from here, below three-d's reserved range.
const GAME_MATERIAL_ID: u16 = 0x1000;
/// Constant buffer slots the viewer fills: the material's own, the dyes'
/// and the view's.
const MATERIAL_CONSTANTS: u8 = 0;
const DYE_SLOT: u8 = 7;
const TRANSPARENT_SLOT: u8 = 8;
const VIEW_SLOT: u8 = 12;
const FRAME_SLOT: u8 = 13;
/// `cb8` row the transparent shaders (only) scale their color by.
const TRANSPARENT_SCALE_ROW: usize = 7;
/// That scale, gray: undoes [`EXPOSURE`], the blended colors being already
/// lit (Abyss, Inverted's streaks and Valkyrie's Descent's fire then match
/// their screenshots).
const TRANSPARENT_SCALE: f32 = 1.0 / EXPOSURE;
/// `cb12` rows: the camera position (two of them) and the target size.
const VIEW_CAMERA: usize = 7;
const VIEW_TARGET_SIZE: usize = 12;
const VIEW_CAMERA_AGAIN: usize = 14;
/// `cb13` row of the exposure (x, times w).
const FRAME_EXPOSURE: usize = 1;
/// The game's exposure of HDR glows (its frame constants, not the
/// materials'), matched by eye to the items' screenshots (Abyss,
/// Inverted's cracks).
const EXPOSURE: f32 = 4.0;
/// Registers of the engine's sRGB textures: the diffuse plate (t0) and the
/// detail diffuse of each dye channel (t4, t6, t8).
const ENGINE_SRGB: u32 = 1 | 1 << 4 | 1 << 6 | 1 << 8;
/// Texture units a fragment program may use besides a game shader's own:
/// the plate and detail arrays, the studio's lights (three for the ambient
/// light, the key light's shadow map), the occlusion and the iridescence.
const HOST_SAMPLERS: usize = 2 + 4 + 2;
/// Texture units WebGL2 guarantees a fragment program.
const MAX_SAMPLERS: usize = 16;

/// Premultiplied alpha blending, keeping the target's alpha (the canvas is
/// opaque).
const PREMULTIPLIED: Blend = Blend::Enabled {
    source_rgb_multiplier: BlendMultiplierType::One,
    source_alpha_multiplier: BlendMultiplierType::Zero,
    destination_rgb_multiplier: BlendMultiplierType::OneMinusSrcAlpha,
    destination_alpha_multiplier: BlendMultiplierType::One,
    rgb_equation: BlendEquationType::Add,
    alpha_equation: BlendEquationType::Add,
};

/// A translated shader and what its source declares.
pub(crate) struct GameShader {
    index: usize,
    source: Rc<str>,
    /// `(slot, length)` of each constant buffer.
    constant_buffers: Vec<(u8, usize)>,
    /// Registers of its own textures (`tN`).
    textures: Vec<u8>,
}

impl GameShader {
    fn new(index: usize, source: &str) -> Self {
        let mut constant_buffers = Vec::new();
        let mut textures = Vec::new();
        for line in source.lines() {
            if let Some(rest) = line.strip_prefix("uniform vec4 cb")
                && let Some((slot, rest)) = rest.split_once('[')
                && let Some((len, _)) = rest.split_once(']')
                && let (Ok(slot), Ok(len)) = (slot.parse(), len.parse())
            {
                constant_buffers.push((slot, len));
            } else if let Some(rest) = line.strip_prefix("uniform sampler2D t")
                && let Ok(register) = rest.trim_end_matches(';').parse()
            {
                textures.push(register);
            }
        }
        Self {
            index,
            source: source.into(),
            constant_buffers,
            textures,
        }
    }

    /// Whether its program fits WebGL2's texture units with the host's.
    fn fits(&self) -> bool {
        self.textures.len() + HOST_SAMPLERS <= MAX_SAMPLERS
    }
}

/// What every game material of a scene shares: the effect table, the
/// shaders parsed so far, the clock and the channels the equipped items
/// set.
#[derive(Default)]
pub(crate) struct GameShared {
    table: RefCell<Rc<EffectTable>>,
    shaders: RefCell<HashMap<usize, Rc<GameShader>>>,
    /// Object channels the equipped items broadcast.
    pub(crate) channels: RefCell<HashSet<u32>>,
}

impl GameShared {
    pub(crate) fn set_table(&self, table: Rc<EffectTable>) {
        *self.table.borrow_mut() = table;
        self.shaders.borrow_mut().clear();
    }

    pub(crate) fn table(&self) -> Rc<EffectTable> {
        self.table.borrow().clone()
    }

    /// Shader `index` of the table, parsed once; `None` when its program
    /// would not fit WebGL2.
    fn shader(&self, index: usize) -> Option<Rc<GameShader>> {
        let shader = self
            .shaders
            .borrow_mut()
            .entry(index)
            .or_insert_with(|| Rc::new(GameShader::new(index, self.table.borrow().source(index))))
            .clone();
        shader.fits().then_some(shader)
    }
}

/// The game material of one part in one pass.
pub(crate) struct GameMaterial {
    shader: Rc<GameShader>,
    effect: Effect,
    /// Own textures by register, unbound ones black.
    textures: Vec<(u8, Rc<Texture2D>)>,
    /// Bit N: register tN holds sRGB data.
    srgb: u32,
    plates: Rc<Texture2DArray>,
    dyes: Rc<DyeSet>,
    shared: Rc<GameShared>,
    clock: Rc<Cell<f32>>,
    iridescence: SharedLookup,
    occlusion: SharedOcclusion,
    black: Rc<Texture2D>,
    double_sided: bool,
    /// The material constants of the last draw, reused.
    constants: RefCell<Vec<[f32; 4]>>,
}

/// What a game material needs besides its effect.
pub(crate) struct GameInputs<'a> {
    pub(crate) shared: &'a Rc<GameShared>,
    pub(crate) plates: &'a Rc<Texture2DArray>,
    pub(crate) dyes: &'a Rc<DyeSet>,
    pub(crate) clock: &'a Rc<Cell<f32>>,
    pub(crate) iridescence: &'a SharedLookup,
    pub(crate) occlusion: &'a SharedOcclusion,
    pub(crate) black: &'a Rc<Texture2D>,
    pub(crate) double_sided: bool,
}

impl GameMaterial {
    /// The material of `effect`, its textures in the order of the part's
    /// static textures (`textures`); `None` when the shader does not fit
    /// WebGL2 or the part names fewer textures than the effect binds.
    pub(crate) fn new(
        inputs: GameInputs<'_>,
        effect: &Effect,
        textures: &[Option<Rc<Texture2D>>],
    ) -> Option<Self> {
        let shader = inputs.shared.shader(effect.shader)?;
        if textures.len() < effect.textures.len() {
            return None;
        }
        let mut srgb = ENGINE_SRGB;
        let mut own = Vec::with_capacity(shader.textures.len());
        for &register in &shader.textures {
            let bound = effect
                .textures
                .iter()
                .zip(textures)
                .find(|(t, _)| t.register == register);
            if let Some((t, _)) = bound {
                // The effect's texture replaces the engine's.
                srgb &= !(1 << register);
                if t.srgb {
                    srgb |= 1 << register;
                }
            }
            let texture = bound
                .and_then(|(_, texture)| texture.clone())
                .unwrap_or_else(|| inputs.black.clone());
            own.push((register, texture));
        }
        Some(Self {
            shader,
            effect: effect.clone(),
            textures: own,
            srgb,
            plates: inputs.plates.clone(),
            dyes: inputs.dyes.clone(),
            shared: inputs.shared.clone(),
            clock: inputs.clock.clone(),
            iridescence: inputs.iridescence.clone(),
            occlusion: inputs.occlusion.clone(),
            black: inputs.black.clone(),
            double_sided: inputs.double_sided,
            constants: RefCell::default(),
        })
    }

    pub(crate) fn stage(&self) -> EffectStage {
        self.effect.stage
    }

    /// Whether it moves by itself: its program or its dyes.
    pub(crate) fn animated(&self) -> bool {
        self.effect.animated() || self.dyes.animated()
    }

    fn transparent(&self) -> bool {
        self.effect.stage == EffectStage::Transparent
    }

    /// The constant buffers of a draw seen by `viewer`.
    fn use_constant_buffers(&self, program: &Program, viewer: &dyn Viewer) {
        let time = self.clock.get();
        let camera = bungie(viewer.position().into());
        let viewport = viewer.viewport();
        #[expect(clippy::cast_precision_loss, reason = "a viewport side")]
        let (width, height) = (viewport.width as f32, viewport.height as f32);
        for &(slot, len) in &self.shader.constant_buffers {
            let name = format!("cb{slot}");
            if !program.requires_uniform(&name) {
                continue;
            }
            let mut values = vec![[0.0; 4]; len];
            match slot {
                MATERIAL_CONSTANTS => {
                    let mut constants = self.constants.borrow_mut();
                    let channels = self.shared.channels.borrow();
                    self.effect.constants(
                        time,
                        |channel| channels.contains(&channel),
                        &mut constants,
                    );
                    let n = len.min(constants.len());
                    values[..n].copy_from_slice(&constants[..n]);
                }
                DYE_SLOT => {
                    let dyes = self.dyes.dye_constants(time);
                    let n = len.min(dyes.len());
                    values[..n].copy_from_slice(&dyes[..n]);
                }
                VIEW_SLOT => {
                    for row in [VIEW_CAMERA, VIEW_CAMERA_AGAIN] {
                        if let Some(value) = values.get_mut(row) {
                            *value = [camera[0], camera[1], camera[2], 1.0];
                        }
                    }
                    if let Some(value) = values.get_mut(VIEW_TARGET_SIZE) {
                        *value = [width, height, 1.0 / width, 1.0 / height];
                    }
                }
                FRAME_SLOT => {
                    if let Some(value) = values.get_mut(FRAME_EXPOSURE) {
                        *value = [EXPOSURE, 0.0, 0.0, 1.0];
                    }
                }
                TRANSPARENT_SLOT => {
                    if let Some(value) = values.get_mut(TRANSPARENT_SCALE_ROW) {
                        let scale = TRANSPARENT_SCALE;
                        *value = [scale, scale, scale, 1.0];
                    }
                }
                _ => {}
            }
            let values: Vec<Vec4> = values.into_iter().map(Vec4::from).collect();
            program.use_uniform_array(&name, &values);
        }
    }
}

/// Bungie's axes (Z up) of a point of the viewer (Y up).
fn bungie([x, y, z]: [f32; 3]) -> [f32; 3] {
    [z, x, y]
}

impl Material for GameMaterial {
    fn fragment_shader_source(&self, lights: &[&dyn Light]) -> String {
        let mut source = if self.transparent() {
            String::new()
        } else {
            lights_shader_source(lights)
        };
        source.push_str(ToneMapping::fragment_shader_source());
        source.push_str(ColorMapping::fragment_shader_source());
        source.push_str(include_str!("../../shaders/game_host.frag"));
        source.push_str(&self.shader.source);
        source.push_str(if self.transparent() {
            include_str!("../../shaders/game_transparent.frag")
        } else {
            include_str!("../../shaders/game_opaque.frag")
        });
        source
    }

    fn id(&self) -> EffectMaterialId {
        let index = u16::try_from(self.shader.index).expect("a table has fewer shaders");
        EffectMaterialId(GAME_MATERIAL_ID + index * 2 + u16::from(self.transparent()))
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, lights: &[&dyn Light]) {
        viewer.tone_mapping().use_uniforms(program);
        viewer.color_mapping().use_uniforms(program);
        program.use_uniform_if_required("cameraPosition", viewer.position());
        if !self.transparent() {
            for (i, light) in lights.iter().enumerate() {
                light.use_uniforms(program, u32::try_from(i).expect("few lights"));
            }
            use_occlusion(program, &self.occlusion);
            program.use_uniform_if_required("gameExposure", EXPOSURE);
            let lookup = self.iridescence.borrow();
            match &*lookup {
                Some((texture, rows)) => {
                    program.use_uniform_if_required("useIridescence", 1);
                    if program.requires_uniform("iridescenceRows") {
                        program.use_uniform_array("iridescenceRows", rows);
                    }
                    if program.requires_uniform("iridescenceLookup") {
                        program.use_texture("iridescenceLookup", texture);
                    }
                }
                None => {
                    program.use_uniform_if_required("useIridescence", 0);
                    if program.requires_uniform("iridescenceLookup") {
                        program.use_texture("iridescenceLookup", &self.black);
                    }
                }
            }
        }
        program.use_uniform_if_required("gameSrgb", self.srgb);
        if program.requires_uniform("gamePlates") {
            program.use_texture_array("gamePlates", &self.plates);
        }
        if program.requires_uniform("gameDetails")
            && let Some(details) = self.dyes.detail_array()
        {
            program.use_texture_array("gameDetails", details);
        }
        for (register, texture) in &self.textures {
            let name = format!("t{register}");
            if program.requires_uniform(&name) {
                program.use_texture(&name, texture);
            }
        }
        self.use_constant_buffers(program, viewer);
    }

    fn render_states(&self) -> RenderStates {
        let cull = if self.double_sided {
            Cull::None
        } else {
            Cull::Back
        };
        if self.transparent() {
            RenderStates {
                cull,
                depth_test: DepthTest::LessOrEqual,
                write_mask: WriteMask::COLOR,
                blend: PREMULTIPLIED,
            }
        } else {
            RenderStates {
                cull,
                ..Default::default()
            }
        }
    }

    fn material_type(&self) -> MaterialType {
        if self.transparent() {
            MaterialType::Transparent
        } else {
            MaterialType::Opaque
        }
    }
}
