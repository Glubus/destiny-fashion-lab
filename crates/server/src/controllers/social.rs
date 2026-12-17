//! The social side of shared outfits, as the site's own pages call it: likes,
//! comments and tags. Account routes: a session cookie for writes, no CORS,
//! and not in the public API document. The server functions in `rpc.rs` call
//! the same services.

use axum::http::StatusCode;
use loco_rs::prelude::*;

use super::private;
use crate::{
    api_error::{ApiError, ApiJson},
    dtos::social::{CommentBody, TagsBody},
    services::{self, Caller},
};

/// What people say about the outfit: likes, comments and tags. Open to
/// everyone; what is the visitor's own comes from their session.
#[debug_handler]
async fn social(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    let social = services::social::social(&ctx, &caller, &code).await?;
    Ok(private(Json(social).into_response()))
}

/// Likes the outfit; liking it again is fine. Answers its social side as it
/// stands then.
#[debug_handler]
async fn like(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    let social = services::social::set_liked(&ctx, &caller, &code, true).await?;
    Ok(private(Json(social).into_response()))
}

/// Takes the like back; one that is not there is fine. Answers the outfit's
/// social side as it stands then.
#[debug_handler]
async fn unlike(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    let social = services::social::set_liked(&ctx, &caller, &code, false).await?;
    Ok(private(Json(social).into_response()))
}

/// Writes a comment under the outfit. The text is trimmed; it may not be
/// empty, too long or hold a banned word. Writing is rate limited per
/// account; `Retry-After` says how long.
#[debug_handler]
async fn comment(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
    ApiJson(body): ApiJson<CommentBody>,
) -> Result<Response, ApiError> {
    let comment = services::social::add_comment(&ctx, &caller, &code, &body.body).await?;
    Ok(private(Json(comment).into_response()))
}

/// Deletes a comment: its author may, and so may the creator of the outfit
/// it is under. A comment that is already gone is fine.
#[debug_handler]
async fn delete_comment(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    services::social::delete_comment(&ctx, &caller, id).await?;
    Ok(private(StatusCode::NO_CONTENT.into_response()))
}

/// Sets the tags of the outfit, replacing the old list; only its creator
/// may. Each is normalized; duplicates go; at most eight; none may hold a
/// banned word. Answers the tags as stored.
#[debug_handler]
async fn tags(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
    ApiJson(body): ApiJson<TagsBody>,
) -> Result<Response, ApiError> {
    let tags = services::social::set_tags(&ctx, &caller, &code, &body.tags).await?;
    Ok(private(Json(tags).into_response()))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api")
        .add("/outfits/{code}/social", get(social))
        .add("/outfits/{code}/like", put(like).delete(unlike))
        .add("/outfits/{code}/comments", post(comment))
        .add("/comments/{id}", delete(delete_comment))
        .add("/outfits/{code}/tags", put(tags))
}
