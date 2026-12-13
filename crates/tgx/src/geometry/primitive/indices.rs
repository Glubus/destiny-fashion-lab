//! The index buffer of a render mesh (port of `parseIndexBuffer`).

use crate::{Container, Error, geometry::metadata::RenderMeshData, io::bytes};

/// The index buffer, read as `u16` whatever `value_byte_size` says, like
/// the original.
///
/// # Errors
/// [`Error::MissingFile`], or [`Error::Truncated`] when the file is
/// shorter than declared.
pub(in crate::geometry) fn read_indices(
    container: &Container<'_>,
    mesh: &RenderMeshData,
) -> Result<Vec<u16>, Error> {
    let buffer = &mesh.index_buffer;
    let file = container.require(&buffer.file_name)?;
    let byte_len = buffer.len().saturating_mul(2);
    let bytes = bytes::slice(file, 0, byte_len, "index buffer")?;
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect())
}
