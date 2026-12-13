//! Vertex buffer decoding: port of `TGXBufferUtilities.js` and the vertex
//! loop of `TGXMLoader.parseGeometryBuffers`.

mod attributes;
mod colors;
mod decode;
mod element;
mod stream;
mod value_type;
mod vertices;

pub(crate) use self::decode::decode_vertices;
pub use self::vertices::Vertices;
