//! Index buffers and the triangles stage parts draw from them.

mod indices;
mod kind;
mod triangulate;

pub(super) use self::{indices::read_indices, kind::Primitive, triangulate::triangulate};
