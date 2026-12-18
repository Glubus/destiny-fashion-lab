//! The game's own materials of gear parts: their pixel shaders, translated
//! from DXBC to GLSL ES offline, with each part's textures, constant
//! buffer and TFX program. The TGX files only name the textures.
//!
//! A table comes in a binary file extracted from the game:
//!
//! ```text
//! "D2FX", u32 version (1)
//! u32 count, then per shader: u32 DXBC tag, u32 length, GLSL source
//! u32 count, then per part:
//!     u32 pattern, u32 start index, u32 index count,
//!     u8 stage, u8 texture count, u16 shader index,
//!     u16 constant count, u16 code length, u16 program constant count,
//!     per texture: u8 register, u8 flags (bit 0: sRGB),
//!     constants (4 × f32 each), code, program constants (4 × f32 each)
//! u32 count, then per dye: u32 investment hash, 4 × f32
//! ```
//!
//! all little endian. The textures come in the order of the part's
//! [`crate::Part::static_textures`].
//!
//! A shader reads its material constants from `cb0`, the dyes of the
//! item from `cb7` ([`dye_constants`]) and the view from `cb12` and
//! `cb13`; texture register `tN` is the effect texture of that register,
//! the item's plates below 4 and the dyes' detail textures from 4 to 9.

use std::collections::HashMap;

use super::tfx::{Host, Program, V4};
use crate::{
    ARMOR_CHANNELS, Error, MaterialProperties, PartKey,
    io::bytes::{slice, u32_at},
};

const MAGIC: &[u8; 4] = b"D2FX";
const VERSION: u32 = 1;
const PART_HEADER_LEN: usize = 22;
const STAGE_OPAQUE: u8 = 0;
const STAGE_TRANSPARENT: u8 = 7;
/// The detail normal remap of most dyes: the table lists the others.
const USUAL_DETAIL_NORMAL_REMAP: V4 = [1.992_187_5, -1.0, 0.4, 0.0];
/// Vec4 per armor channel at the start of `cb7`: its dye's detail
/// transforms (diffuse, normal) and detail normal remap.
const CHANNEL_CONSTANTS: usize = 3;
/// Vec4 per dye layer in `cb7`: the material properties from the albedo
/// tint to the worn material parameters.
const LAYER_CONSTANTS: usize = 9;
/// Length of `cb7`.
pub const DYE_CONSTANTS: usize = ARMOR_CHANNELS * (CHANNEL_CONSTANTS + 2 * LAYER_CONSTANTS);

/// The pass a part's game material draws in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectStage {
    /// Into the G-buffer: albedo, normal and smoothness, metalness and
    /// emission, lit afterwards.
    Opaque,
    /// Blended over the scene, already lit; premultiplied by its alpha.
    Transparent,
}

/// A texture register of an effect, bound to the part's static texture of
/// the same position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectTexture {
    /// The `tN` of the shader.
    pub register: u8,
    /// Whether the game stores it in sRGB (the shader reads it linear).
    pub srgb: bool,
}

/// The game material of one part in one pass.
#[derive(Debug, Clone)]
pub struct Effect {
    /// The pass it draws in.
    pub stage: EffectStage,
    /// Index of its shader ([`EffectTable::source`]).
    pub shader: usize,
    /// Its textures, in the order of the part's static textures.
    pub textures: Vec<EffectTexture>,
    constants: Vec<V4>,
    program: Option<Program>,
}

impl Effect {
    /// Whether its constants move with time.
    #[must_use]
    pub fn animated(&self) -> bool {
        self.program.as_ref().is_some_and(Program::reads_clock)
    }

    /// Writes its constant buffer (`cb0`) at `time` seconds of game time
    /// into `out`; `channel_set` says which object channels the equipped
    /// items set (read as one, the others as zero).
    pub fn constants(&self, time: f32, channel_set: impl Fn(u32) -> bool, out: &mut Vec<V4>) {
        out.clear();
        out.extend_from_slice(&self.constants);
        if let Some(program) = &self.program {
            program.run(&mut EffectHost {
                time,
                channel_set,
                constants: out,
            });
        }
    }
}

/// A material program's view of the game: its outputs are the constant
/// buffer.
struct EffectHost<'a, F> {
    time: f32,
    channel_set: F,
    constants: &'a mut Vec<V4>,
}

impl<F: Fn(u32) -> bool> Host for EffectHost<'_, F> {
    fn time(&self) -> f32 {
        self.time
    }

    fn object_channel(&self, channel: u32) -> V4 {
        [f32::from(u8::from((self.channel_set)(channel))); 4]
    }

    fn output(&mut self, slot: u8, value: V4) {
        if let Some(out) = self.constants.get_mut(usize::from(slot)) {
            *out = value;
        }
    }

    fn read_output(&self, slot: u8) -> V4 {
        self.constants
            .get(usize::from(slot))
            .copied()
            .unwrap_or_default()
    }
}

/// The game materials of gear parts, by part.
#[derive(Debug, Clone, Default)]
pub struct EffectTable {
    sources: Vec<String>,
    effects: HashMap<PartKey, Vec<Effect>>,
    detail_normal_remaps: HashMap<u32, V4>,
}

impl EffectTable {
    /// Reads a table (see the module docs). A part whose program the VM
    /// cannot run is left out.
    ///
    /// # Errors
    /// [`Error::Truncated`] when the bytes end early, [`Error::Effect`] for
    /// a bad header, a shader that is not UTF-8 or a part naming a shader
    /// the table lacks.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4, "effect magic")? != MAGIC {
            return Err(Error::Effect("not an effect table"));
        }
        if r.u32("effect version")? != VERSION {
            return Err(Error::Effect("unknown version"));
        }
        let shader_count = r.count("effect shader count")?;
        let mut sources = Vec::with_capacity(shader_count);
        for _ in 0..shader_count {
            let _tag = r.u32("effect shader tag")?;
            let len = r.count("effect shader length")?;
            let source = std::str::from_utf8(r.take(len, "effect shader")?)
                .map_err(|_| Error::Effect("shader is not UTF-8"))?;
            sources.push(source.to_owned());
        }
        let part_count = r.count("effect part count")?;
        let mut effects: HashMap<PartKey, Vec<Effect>> = HashMap::new();
        for _ in 0..part_count {
            let header = r.take(PART_HEADER_LEN, "effect part")?;
            let u16_at = |at: usize| usize::from(u16::from_le_bytes([header[at], header[at + 1]]));
            let key = PartKey {
                pattern: u32_at(header, 0),
                start_index: index(u32_at(header, 4))?,
                index_count: index(u32_at(header, 8))?,
            };
            let (stage, texture_count, shader) = (header[12], usize::from(header[13]), u16_at(14));
            let (constant_count, code_len, program_constant_count) =
                (u16_at(16), u16_at(18), u16_at(20));
            if shader >= sources.len() {
                return Err(Error::Effect("part names a missing shader"));
            }
            let textures = r
                .take(texture_count * 2, "effect textures")?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[register, flags]| EffectTexture {
                    register,
                    srgb: flags & 1 != 0,
                })
                .collect();
            let constants = r.vec4s(constant_count, "effect constants")?;
            let code: Box<[u8]> = r.take(code_len, "effect program")?.into();
            let program_constants = r.vec4s(program_constant_count, "effect program constants")?;
            let stage = match stage {
                STAGE_OPAQUE => EffectStage::Opaque,
                STAGE_TRANSPARENT => EffectStage::Transparent,
                _ => continue,
            };
            let program = if code.is_empty() {
                None
            } else {
                match Program::new(code, program_constants.into()) {
                    Ok(program) => Some(program),
                    Err(_) => continue,
                }
            };
            effects.entry(key).or_default().push(Effect {
                stage,
                shader,
                textures,
                constants,
                program,
            });
        }
        let remap_count = r.count("dye remap count")?;
        let mut detail_normal_remaps = HashMap::with_capacity(remap_count);
        for _ in 0..remap_count {
            let hash = r.u32("dye remap hash")?;
            let remap = r.vec4s(1, "dye remap")?[0];
            detail_normal_remaps.insert(hash, remap);
        }
        Ok(Self {
            sources,
            effects,
            detail_normal_remaps,
        })
    }

    /// The game materials of part `key`, one per pass it draws in.
    #[must_use]
    pub fn effects(&self, key: &PartKey) -> &[Effect] {
        self.effects.get(key).map_or(&[], Vec::as_slice)
    }

    /// The GLSL of shader `index` ([`Effect::shader`]): uniform
    /// declarations, then `void game_pixel()`.
    #[must_use]
    pub fn source(&self, index: usize) -> &str {
        &self.sources[index]
    }

    /// Number of shaders.
    #[must_use]
    pub fn shader_count(&self) -> usize {
        self.sources.len()
    }

    /// The detail normal remap (slot 2 of the dye constant buffer, which
    /// the gear files lack) of the dye of investment hash `hash`.
    #[must_use]
    pub fn detail_normal_remap(&self, hash: u32) -> V4 {
        self.detail_normal_remaps
            .get(&hash)
            .copied()
            .unwrap_or(USUAL_DETAIL_NORMAL_REMAP)
    }
}

/// The dye constant buffer of the gear shaders (`cb7`): per armor channel,
/// its dye's detail transforms and detail normal remap, then per dye layer
/// (armor primary, armor secondary, cloth…) its material properties from
/// the albedo tint on. A channel without a dye is zero.
#[must_use]
pub fn dye_constants(
    dyes: [Option<(&MaterialProperties, V4)>; ARMOR_CHANNELS],
) -> [V4; DYE_CONSTANTS] {
    let mut out = [[0.0; 4]; DYE_CONSTANTS];
    for (channel, dye) in dyes.iter().enumerate() {
        let Some((properties, remap)) = dye else {
            continue;
        };
        let head = channel * CHANNEL_CONSTANTS;
        out[head] = properties.detail_diffuse_transform;
        out[head + 1] = properties.detail_normal_transform;
        out[head + 2] = *remap;
        for layer in 0..2 {
            let base = ARMOR_CHANNELS * CHANNEL_CONSTANTS + (channel * 2 + layer) * LAYER_CONSTANTS;
            for k in 0..LAYER_CONSTANTS {
                let slot = u8::try_from(CHANNEL_CONSTANTS + layer * LAYER_CONSTANTS + k)
                    .expect("dye slots fit a byte");
                out[base + k] = properties.slot(slot).unwrap_or_default();
            }
        }
    }
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize, what: &'static str) -> Result<&'a [u8], Error> {
        let taken = slice(self.bytes, self.at, len, what)?;
        self.at += len;
        Ok(taken)
    }

    fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        Ok(u32_at(self.take(4, what)?, 0))
    }

    fn count(&mut self, what: &'static str) -> Result<usize, Error> {
        index(self.u32(what)?)
    }

    fn vec4s(&mut self, count: usize, what: &'static str) -> Result<Vec<V4>, Error> {
        let len = count
            .checked_mul(16)
            .ok_or(Error::Effect("vector count overflows"))?;
        Ok(self
            .take(len, what)?
            .as_chunks::<16>()
            .0
            .iter()
            .map(|c| {
                let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
                [f(0), f(4), f(8), f(12)]
            })
            .collect())
    }
}

fn index(value: u32) -> Result<usize, Error> {
    usize::try_from(value).map_err(|_| Error::Effect("value does not fit an index"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Part<'a> {
        key: [u32; 3],
        stage: u8,
        textures: &'a [[u8; 2]],
        constants: &'a [V4],
        code: &'a [u8],
        program_constants: &'a [V4],
    }

    fn table(sources: &[&str], parts: &[Part<'_>], remaps: &[(u32, V4)]) -> Vec<u8> {
        let floats = |v: &[V4]| {
            v.iter()
                .flatten()
                .flat_map(|f| f.to_le_bytes())
                .collect::<Vec<_>>()
        };
        let len16 = |n: usize| u16::try_from(n).unwrap().to_le_bytes();
        let mut out = MAGIC.to_vec();
        out.extend(VERSION.to_le_bytes());
        out.extend(u32::try_from(sources.len()).unwrap().to_le_bytes());
        for source in sources {
            out.extend(0x80F8_041D_u32.to_le_bytes());
            out.extend(u32::try_from(source.len()).unwrap().to_le_bytes());
            out.extend(source.as_bytes());
        }
        out.extend(u32::try_from(parts.len()).unwrap().to_le_bytes());
        for part in parts {
            out.extend(part.key.iter().flat_map(|v| v.to_le_bytes()));
            out.extend([part.stage, u8::try_from(part.textures.len()).unwrap()]);
            out.extend(0_u16.to_le_bytes());
            out.extend(len16(part.constants.len()));
            out.extend(len16(part.code.len()));
            out.extend(len16(part.program_constants.len()));
            out.extend(part.textures.iter().flatten());
            out.extend(floats(part.constants));
            out.extend(part.code);
            out.extend(floats(part.program_constants));
        }
        out.extend(u32::try_from(remaps.len()).unwrap().to_le_bytes());
        for (hash, remap) in remaps {
            out.extend(hash.to_le_bytes());
            out.extend(floats(&[*remap]));
        }
        out
    }

    const KEY: PartKey = PartKey {
        pattern: 7,
        start_index: 12,
        index_count: 30,
    };

    #[test]
    fn a_program_writes_the_constants_from_the_clock_and_the_channels() {
        // cb0[1] = frac(time) * channel 0xc9ad2b80; cb0[0] stays static.
        let code = [
            0x4a, 0x01, 0x00, 0x1d, 0x5c, 0xc9, 0xad, 0x2b, 0x80, 0x03, 0x52, 0x01,
        ];
        let part = Part {
            key: [7, 12, 30],
            stage: STAGE_TRANSPARENT,
            textures: &[[10, 1], [11, 0]],
            constants: &[[2.0; 4], [9.0; 4]],
            code: &code,
            program_constants: &[],
        };
        let table = EffectTable::parse(&table(&["void game_pixel() {}"], &[part], &[])).unwrap();
        let [effect] = table.effects(&KEY) else {
            panic!("one effect")
        };
        assert_eq!(effect.stage, EffectStage::Transparent);
        assert_eq!(table.source(effect.shader), "void game_pixel() {}");
        assert_eq!(
            effect.textures,
            [
                EffectTexture {
                    register: 10,
                    srgb: true
                },
                EffectTexture {
                    register: 11,
                    srgb: false
                }
            ]
        );
        let mut constants = Vec::new();
        effect.constants(2.25, |channel| channel == 0xc9ad_2b80, &mut constants);
        assert_eq!(constants, [[2.0; 4], [0.25; 4]]);
        effect.constants(2.25, |_| false, &mut constants);
        assert_eq!(constants, [[2.0; 4], [0.0; 4]]);
        assert!(effect.animated());
    }

    #[test]
    fn global_channels_are_full() {
        // cb0[0] = global channel 7.
        let part = Part {
            key: [7, 12, 30],
            stage: STAGE_OPAQUE,
            textures: &[],
            constants: &[[0.0; 4]],
            code: &[0x5d, 0x07, 0x52, 0x00],
            program_constants: &[],
        };
        let table = EffectTable::parse(&table(&[""], &[part], &[])).unwrap();
        let [effect] = table.effects(&KEY) else {
            panic!("one effect")
        };
        let mut constants = Vec::new();
        effect.constants(0.0, |_| false, &mut constants);
        assert_eq!(constants, [[1.0; 4]]);
    }

    #[test]
    fn constant_programs_do_not_animate() {
        // cb0[0] = constant 0, whatever the time.
        let part = Part {
            key: [7, 12, 30],
            stage: STAGE_OPAQUE,
            textures: &[],
            constants: &[[0.0; 4]],
            code: &[0x42, 0x00, 0x52, 0x00],
            program_constants: &[[3.0; 4]],
        };
        let table = EffectTable::parse(&table(&[""], &[part], &[])).unwrap();
        let [effect] = table.effects(&KEY) else {
            panic!("one effect")
        };
        assert!(!effect.animated());
    }

    #[test]
    fn parts_the_vm_cannot_run_are_left_out() {
        // 0x60 reads a texture's size, which the VM does not know.
        let unknown = Part {
            key: [7, 12, 30],
            stage: STAGE_OPAQUE,
            textures: &[],
            constants: &[],
            code: &[0x60, 0x00, 0x00, 0x52, 0x00],
            program_constants: &[],
        };
        let table = EffectTable::parse(&table(&[""], &[unknown], &[])).unwrap();
        assert!(table.effects(&KEY).is_empty());
    }

    #[test]
    fn dyes_fill_their_channels_and_layers() {
        let mut properties = MaterialProperties {
            detail_diffuse_transform: [1.0; 4],
            ..MaterialProperties::default()
        };
        properties.primary_albedo_tint = [3.0; 4];
        properties.secondary_worn_material_parameters = [4.0; 4];
        let remap = [5.0; 4];
        let constants = dye_constants([None, Some((&properties, remap)), None]);
        // Cloth: channel 1, layers 2 and 3.
        assert_eq!(constants[3], [1.0; 4]);
        assert_eq!(constants[5], remap);
        assert_eq!(constants[9 + 2 * 9], [3.0; 4]);
        assert_eq!(constants[9 + 3 * 9 + 8], [4.0; 4]);
        assert_eq!(constants[0], [0.0; 4]);
    }

    #[test]
    fn dyes_without_a_listed_remap_get_the_usual_one() {
        let table = EffectTable::parse(&table(&[], &[], &[(42, [6.0; 4])])).unwrap();
        assert_eq!(table.detail_normal_remap(42), [6.0; 4]);
        assert_eq!(table.detail_normal_remap(43), USUAL_DETAIL_NORMAL_REMAP);
    }

    #[test]
    fn rejects_truncated_and_foreign_tables() {
        let bytes = table(&["x"], &[], &[]);
        assert!(matches!(
            EffectTable::parse(&bytes[..bytes.len() - 1]),
            Err(Error::Truncated { .. })
        ));
        assert!(matches!(
            EffectTable::parse(b"D2CP\x01\0\0\0"),
            Err(Error::Effect(_))
        ));
    }
}
