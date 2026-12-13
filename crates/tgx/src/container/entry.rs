//! Entries of the container's file table.

use super::header::NAME_LEN;
use crate::{
    Error,
    io::bytes::{self, nul_padded_str},
};

/// Name, then `u32` offset, type (always 0), size and padding.
pub(super) const ENTRY_LEN: usize = NAME_LEN + 16;
/// Offset of the file's data offset inside an entry.
const OFFSET_AT: usize = NAME_LEN;
/// Offset of the file's size inside an entry.
const SIZE_AT: usize = NAME_LEN + 8;

/// One named file inside a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File<'a> {
    /// Name the metadata refers to the file by.
    pub name: &'a str,
    /// The file's bytes, borrowed from the container.
    pub data: &'a [u8],
}

impl<'a> File<'a> {
    /// Appends the table entry of this file, stored at `offset`: the
    /// inverse of [`Self::parse`], type and padding zero like Bungie's.
    pub(super) fn write_entry(&self, out: &mut Vec<u8>, offset: usize) -> Result<(), Error> {
        bytes::put_nul_padded(out, self.name, NAME_LEN, "file name")?;
        out.extend_from_slice(&bytes::u32_field(offset, "file offset")?);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&bytes::u32_field(self.data.len(), "file size")?);
        out.extend_from_slice(&[0; 4]);
        Ok(())
    }

    /// Reads entry `index` of the table at `table`, and the file it points to.
    ///
    /// # Errors
    /// [`Error::Truncated`] when the entry or its data runs past the end,
    /// [`Error::Name`] when the name is not UTF-8.
    pub(super) fn parse(bytes: &'a [u8], table: usize, index: usize) -> Result<Self, Error> {
        // Saturates on hostile counts: the slice then reports truncation.
        let at = index.saturating_mul(ENTRY_LEN).saturating_add(table);
        let entry = bytes::slice(bytes, at, ENTRY_LEN, "file entry")?;
        let offset = bytes::u32_at(entry, OFFSET_AT) as usize;
        let size = bytes::u32_at(entry, SIZE_AT) as usize;
        Ok(Self {
            name: nul_padded_str(&entry[..NAME_LEN])?,
            data: bytes::slice(bytes, offset, size, "file data")?,
        })
    }
}
