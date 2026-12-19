//! Dyes of a gear file and their resolution against a shader. Port of
//! `buildDestiny2MaterialProperties`, `getDyeChannelHash` and
//! `TGXMLoader.resolveGearDyes` / `processGearDyes`, armor only.

mod animation;
mod definition;
mod destiny1;
mod material;
mod resolve;

pub(crate) use self::destiny1::Destiny1Dye;
pub use self::{
    animation::{DyeAnimations, DyeProgram},
    definition::{Dye, DyeTextures, TextureRef},
    destiny1::Destiny1MaterialProperties,
    material::{DyeLayer, Layer, MaterialProperties},
    resolve::{ARMOR_CHANNELS, DyeSource, resolve_dyes},
};
