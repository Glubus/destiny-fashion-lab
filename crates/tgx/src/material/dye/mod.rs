//! Dyes of a gear file and their resolution against a shader. Port of
//! `buildDestiny2MaterialProperties`, `getDyeChannelHash` and
//! `TGXMLoader.resolveGearDyes` / `processGearDyes`, armor only.

mod animation;
mod definition;
mod material;
mod resolve;

pub use self::{
    animation::{DyeAnimations, DyeProgram},
    definition::{Dye, DyeTextures, TextureRef},
    material::{DyeLayer, Layer, MaterialProperties},
    resolve::{ARMOR_CHANNELS, DyeSource, resolve_dyes},
};
