//! The signed-in user's saved outfits (`/api/me/saved`) and their own (`/api/me/outfits`). Account routes: a
//! session cookie, no CORS, and not in the public API document.

use axum::http::StatusCode;
use loco_rs::prelude::*;

use super::private;
use crate::{
    api_error::ApiError,
    services::{self, Caller},
};

/// One page of the saved outfits, the last saved first, as the gallery
/// lists them.
#[debug_handler]
async fn list(
    State(ctx): State<AppContext>,
    caller: Caller,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response, ApiError> {
    let page = services::saved::list(&ctx, &caller, pagination).await?;
    Ok(private(Json(page).into_response()))
}

/// One page of the outfits the account saved while signed in, listed or
/// not, the newest first.
#[debug_handler]
async fn mine(
    State(ctx): State<AppContext>,
    caller: Caller,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response, ApiError> {
    let page = services::saved::mine(&ctx, &caller, pagination).await?;
    Ok(private(Json(page).into_response()))
}

/// The share codes of every outfit the account saved while signed in.
#[debug_handler]
async fn mine_codes(State(ctx): State<AppContext>, caller: Caller) -> Result<Response, ApiError> {
    let codes = services::saved::mine_codes(&ctx, &caller).await?;
    Ok(private(Json(codes).into_response()))
}

/// The share codes of every saved outfit, the last saved first.
#[debug_handler]
async fn codes(State(ctx): State<AppContext>, caller: Caller) -> Result<Response, ApiError> {
    let codes = services::saved::codes(&ctx, &caller).await?;
    Ok(private(Json(codes).into_response()))
}

/// Saves an outfit; saving it again is fine.
#[debug_handler]
async fn save(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    services::saved::set(&ctx, &caller, &code, true).await?;
    Ok(private(StatusCode::NO_CONTENT.into_response()))
}

/// Takes an outfit off the saved ones; one that is not saved is fine.
#[debug_handler]
async fn unsave(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    services::saved::set(&ctx, &caller, &code, false).await?;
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
