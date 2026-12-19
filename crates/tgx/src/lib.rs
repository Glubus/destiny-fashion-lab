//! Reads Destiny 2 TGXM containers and decodes the render geometry they hold.
//! Destiny 1 armor, in the same formats, is read too when asked ([`Game`]).
//!
//! Port of the parsing half of [tgxm-loader](https://github.com/SolUnshadowed/tgxm-loader)
//! (GPL-3.0). No I/O and no rendering: callers download the files and hand
//! the bytes over.
//!
//! - [`Container`] splits a `.tgxm` file into its named files.
//! - [`RenderMetadata`] is the `render_metadata.js` file of a geometry container.
//! - [`decode_geometry`] turns a geometry container into [`Mesh`]es: vertex
//!   attributes plus triangle lists for the parts worth rendering.
//! - [`GearAsset`] and [`Gear`] pick the files and geometries of an item for
//!   a body type; [`resolve_dyes`] picks the dye of each armor channel.
//! - [`Skeleton`] and [`Clip`] read the guardian rig and its animations.
//!
//! Every position, normal, tangent and bone transform is converted from
//! Bungie's Z-up axes to Y up: Bungie's `(x, y, z)` is stored as `(y, z, x)`.

/// The game of an item's files: always given, never guessed from the data.
pub use dfl_types::game::Game;

mod axes;
mod container;
mod error;
mod gear;
mod geometry;
mod io;
mod material;
mod rig;

pub use self::{
    container::{Container, File},
    error::Error,
    gear::{
        Arrangement, ArtContentSet, Body, Content, CoopTable, Files, Gear, GearAsset, GearSet,
        HOOD_TOP, IndexSet, PartKey, Pattern, Region, removes_hood,
    },
    geometry::{
        BoundingVolume, BufferData, DEFAULT_RENDER_STAGES, DecodeOptions, DyeTarget,
        IndexBufferData, LayoutDefinition, LayoutElement, LayoutFormat, Lod, LodCategory, Mesh,
        Part, Plate, RenderMeshData, RenderMetadata, RenderModel, ShaderData, Skin, StagePartData,
        TexturePlacement, TexturePlate, Vertices, decode_geometry,
    },
    material::dye::{
        ARMOR_CHANNELS, Destiny1MaterialProperties, Dye, DyeAnimations, DyeLayer, DyeProgram,
        DyeSource, DyeTextures, Layer, MaterialProperties, TextureRef, resolve_dyes,
    },
    material::effect::{
        DYE_CONSTANTS, Effect, EffectStage, EffectTable, EffectTexture, dye_constants,
    },
    rig::{Bone, Clip, FRAME_RATE, Local, Skeleton},
};
