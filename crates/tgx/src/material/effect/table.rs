//! `EffectTable`: the parsed table and its lookups.

use std::collections::HashMap;

use super::super::tfx::{Program, V4};
use super::part::{Effect, EffectStage, EffectTexture};
use super::reader::{Reader, index};
use crate::{Error, PartKey, io::bytes::u32_at};

pub(super) const MAGIC: &[u8; 4] = b"D2FX";
pub(super) const VERSION: u32 = 1;
const PART_HEADER_LEN: usize = 22;
pub(super) const STAGE_OPAQUE: u8 = 0;
pub(super) const STAGE_TRANSPARENT: u8 = 7;
/// The detail normal remap of most dyes: the table lists the others.
pub(super) const USUAL_DETAIL_NORMAL_REMAP: V4 = [1.992_187_5, -1.0, 0.4, 0.0];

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
