use dfl_types::cdn::{CdnPath, Folders};

use crate::Error;

/// Storage folder of the files [`crate::serve`] re-encodes; bump to re-encode
/// them all.
pub(crate) const COMPACT: &str = "webp-v2/";

/// Re-encodes a downloaded file for [`crate::serve`].
pub(crate) type Convert = fn(&[u8]) -> Result<Vec<u8>, Error>;

/// How [`crate::serve`] re-encodes the files of `path`'s folder; `None` for
/// the folders it gives as they are.
pub(crate) fn converter(path: &CdnPath) -> Option<Convert> {
    let folder = path.folder();
    if Folders::is_textures(folder) {
        Some(compact_textures)
    } else if Folders::is_icons(folder) {
        Some(webp)
    } else {
        None
    }
}

/// The storage key of the file as [`crate::serve`] gives it.
pub(crate) fn served_key(path: &CdnPath) -> String {
    if converter(path).is_some() {
        format!("{COMPACT}{}", path.key())
    } else {
        path.key()
    }
}

/// The container with each of its images as WebP ([`webp`]).
fn compact_textures(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let container = tgx::Container::parse(bytes)?;
    let encoded = container
        .files()
        .iter()
        .map(|file| webp(file.data))
        .collect::<Result<Vec<_>, Error>>()?;
    let files = container
        .files()
        .iter()
        .zip(&encoded)
        .map(|(file, webp)| tgx::File {
            name: file.name,
            data: webp,
        })
        .collect();
    Ok(tgx::Container::new(container.version, container.identifier, files).to_bytes()?)
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";

/// `image` as WebP. A PNG goes lossless: the same RGBA pixels, about a
/// third smaller. A JPEG, already lossy, goes lossy at quality 90: about
/// 28 % smaller, 45 dB PSNR (median) from the JPEG's own pixels, where
/// lossless WebP would be three times the JPEG.
///
/// # Errors
/// An image that is neither PNG nor JPEG, or does not decode.
pub fn webp(image: &[u8]) -> Result<Vec<u8>, Error> {
    let mut config = webp::WebPConfig::new().map_err(|()| Error::WebP("config".into()))?;
    let encoded = if image.starts_with(PNG_SIGNATURE) {
        let pixels =
            image::load_from_memory_with_format(image, image::ImageFormat::Png)?.into_rgba8();
        config.lossless = 1;
        // Effort 3 of 6: nearly the smallest files, about 10 ms a texture.
        config.method = 3;
        config.quality = 50.0;
        // Keeps the color of transparent pixels, which shaders read.
        config.exact = 1;
        webp::Encoder::from_rgba(pixels.as_raw(), pixels.width(), pixels.height())
            .encode_advanced(&config)
    } else if image.starts_with(JPEG_SIGNATURE) {
        let pixels =
            image::load_from_memory_with_format(image, image::ImageFormat::Jpeg)?.into_rgb8();
        config.lossless = 0;
        config.method = 4;
        config.quality = 90.0;
        webp::Encoder::from_rgb(pixels.as_raw(), pixels.width(), pixels.height())
            .encode_advanced(&config)
    } else {
        return Err(Error::UnknownImageKind);
    };
    Ok(encoded.map_err(|e| Error::WebP(format!("{e:?}")))?.to_vec())
}

/// The pixels of a WebP image, as [`crate::serve`] gives an icon;
/// transparency is dropped.
///
/// # Errors
/// [`Error::WebP`] when the bytes are not a WebP image.
pub fn decode_webp(bytes: &[u8]) -> Result<image::RgbImage, Error> {
    let not_webp = || Error::WebP("not a WebP image".into());
    let decoded = webp::Decoder::new(bytes).decode().ok_or_else(not_webp)?;
    let pixels = if decoded.is_alpha() {
        decoded
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect()
    } else {
        decoded.to_vec()
    };
    image::RgbImage::from_raw(decoded.width(), decoded.height(), pixels).ok_or_else(not_webp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webp_image_decodes_to_its_pixels() {
        let jpeg = {
            let mut bytes = Vec::new();
            image::RgbImage::from_pixel(8, 4, image::Rgb([200, 40, 40]))
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Jpeg,
                )
                .expect("encodes");
            bytes
        };
        let decoded = decode_webp(&webp(&jpeg).expect("encodes")).expect("decodes");
        assert_eq!(decoded.dimensions(), (8, 4));
        let [r, g, b] = decoded.get_pixel(3, 2).0;
        assert!(r > 170 && g < 80 && b < 80, "{r} {g} {b}");
        assert!(matches!(decode_webp(b"nope"), Err(Error::WebP(_))));
    }

    #[test]
    fn webp_refuses_an_image_of_another_kind() {
        assert!(matches!(webp(b"GIF89a"), Err(Error::UnknownImageKind)));
        assert!(matches!(
            webp(b"\x89PNG\r\n\x1a\nnot a png"),
            Err(Error::Decode(_))
        ));
    }
}
