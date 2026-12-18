//! An outfit as the editor posts it, and the rules for its name.

use loco_rs::prelude::*;
use serde::Deserialize;

use super::{Payload, PreviewImage};
use crate::outfits::Problems;
use crate::{Error, OutfitError};

/// Longest outfit name, in characters.
const NAME_MAX_CHARS: usize = 64;

/// An outfit to save, as posted by the editor.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct NewOutfit {
    /// 1 to 64 characters.
    #[cfg_attr(feature = "openapi", schema(example = "Frost"))]
    pub name: String,
    pub payload: Payload,
    /// Shows the outfit in the gallery. Defaults to `false`.
    #[serde(default)]
    pub listed: bool,
    /// Preview image: base64 (standard alphabet, no `data:` prefix) of a
    /// WebP file of exactly 1200×630 pixels, at most 512 KiB.
    #[cfg_attr(feature = "openapi", schema(format = Byte))]
    #[serde(default)]
    pub image: Option<String>,
}

impl NewOutfit {
    /// The preview image, checked.
    ///
    /// # Errors
    /// What is wrong with the image, see [`PreviewImage::from_base64`].
    pub fn preview(&self) -> std::result::Result<Option<PreviewImage>, OutfitError> {
        self.image
            .as_deref()
            .map(PreviewImage::from_base64)
            .transpose()
    }

    /// The name as stored, see [`clean_name`].
    #[must_use]
    pub fn clean_name(&self) -> String {
        clean_name(&self.name)
    }

    /// Checks the name (once cleaned, see [`clean_name`]: not blank, at most
    /// [`NAME_MAX_CHARS`]) and the payload, see [`Payload::problems`].
    ///
    /// # Errors
    /// Database errors.
    pub async fn problems(&self, db: &DatabaseConnection) -> Result<Problems, Error> {
        let mut problems = self.payload.problems(db).await?;
        let name = self.clean_name();
        if name.is_empty() {
            problems.insert(OutfitError::NameEmpty);
        } else if name.chars().count() > NAME_MAX_CHARS {
            problems.insert(OutfitError::NameTooLong {
                max: NAME_MAX_CHARS,
            });
        }
        Ok(problems)
    }
}

/// Whether `c` is a control character or one that hides or reorders the
/// text around it: bidi marks, overrides and isolates, the line and
/// paragraph separators, the zero-width space, the word joiner and the
/// byte order mark.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// An outfit name as stored: without control and bidi-override characters,
/// trimmed.
#[must_use]
pub fn clean_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !is_hidden(*c))
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_control_and_bidi_characters() {
        assert_eq!(clean_name("  Frost\u{202E}gpj.exe\u{0}\n "), "Frostgpj.exe");
        assert_eq!(clean_name("\u{2066}a\u{2069}\u{200F}b\u{FEFF}"), "ab");
        // Letters, emoji and joined emoji stay.
        assert_eq!(clean_name("Été 🔥 👨‍👩‍👧"), "Été 🔥 👨‍👩‍👧");
        assert_eq!(clean_name("\u{202E}\u{200B} \t"), "");
    }
}
