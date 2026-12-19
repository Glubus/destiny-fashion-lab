//! Gallery order and filters.

use dfl_types::guardian::Class;
use serde::Deserialize;

/// Gallery order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// Newest first.
    #[default]
    Recent,
    /// Most viewed first.
    Popular,
}

/// Gallery filters.
#[derive(Debug, Default, Clone, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::IntoParams))]
#[cfg_attr(feature = "openapi", into_params(parameter_in = Query))]
pub struct Filter {
    /// Gallery order, newest first by default.
    #[serde(default)]
    pub sort: Sort,
    /// Only the listed outfits of this creator, by account id (the `author_id` of an outfit).
    pub author: Option<i64>,
    /// Only outfits of this class.
    pub class: Option<Class>,
    /// Only outfits carrying this tag; read like a tag, see `normalize_tag`.
    pub tag: Option<String>,
    /// Only outfits matching every word of this text in their name, a tag
    /// or their creator's name; `#word` is a tag only, `@word` a creator only.
    #[serde(rename = "q")]
    pub search: Option<String>,
}
