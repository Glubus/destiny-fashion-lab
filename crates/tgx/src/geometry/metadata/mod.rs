//! `render_metadata.js`: the JSON description of a geometry container.
//! Only the fields the decoder and the renderer use are declared.

mod bounds;
mod buffers;
mod layout;
mod plates;
mod render_metadata;
mod stage_part;

pub use self::{
    bounds::BoundingVolume,
    buffers::{BufferData, IndexBufferData},
    layout::{LayoutDefinition, LayoutElement, LayoutFormat},
    plates::{Plate, TexturePlacement, TexturePlate},
    render_metadata::{RenderMeshData, RenderMetadata, RenderModel},
    stage_part::{LodCategory, ShaderData, StagePartData},
};
