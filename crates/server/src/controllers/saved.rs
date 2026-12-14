//! The signed-in user's saved outfits (`/api/me/saved`) and their own (`/api/me/outfits`). Account routes: a
//! session cookie, no CORS, and not in the public API document.

use axum::http::{
    HeaderMap, StatusCode,
    header::{CACHE_CONTROL, HeaderValue},
};
use loco_rs::prelude::*;

use super::{
    auth::{SESSION_COOKIE, cookie_value},
    outfits::MAX_PAGE_SIZE,
};
use crate::models::outfits::ModelExt as _;
use crate::models::saved_outfits::ModelExt as _;
use crate::models::sessions::ModelExt as _;
use crate::{
    dtos::{
        common::Page,
        outfits::{MyOutfitSummary, OutfitSummary},
    },
    models::{outfits, saved_outfits, sessions},
};

/// The account of the request, or a 401. Needs no call to Bungie.
pub(super) async fn account_id(ctx: &AppContext, headers: &HeaderMap) -> Result<i64> {
    let token = cookie_value(headers, SESSION_COOKIE);
    let account = match token {
        Some(token) => sessions::Model::account_id(&ctx.db, &token).await?,
        None => None,
    };
    account.ok_or_else(|| Error::Unauthorized("not signed in".to_owned()))
}

/// What is saved is the user's own: no cache, shared or not.
pub(super) fn private(response: Response) -> Response {
    let mut response = response;
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

/// One page of the saved outfits, the last saved first, as the gallery
/// lists them.
#[debug_handler]
async fn list(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    let pagination = super::bounded(pagination, MAX_PAGE_SIZE);
    let page = saved_outfits::Model::list(&ctx.db, account, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    format::json(Page::map_query(page, |outfit| {
        OutfitSummary::new(outfit, &mut details)
    }))
    .map(private)
}

/// One page of the outfits the account saved while signed in, listed or
/// not, the newest first.
#[debug_handler]
async fn mine(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    let pagination = super::bounded(pagination, MAX_PAGE_SIZE);
    let page = outfits::Model::list_owned(&ctx.db, account, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    format::json(Page::map_query(page, |outfit| {
        MyOutfitSummary::new(outfit, &mut details)
    }))
    .map(private)
}

/// The share codes of every outfit the account saved while signed in.
#[debug_handler]
async fn mine_codes(State(ctx): State<AppContext>, headers: HeaderMap) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    format::json(outfits::Model::codes_owned(&ctx.db, account).await?).map(private)
}

/// The share codes of every saved outfit, the last saved first.
#[debug_handler]
async fn codes(State(ctx): State<AppContext>, headers: HeaderMap) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    format::json(saved_outfits::Model::codes(&ctx.db, account).await?).map(private)
}

/// Saves an outfit; saving it again is fine.
#[debug_handler]
async fn save(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    saved_outfits::Model::add(&ctx.db, account, &code).await?;
    Ok(private(StatusCode::NO_CONTENT.into_response()))
}

/// Takes an outfit off the saved ones; one that is not saved is fine.
#[debug_handler]
async fn unsave(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Response> {
    let account = account_id(&ctx, &headers).await?;
    saved_outfits::Model::remove(&ctx.db, account, &code).await?;
    Ok(private(StatusCode::NO_CONTENT.into_response()))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/me")
        .add("/outfits", get(mine))
        .add("/outfit-codes", get(mine_codes))
        .add("/saved", get(list))
        .add("/saved-codes", get(codes))
        .add("/saved/{code}", put(save).delete(unsave))
}
