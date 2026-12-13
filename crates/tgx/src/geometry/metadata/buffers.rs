//! Buffer descriptions: which container file holds a buffer, and its shape.

use serde::Deserialize;

/// The index buffer of a render mesh.
#[derive(Debug, Clone, Deserialize)]
pub struct IndexBufferData {
    /// Container file holding the indices.
    pub file_name: String,
    /// Length of the buffer in bytes.
    pub byte_size: usize,
    /// Declared index width; indices are read as `u16` whatever it says.
    pub value_byte_size: usize,
}

impl IndexBufferData {
    /// Number of indices, zero for a zero-width declaration.
    pub(crate) fn len(&self) -> usize {
        self.byte_size
            .checked_div(self.value_byte_size)
            .unwrap_or(0)
    }
}

/// A vertex, color or skin buffer of a render mesh.
#[derive(Debug, Clone, Deserialize)]
pub struct BufferData {
    /// Container file holding the buffer; empty for an absent buffer.
    pub file_name: String,
    /// Length of the buffer in bytes.
    pub byte_size: usize,
    /// Bytes per entry.
    pub stride_byte_size: usize,
}

impl BufferData {
    /// Number of strides, zero for a zero stride.
    pub(crate) fn strides(&self) -> usize {
        self.byte_size
            .checked_div(self.stride_byte_size)
            .unwrap_or(0)
    }

    /// `buffer` unless it names no file.
    pub(crate) fn present(buffer: Option<&Self>) -> Option<&Self> {
        buffer.filter(|b| !b.file_name.is_empty())
    }
}
