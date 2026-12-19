//! The cursor over a table's bytes.

use super::super::tfx::V4;
use crate::{
    Error,
    io::bytes::{slice, u32_at},
};

pub(super) struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn take(&mut self, len: usize, what: &'static str) -> Result<&'a [u8], Error> {
        let taken = slice(self.bytes, self.at, len, what)?;
        self.at += len;
        Ok(taken)
    }

    pub(super) fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        Ok(u32_at(self.take(4, what)?, 0))
    }

    pub(super) fn count(&mut self, what: &'static str) -> Result<usize, Error> {
        index(self.u32(what)?)
    }

    pub(super) fn vec4s(&mut self, count: usize, what: &'static str) -> Result<Vec<V4>, Error> {
        let len = count
            .checked_mul(16)
            .ok_or(Error::Effect("vector count overflows"))?;
        Ok(self
            .take(len, what)?
            .as_chunks::<16>()
            .0
            .iter()
            .map(|c| {
                let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
                [f(0), f(4), f(8), f(12)]
            })
            .collect())
    }
}

pub(super) fn index(value: u32) -> Result<usize, Error> {
    usize::try_from(value).map_err(|_| Error::Effect("value does not fit an index"))
}
