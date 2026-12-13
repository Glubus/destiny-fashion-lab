//! The fixed-size header at the start of a container.

use crate::{
    Error,
    io::bytes::{self, nul_padded_str},
};

const MAGIC: &[u8; 4] = b"TGXM";
/// Length of the NUL-padded identifier and of every file name.
pub(super) const NAME_LEN: usize = 256;
/// Magic, version, entry table offset, entry count, then the identifier.
pub(super) const HEADER_LEN: usize = 16 + NAME_LEN;

/// What the header says about the rest of the container.
#[derive(Debug, Clone, Copy)]
pub(super) struct Header<'a> {
    pub(super) version: u32,
    /// Byte offset of the entry table.
    pub(super) table: usize,
    /// Number of entries in the table.
    pub(super) count: usize,
    pub(super) identifier: &'a str,
}

impl<'a> Header<'a> {
    /// Appends the header: the inverse of [`Self::parse`].
    pub(super) fn write(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&bytes::u32_field(self.table, "entry table offset")?);
        out.extend_from_slice(&bytes::u32_field(self.count, "file count")?);
        bytes::put_nul_padded(out, self.identifier, NAME_LEN, "identifier")
    }

    /// Reads the header at the start of `bytes`.
    ///
    /// # Errors
    /// [`Error::Truncated`], [`Error::Magic`] or [`Error::Name`].
    pub(super) fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let header = bytes::slice(bytes, 0, HEADER_LEN, "header")?;
        let magic = *header
            .first_chunk::<4>()
            .expect("the header is longer than its magic");
        if &magic != MAGIC {
            return Err(Error::Magic(magic));
        }
        Ok(Self {
            version: bytes::u32_at(header, 4),
            table: bytes::u32_at(header, 8) as usize,
            count: bytes::u32_at(header, 12) as usize,
            identifier: nul_padded_str(&header[16..])?,
        })
    }
}
