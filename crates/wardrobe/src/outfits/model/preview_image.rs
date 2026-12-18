//! The preview image of an outfit: its limits and its checks.

use axum::body::Bytes;
use base64::{Engine, engine::general_purpose::STANDARD};

use crate::OutfitError;

/// Size of a preview image, in pixels: the `og:image` format.
pub const IMAGE_SIZE: (usize, usize) = (1200, 630);
/// Largest preview image, in bytes.
pub const IMAGE_MAX_BYTES: usize = 512 * 1024;
/// Storage folder of the preview images.
pub(in crate::outfits) const IMAGE_FOLDER: &str = "outfit-images";

/// A WebP preview of an outfit, checked: a complete WebP file of exactly
/// [`IMAGE_SIZE`], at most [`IMAGE_MAX_BYTES`].
#[derive(Debug, Clone)]
pub struct PreviewImage(pub(in crate::outfits) Bytes);

impl PreviewImage {
    /// Reads the base64 (standard alphabet, no data-URL prefix) WebP the
    /// editor posts. The header is read, not the pixels: a client can send
    /// any picture of the right format, and it only ever shows up as the
    /// outfit's preview.
    ///
    /// # Errors
    /// A message for the client when the data is not base64, too large, not
    /// a complete WebP file, or of another size.
    pub fn from_base64(data: &str) -> std::result::Result<Self, OutfitError> {
        // Base64 inflates by 4/3: refuse before decoding what cannot fit.
        if data.len() > IMAGE_MAX_BYTES.div_ceil(3) * 4 {
            return Err(OutfitError::ImageTooLarge {
                max: IMAGE_MAX_BYTES,
            });
        }
        let bytes = STANDARD.decode(data).map_err(OutfitError::ImageNotBase64)?;
        if bytes.len() > IMAGE_MAX_BYTES {
            return Err(OutfitError::ImageTooLarge {
                max: IMAGE_MAX_BYTES,
            });
        }
        // RIFF header: its length counts every byte after it, so a cut
        // file shows.
        let complete = bytes.starts_with(b"RIFF")
            && bytes.get(8..12) == Some(b"WEBP")
            && bytes
                .get(4..8)
                .and_then(|length| <[u8; 4]>::try_from(length).ok())
                .is_some_and(|length| u32::from_le_bytes(length) as usize == bytes.len() - 8);
        if !complete
            || !matches!(
                imagesize::image_type(&bytes),
                Ok(imagesize::ImageType::Webp)
            )
        {
            return Err(OutfitError::ImageNotWebp);
        }
        let size = imagesize::blob_size(&bytes).map_err(OutfitError::ImageUnreadable)?;
        if (size.width, size.height) != IMAGE_SIZE {
            return Err(OutfitError::ImageSize {
                width: size.width,
                height: size.height,
                expected: IMAGE_SIZE,
            });
        }
        Ok(Self(bytes.into()))
    }
}
