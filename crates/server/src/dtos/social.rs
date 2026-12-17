//! The bodies of the social routes.

use serde::Deserialize;

/// A comment to write.
#[derive(Debug, Deserialize)]
pub struct CommentBody {
    pub body: String,
}

/// The tags to give an outfit: the whole list, replacing the old one.
#[derive(Debug, Deserialize)]
pub struct TagsBody {
    pub tags: Vec<String>,
}
