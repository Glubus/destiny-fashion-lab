//! The signed-in user: who they are, and the outfits and in-game loadouts
//! of their characters.

use axum::{
    body::{Body, Bytes},
    http::{
        HeaderValue,
        header::{CACHE_CONTROL, CONTENT_TYPE, SET_COOKIE},
    },
};
use futures_util::StreamExt as _;
use loco_rs::prelude::*;

use super::private;
use crate::{
    api_error::{ApiError, ApiJson},
    dtos::me::WearRequest,
    services::{self, Caller},
};

/// Always answers 200: signed out and not configured are states, not
/// errors. A stale session cookie is cleared on the way.
#[debug_handler]
async fn show(State(ctx): State<AppContext>, caller: Caller) -> Result<Response, ApiError> {
    let (me, stale) = services::account::me(&ctx, &caller).await?;
    let mut response = private(Json(me).into_response());
    if let Some(cookie) = stale {
        let value = cookie.to_string().parse().map_err(ApiError::internal)?;
        response.headers_mut().append(SET_COOKIE, value);
    }
    Ok(response)
}

/// The gear a character wears now, as an outfit of this site.
#[debug_handler]
async fn outfit(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(character_id): Path<String>,
) -> Result<Response, ApiError> {
    let outfit = services::account::character_outfit(&ctx, &caller, &character_id).await?;
    Ok(private(Json(outfit).into_response()))
}

/// Every character with what it wears now and its in-game loadouts, each
/// as an outfit of this site. Always 200: when Bungie withholds what the
/// loadouts are made of, `status` says so (see `LoadoutsStatus`) and the
/// characters still come with what they wear.
#[debug_handler]
async fn loadouts(State(ctx): State<AppContext>, caller: Caller) -> Result<Response, ApiError> {
    let overview = services::account::loadouts(&ctx, &caller).await?;
    Ok(private(Json(overview).into_response()))
}

#[derive(Debug, Default, serde::Deserialize)]
struct OwnedQuery {
    /// `1` or `true` skips the five-minute cache.
    refresh: Option<String>,
}

/// The catalog items the account can use, widened to every item with the
/// same look. Always 200 once signed in: `status` says when Bungie
/// withholds the inventories or does not answer.
#[debug_handler]
async fn owned(
    State(ctx): State<AppContext>,
    caller: Caller,
    Query(query): Query<OwnedQuery>,
) -> Result<Response, ApiError> {
    let refresh = matches!(query.refresh.as_deref(), Some("1" | "true"));
    let inventory = services::account::owned(&ctx, &caller, refresh).await?;
    Ok(private(Json(inventory).into_response()))
}

/// Puts the ornaments and shaders of an outfit on the gear a character
/// wears now. Always 200 once Bungie could be read, with the run told as
/// it goes, one `WearEvent` per line: the plan (what goes in each slot,
/// what is already settled and why), each change as Bungie answers it,
/// and the end, whose `status` says when Bungie refused wholesale.
#[debug_handler]
async fn wear(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(character_id): Path<String>,
    ApiJson(request): ApiJson<WearRequest>,
) -> Result<Response, ApiError> {
    let received = services::wear::start(&ctx, &caller, character_id, request, None).await?;
    wear_response(received)
}

/// `wear`, on an in-game loadout: the slot (from 0) is equipped, the outfit
/// is put on the gear it holds, and the result is saved back into the slot
/// with the name, icon and color it has. Told like `wear`; the end's
/// `loadout_not_saved` says the gear changed but the slot did not.
#[debug_handler]
async fn wear_loadout(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path((character_id, index)): Path<(String, usize)>,
    ApiJson(request): ApiJson<WearRequest>,
) -> Result<Response, ApiError> {
    let received =
        services::wear::start(&ctx, &caller, character_id, request, Some(index)).await?;
    wear_response(received)
}

fn wear_response(
    received: tokio::sync::mpsc::UnboundedReceiver<dfl_types::wear::Event>,
) -> Result<Response, ApiError> {
    let lines = services::wear::events(received).map(|event| {
        let mut line = serde_json::to_vec(&event)?;
        line.push(b'\n');
        Ok::<_, serde_json::Error>(Bytes::from(line))
    });
    let mut response = Response::new(Body::from_stream(lines));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-ndjson"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/me")
        .add("/", get(show))
        .add("/loadouts", get(loadouts))
        .add("/owned", get(owned))
        .add("/characters/{character_id}/outfit", get(outfit))
        .add("/characters/{character_id}/apply", post(wear))
        .add(
            "/characters/{character_id}/loadouts/{index}/apply",
            post(wear_loadout),
        )
}
