//! What people say about an outfit: likes, comments and tags.

use serde::{Deserialize, Serialize};

/// Longest comment, in characters, once trimmed.
pub const COMMENT_MAX_CHARS: usize = 500;
/// How many comments [`Social`] carries, the newest first; `comment_count` says how many there are.
pub const COMMENTS_SHOWN: usize = 100;
/// Shortest and longest tag, in characters, once [`normalize_tag`] has read it.
pub const TAG_MIN_CHARS: usize = 2;
pub const TAG_MAX_CHARS: usize = 24;
/// Most tags an outfit has.
pub const TAGS_MAX: usize = 8;

/// One comment under an outfit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: i64,
    /// The display name of the commenter.
    pub author: String,
    /// The account of the commenter, for a link to their outfits.
    pub author_id: i64,
    pub body: String,
    /// RFC 3339, UTC.
    pub created_at: String,
    /// The signed-in visitor wrote it: they may delete it.
    pub mine: bool,
}

/// What the social side of one outfit shows a visitor.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Social {
    pub likes: u64,
    /// The signed-in visitor likes it; false for everyone else.
    pub liked: bool,
    /// The newest first, at most [`COMMENTS_SHOWN`].
    pub comments: Vec<Comment>,
    pub comment_count: u64,
    /// Normalized (see [`normalize_tag`]), in the order the creator gave them.
    pub tags: Vec<String>,
    /// The signed-in visitor made the outfit: they may change its tags.
    pub can_edit_tags: bool,
}

/// Why a tag is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagError {
    /// Fewer than [`TAG_MIN_CHARS`] letters or digits.
    TooShort,
    /// More than [`TAG_MAX_CHARS`] characters.
    TooLong,
}

impl TagError {
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::TooShort => "A tag has at least 2 characters.",
            Self::TooLong => "A tag has at most 24 characters.",
        }
    }
}

/// The tag `raw` stands for: lowercase, letters and digits (of any alphabet) and single hyphens, spaces and underscores read as hyphens, anything else
/// dropped, no hyphen at either end. `#` before it is ignored. Whatever else a tag may not be (a banned word) is the server's to say.
///
/// # Errors
/// [`TagError`] when the result is too short or too long.
pub fn normalize_tag(raw: &str) -> Result<String, TagError> {
    let mut tag = String::with_capacity(raw.len());
    for c in raw.trim().trim_start_matches('#').chars() {
        if c.is_alphanumeric() {
            tag.extend(c.to_lowercase());
        } else if (c == '-' || c == '_' || c.is_whitespace()) && !tag.is_empty() && !tag.ends_with('-') {
            tag.push('-');
        }
    }
    let tag = tag.trim_end_matches('-');
    match tag.chars().count() {
        n if n < TAG_MIN_CHARS => Err(TagError::TooShort),
        n if n > TAG_MAX_CHARS => Err(TagError::TooLong),
        _ => Ok(tag.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_lowercase_words_joined_by_hyphens() {
        assert_eq!(normalize_tag("  #Iron  Banner_2026 ").as_deref(), Ok("iron-banner-2026"));
        assert_eq!(normalize_tag("Épée--Sacrée!").as_deref(), Ok("épée-sacrée"));
        assert_eq!(normalize_tag("-a-b-").as_deref(), Ok("a-b"));
    }

    #[test]
    fn a_tag_has_a_length() {
        assert_eq!(normalize_tag("a"), Err(TagError::TooShort));
        assert_eq!(normalize_tag("!!! ???"), Err(TagError::TooShort));
        assert_eq!(normalize_tag(&"x".repeat(25)), Err(TagError::TooLong));
        assert!(normalize_tag(&"x".repeat(24)).is_ok());
    }
}
