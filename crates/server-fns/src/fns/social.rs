use dfl_types::social::{Comment, Social};
use leptos::{
    prelude::server,
    server_fn::codec::{GetUrl, Json},
};

use crate::FnError;

/// What people say about the outfit with this share code: likes, comments
/// and tags. Open to everyone; what is the visitor's own (`liked`, `mine`,
/// `can_edit_tags`) comes from their session, so the answer is private.
///
/// # Errors
/// `NotFound`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn outfit_social(code: String) -> Result<Social, FnError> {
    forward!(private outfit_social(code))
}

/// Likes the outfit, or takes the like back; either is fine when already so.
/// The answer is the outfit's social side as it stands then.
///
/// # Errors
/// `Unauthorized`, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn set_liked(code: String, liked: bool) -> Result<Social, FnError> {
    forward!(set_liked(code, liked))
}

/// Writes a comment under the outfit. The text is trimmed; it may not be empty, longer than
/// [`COMMENT_MAX_CHARS`](dfl_types::social::COMMENT_MAX_CHARS) characters or hold a banned word.
///
/// # Errors
/// `Unauthorized`, `NotFound`, `BadRequest` (the reason is the description),
/// `RateLimited`.
#[server(prefix = "/rpc", input = Json)]
pub async fn add_comment(code: String, body: String) -> Result<Comment, FnError> {
    forward!(add_comment(code, body))
}

/// Deletes a comment: its author may, and so may the creator of the outfit
/// it is under. A comment that is already gone is fine.
///
/// # Errors
/// `Unauthorized`, `Forbidden`.
#[server(prefix = "/rpc", input = Json)]
pub async fn delete_comment(id: i64) -> Result<(), FnError> {
    forward!(delete_comment(id))
}

/// Sets the tags of an outfit (all of them: the list replaces the old one),
/// which only its creator may. Each is read with
/// [`normalize_tag`](dfl_types::social::normalize_tag); duplicates go; at
/// most [`TAGS_MAX`](dfl_types::social::TAGS_MAX); none may hold a banned
/// word. The answer is the tags as stored.
///
/// # Errors
/// `Unauthorized`, `Forbidden`, `NotFound`, `BadRequest` (the reason is the
/// description).
#[server(prefix = "/rpc", input = Json)]
pub async fn set_tags(code: String, tags: Vec<String>) -> Result<Vec<String>, FnError> {
    forward!(set_tags(code, tags))
}
