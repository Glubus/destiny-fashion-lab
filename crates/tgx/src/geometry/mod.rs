//! Geometry decoding: render metadata, vertices, skin and triangle lists.
//! Port of `renderMesh.js`, `stagePartFilter.js` and the buffer half of
//! `TGXMLoader.parseGeometryBuffers` / `makeGeometries`.

mod decode;
mod dye_target;
mod lod;
mod mesh;
mod metadata;
mod options;
mod primitive;
mod skin;
mod stages;
mod vertex;

pub use self::{
    decode::decode_geometry,
    dye_target::DyeTarget,
    lod::Lod,
    mesh::{Mesh, Part},
    metadata::{
        BoundingVolume, BufferData, IndexBufferData, LayoutDefinition, LayoutElement, LayoutFormat,
        LodCategory, Plate, RenderMeshData, RenderMetadata, RenderModel, ShaderData, StagePartData,
        TexturePlacement, TexturePlate,
    },
    options::{DEFAULT_RENDER_STAGES, DecodeOptions},
    skin::Skin,
    vertex::Vertices,
};
