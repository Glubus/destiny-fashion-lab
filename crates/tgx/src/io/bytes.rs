//! Bounds-checked views into little-endian binary buffers.

use crate::Error;

/// `len` bytes of `bytes` from `offset`.
///
/// # Errors
/// [`Error::Truncated`], naming `what`, when the range runs past the end.
pub(crate) fn slice<'a>(
    bytes: &'a [u8],
    offset: usize,
    len: usize,
    what: &'static str,
) -> Result<&'a [u8], Error> {
    offset
        .checked_add(len)
        .and_then(|end| bytes.get(offset..end))
        .ok_or_else(|| truncated(what, offset, bytes))
}

/// The error for a read of `what` at `offset` past the end of `bytes`.
pub(crate) const fn truncated(what: &'static str, offset: usize, bytes: &[u8]) -> Error {
    Error::Truncated {
        what,
        offset,
        len: bytes.len(),
    }
}

/// The little-endian `u32` at `at`.
///
/// # Panics
/// When `at + 4` is past the end: callers read from fixed-size records
/// whose length is already checked.
pub(crate) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    let word = bytes[at..at + 4]
        .first_chunk::<4>()
        .expect("a slice of 4 bytes holds a 4-byte chunk");
    u32::from_le_bytes(*word)
}

/// `value` as the `u32` field `what` of a container being written.
///
/// # Errors
/// [`Error::Unwritable`] past `u32::MAX`.
pub(crate) fn u32_field(value: usize, what: &'static str) -> Result<[u8; 4], Error> {
    u32::try_from(value)
        .map(u32::to_le_bytes)
        .map_err(|_| Error::Unwritable(what))
}

/// Appends `text` as the NUL-padded `len`-byte field `what`: the inverse
/// of [`nul_padded_str`].
///
/// # Errors
/// [`Error::Unwritable`] when `text` leaves no room for a NUL.
pub(crate) fn put_nul_padded(
    out: &mut Vec<u8>,
    text: &str,
    len: usize,
    what: &'static str,
) -> Result<(), Error> {
    if text.len() >= len {
        return Err(Error::Unwritable(what));
    }
    out.extend_from_slice(text.as_bytes());
    out.resize(out.len() + len - text.len(), 0);
    Ok(())
}

/// A NUL-padded fixed-size text field, up to its first NUL.
///
/// # Errors
/// [`Error::Name`] when the text is not UTF-8.
pub(crate) fn nul_padded_str(field: &[u8]) -> Result<&str, Error> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).map_err(|_| Error::Name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_reports_the_failed_range() {
        let bytes = [1, 2, 3];
        assert_eq!(slice(&bytes, 1, 2, "x").expect("in bounds"), [2, 3]);
        assert!(matches!(
            slice(&bytes, 2, 2, "x"),
            Err(Error::Truncated {
                what: "x",
                offset: 2,
                len: 3
            })
        ));
        assert!(slice(&bytes, usize::MAX, 2, "x").is_err());
    }

    #[test]
    fn names_stop_at_the_first_nul() {
        assert_eq!(nul_padded_str(b"vb0\0\0garbage").expect("utf-8"), "vb0");
        assert_eq!(nul_padded_str(b"full").expect("utf-8"), "full");
        assert!(matches!(nul_padded_str(b"\xFF\0"), Err(Error::Name)));
    }
}
