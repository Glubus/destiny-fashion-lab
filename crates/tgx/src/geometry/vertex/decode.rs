//! Decodes every vertex of a render mesh.

use super::{Vertices, attributes::Attributes, colors::read_colors, stream};
use crate::{
    Container, Error, Game,
    geometry::{
        metadata::{BufferData, RenderMeshData},
        skin::SkinBuffer,
    },
};

/// Decodes every vertex of `mesh`, a mesh of `game`: attributes, colors and
/// skin.
///
/// # Errors
/// A file named by the metadata is missing or shorter than declared, or a
/// vertex attribute type is unknown.
pub(crate) fn decode_vertices(
    container: &Container<'_>,
    mesh: &RenderMeshData,
    game: Game,
) -> Result<Vertices, Error> {
    let streams = stream::Stream::read_all(container, mesh)?;
    let count = mesh.vertex_buffers.first().map_or(0, BufferData::strides);
    stream::check(&streams, count)?;

    let mut attributes = Attributes::new(count, mesh, &streams);
    // Element by element, so each loop decodes one type and one semantic.
    // For any vertex, attributes still land in the original's order (a
    // later element or stream overrides an earlier one).
    for stream in &streams {
        for element in &stream.elements {
            for (v, stride) in stream.vertices(count).enumerate() {
                attributes.write(v, element, element.read(stride));
            }
        }
    }

    if let Some(buffer) = BufferData::present(mesh.data_driven_vertex_buffer.as_ref()) {
        let bytes = container.require(&buffer.file_name)?;
        read_colors(bytes, buffer.strides(), attributes.colors_mut())?;
    }
    let skin_buffer = BufferData::present(mesh.single_pass_skin_vertex_buffer.as_ref())
        .map(|buffer| {
            Ok::<_, Error>(SkinBuffer {
                bytes: container.require(&buffer.file_name)?,
                strides: buffer.strides(),
            })
        })
        .transpose()?;
    Ok(attributes.finish(skin_buffer, game))
}
