//! JSON files of the Bungie CDN.

use serde::de::DeserializeOwned;

use crate::Error;

/// UTF-8 byte order mark some CDN files start with.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Parses JSON that may sit behind a UTF-8 byte order mark.
///
/// # Errors
/// [`Error::Json`] for invalid JSON or JSON of another shape.
pub(crate) fn from_slice_with_bom<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    Ok(serde_json::from_slice(bytes)?)
}
