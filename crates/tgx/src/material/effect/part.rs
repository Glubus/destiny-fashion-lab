//! One part's game material: its pass, textures, constants and the host its program runs in.

use super::super::tfx::{Host, Program, V4};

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
    pub(super) constants: Vec<V4>,
    pub(super) program: Option<Program>,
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
