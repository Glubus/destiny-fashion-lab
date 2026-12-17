//! What people say about a shared outfit: likes, comments and tags.

use std::time::Duration;

use axum::http::StatusCode;
use dfl_types::{
    error::ErrorCode,
    social::{COMMENT_MAX_CHARS, COMMENTS_SHOWN, Comment, Social, TAGS_MAX, normalize_tag},
};
use loco_rs::app::AppContext;

use super::{Caller, limits, session};
use crate::api_error::ApiError;
use accounts::sessions::{self, ModelExt as _};
use wardrobe::{
    moderation,
    outfit_comments::{self, ModelExt as _},
    outfit_likes::{self, ModelExt as _},
    outfit_tags::{self, ModelExt as _},
    outfits::{self, ModelExt as _},
};

/// The account of the request, if it has a session.
async fn visitor(ctx: &AppContext, caller: &Caller) -> Result<Option<i64>, ApiError> {
    match caller.session() {
        Some(token) => Ok(sessions::Model::account_id(&ctx.db, token).await?),
        None => Ok(None),
    }
}

/// The social side of the outfit with share code `code`, as the visitor of
/// the request sees it. Reading needs no session.
pub async fn social(ctx: &AppContext, caller: &Caller, code: &str) -> Result<Social, ApiError> {
    let visitor = visitor(ctx, caller).await?;
    Ok(read(ctx, code, visitor).await?)
}

/// Likes the outfit with share code `code`, or takes the like back, and
/// answers its social side as it stands then.
pub async fn set_liked(
    ctx: &AppContext,
    caller: &Caller,
    code: &str,
    liked: bool,
) -> Result<Social, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    outfit_likes::Model::set(&ctx.db, account, code, liked).await?;
    Ok(read(ctx, code, Some(account)).await?)
}

/// Writes a comment under the outfit with share code `code`.
pub async fn add_comment(
    ctx: &AppContext,
    caller: &Caller,
    code: &str,
    body: &str,
) -> Result<Comment, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    // The outfit must exist before an allowance is spent on it.
    outfits::Model::find_by_code(&ctx.db, code).await?;
    if let Err(wait) = limits::comments(ctx).take(account) {
        return Err(too_fast(wait));
    }
    let body = body.trim();
    if body.is_empty() {
        return Err(ApiError::bad_request("A comment may not be empty."));
    }
    if body.chars().count() > COMMENT_MAX_CHARS {
        return Err(ApiError::bad_request(format!(
            "A comment has at most {COMMENT_MAX_CHARS} characters."
        )));
    }
    if !moderation::is_clean(body) {
        return Err(ApiError::bad_request("A comment holds a banned word."));
    }
    let comment = outfit_comments::Model::add(&ctx.db, account, code, body).await?;
    let author = queries::accounts::authors(&ctx.db, &[account])
        .await?
        .into_iter()
        .next()
        .map_or_else(String::new, |(_, name)| name);
    Ok(Comment {
        id: comment.id,
        author,
        author_id: comment.account_id,
        body: comment.body,
        created_at: comment.created_at.to_rfc3339(),
        mine: true,
    })
}

/// Deletes the comment with this id: its author may, and so may the creator
/// of the outfit it is under. A comment that is already gone is fine.
pub async fn delete_comment(ctx: &AppContext, caller: &Caller, id: i64) -> Result<(), ApiError> {
    let account = session::account_id(ctx, caller).await?;
    let Some((comment, outfit)) = outfit_comments::Model::find(&ctx.db, id).await? else {
        return Ok(());
    };
    if comment.account_id != account && outfit.owner_id != Some(account) {
        return Err(ApiError::custom(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "Only the author of a comment or the creator of its outfit can delete it",
        ));
    }
    outfit_comments::Model::remove(&ctx.db, id).await?;
    Ok(())
}

/// Replaces the tags of the outfit with share code `code`, which only its
/// creator may, and answers them as stored.
pub async fn set_tags(
    ctx: &AppContext,
    caller: &Caller,
    code: &str,
    tags: &[String],
) -> Result<Vec<String>, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    let outfit = outfits::Model::find_by_code(&ctx.db, code).await?;
    if outfit.owner_id != Some(account) {
        return Err(ApiError::custom(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "Only the creator of an outfit can change its tags",
        ));
    }
    let mut normalized: Vec<String> = Vec::with_capacity(tags.len().min(TAGS_MAX + 1));
    let mut seen = std::collections::HashSet::new();
    for raw in tags {
        let tag = normalize_tag(raw).map_err(|err| {
            ApiError::bad_request(format!("Tag \"{}\": {}", raw.trim(), err.explanation()))
        })?;
        if seen.insert(tag.clone()) {
            normalized.push(tag);
        }
        if normalized.len() > TAGS_MAX {
            return Err(ApiError::bad_request(format!(
                "An outfit has at most {TAGS_MAX} tags."
            )));
        }
    }
    for tag in &normalized {
        if !moderation::is_clean(tag) {
            return Err(ApiError::bad_request(format!(
                "The tag \"{tag}\" is not allowed."
            )));
        }
    }
    if !moderation::is_clean(&normalized.join(" ")) {
        return Err(ApiError::bad_request(
            "Those tags are not allowed together.",
        ));
    }
    outfit_tags::Model::replace(&ctx.db, code, &normalized).await?;
    Ok(normalized)
}

/// The social side of `code` as `visitor` sees it.
async fn read(
    ctx: &AppContext,
    code: &str,
    visitor: Option<i64>,
) -> Result<Social, wardrobe::Error> {
    let likes = outfit_likes::Model::count(&ctx.db, code).await?;
    let liked = match visitor {
        Some(account) => outfit_likes::Model::liked(&ctx.db, account, code).await?,
        None => false,
    };
    let comments = outfit_comments::Model::newest(&ctx.db, code, COMMENTS_SHOWN as u64).await?;
    let comment_count = outfit_comments::Model::count(&ctx.db, code).await?;
    let tags = outfit_tags::Model::list(&ctx.db, code).await?;
    let can_edit_tags = match visitor {
        Some(account) => {
            outfits::Model::find_by_code(&ctx.db, code).await?.owner_id == Some(account)
        }
        None => false,
    };
    Ok(Social {
        likes,
        liked,
        comments: comments
            .into_iter()
            .map(|(comment, author)| Comment {
                id: comment.id,
                author,
                author_id: comment.account_id,
                body: comment.body,
                created_at: comment.created_at.to_rfc3339(),
                mine: visitor == Some(comment.account_id),
            })
            .collect(),
        comment_count,
        tags,
        can_edit_tags,
    })
}

/// The refusal of a comment past the account's pace.
fn too_fast(wait: Duration) -> ApiError {
    let seconds = wait.as_secs() + 1;
    ApiError::custom(
        StatusCode::TOO_MANY_REQUESTS,
        ErrorCode::RateLimited,
        format!("Too many requests: try again in {seconds} seconds"),
    )
    .retry_after(seconds)
}
