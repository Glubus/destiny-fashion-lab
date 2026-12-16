use axum::{
    body::Body,
    extract::FromRequestParts,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
        request::Parts,
    },
};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    api_error::{ApiError, ApiJson},
    controllers::public,
    dtos::{
        common::Page,
        outfits::{CreatedOutfit, DimLink, OutfitResponse, OutfitSummary, PreviewWebp},
    },
    services::{self, Caller, session},
};
use dfl_types::error::ErrorBody;
use wardrobe::outfits::{self, NewOutfit};

/// The signed-in account of the request, or a `401`. Read before the body,
/// so that a visitor without a session costs no parsing.
pub(crate) struct SignedIn(pub(crate) i64);

impl FromRequestParts<AppContext> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self, ApiError> {
        let caller = Caller::from_headers(&parts.headers);
        session::account_id(ctx, &caller).await.map(Self)
    }
}

/// Saves an outfit
///
/// Needs a Bungie session cookie: every stored outfit belongs to an
/// account, and a signed-out visitor shares an outfit as a link that holds
/// it (`/look/{link}`) instead of storing it. Answers with the share code;
/// the outfit's page is then `/o/{code}`. Creation is rate limited per
/// account: a burst of saves, then one more every few seconds, with the
/// wait in `Retry-After` once past it (`429`). An account keeps a limited
/// number of outfits (`422`, `outfit_limit`): delete one to save another.
/// Unlike reading, it does not allow other origins (no CORS). The outfit
/// shows its author's Bungie name.
#[utoipa::path(
    post,
    path = "/api/outfits",
    tag = "Outfits",
    operation_id = "createOutfit",
    request_body = NewOutfit,
    responses(
        (status = 201, description = "The outfit was saved.", body = CreatedOutfit),
        (status = 400, description = "The body is not JSON of this shape.", body = ErrorBody),
        (status = 401, description = "No Bungie session cookie.", body = ErrorBody),
        (
            status = 422,
            description = "The outfit does not match the catalog, or the image is not acceptable: `errors` says why, by field. Or the account keeps as many outfits as it may (`error` is `outfit_limit`).",
            body = ErrorBody,
            example = json!({
                "error": "invalid_outfit",
                "description": "The outfit does not match the catalog",
                "errors": { "helmet": "item 1 is not an armor piece", "image": "image is not a WebP" }
            }),
        ),
        (status = 429, description = "Saving too fast: `Retry-After` says for how many seconds.", body = ErrorBody),
    ),
)]
// Takes the body as raw JSON so that a payload of the wrong shape is a 400,
// and only checks against the catalog are a 422.
#[debug_handler]
pub(crate) async fn create(
    State(ctx): State<AppContext>,
    SignedIn(owner): SignedIn,
    ApiJson(body): ApiJson<serde_json::Value>,
) -> Result<Response, ApiError> {
    let created = services::outfits::create(&ctx, owner, || {
        NewOutfit::deserialize(&body).map_err(|err| ApiError::bad_request(err.to_string()))
    })
    .await?;
    Ok((StatusCode::CREATED, Json(created)).into_response())
}

/// Lists the gallery
///
/// Outfits whose authors listed them, never the others.
#[utoipa::path(
    get,
    path = "/api/outfits",
    tag = "Outfits",
    operation_id = "listOutfits",
    params(
        outfits::Filter,
        ("page" = Option<u64>, Query, description = "Page number, from 1 (default 1).", minimum = 1),
        ("page_size" = Option<u64>, Query, description = "Outfits per page, 1 to 50 (default 25).", minimum = 1, maximum = 50),
    ),
    responses((status = 200, description = "A page of the gallery.", body = Page<OutfitSummary>)),
)]
#[debug_handler]
pub(crate) async fn list(
    State(ctx): State<AppContext>,
    Query(filter): Query<outfits::Filter>,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response, ApiError> {
    let page = services::outfits::gallery(&ctx, &filter, pagination).await?;
    Ok(Json(page).into_response())
}

/// Reads an outfit's preview image
///
/// A 1200×630 WebP, cached for a year: an outfit's image never changes.
#[utoipa::path(
    get,
    path = "/api/outfits/{code}/image",
    tag = "Outfits",
    operation_id = "getOutfitImage",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 200, description = "The preview.", content_type = "image/webp", body = inline(PreviewWebp)),
        (status = 404, description = "Unknown code, or the outfit has no preview.", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn image(
    State(ctx): State<AppContext>,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    let bytes = services::outfits::image(&ctx, &code).await?;
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        "image/webp".parse().map_err(ApiError::internal)?,
    );
    headers.insert(
        CACHE_CONTROL,
        "public, max-age=31536000, immutable"
            .parse()
            .map_err(ApiError::internal)?,
    );
    Ok(response)
}

/// Opens an outfit's fashion in DIM
///
/// The address of a fashion-only loadout for Destiny Item Manager: the ornament and shader of each armor slot, applied to whatever
/// armor the player has equipped. A slot without an ornament or shader leaves that plug as it is. The weapon is not included: DIM
/// applies such loadouts to armor only.
#[utoipa::path(
    get,
    path = "/api/outfits/{code}/dim",
    tag = "Outfits",
    operation_id = "getOutfitDimLink",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 200, description = "The DIM address.", body = DimLink),
        (status = 404, description = "Unknown code.", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn dim(
    State(ctx): State<AppContext>,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    Ok(Json(services::outfits::dim(&ctx, &code).await?).into_response())
}

/// Reads an outfit
///
/// Listed or not: whoever has the code can read it. Outfits saved before
/// sign-in was required stay readable.
#[utoipa::path(
    get,
    path = "/api/outfits/{code}",
    tag = "Outfits",
    operation_id = "getOutfit",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 200, description = "The outfit.", body = OutfitResponse),
        (status = 404, description = "Unknown code.", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn show(
    State(ctx): State<AppContext>,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    Ok(Json(services::outfits::show(&ctx, &code).await?).into_response())
}

/// Deletes an outfit
///
/// Only the account that saved it can, with its session cookie. The
/// outfit goes for everyone: it leaves the gallery, the favorites of those
/// who saved it, and its preview image is deleted. Outfits saved before
/// sign-in was required have no owner and cannot be deleted. Does not allow
/// other origins (no CORS).
#[utoipa::path(
    delete,
    path = "/api/outfits/{code}",
    tag = "Outfits",
    operation_id = "deleteOutfit",
    params(("code" = String, Path, description = "The outfit's share code.", example = "AbCd1234")),
    responses(
        (status = 204, description = "The outfit is deleted."),
        (status = 401, description = "No Bungie session cookie.", body = ErrorBody),
        (status = 403, description = "The outfit belongs to someone else, or to nobody.", body = ErrorBody),
        (status = 404, description = "Unknown code.", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn remove(
    State(ctx): State<AppContext>,
    caller: Caller,
    Path(code): Path<String>,
) -> Result<Response, ApiError> {
    services::outfits::remove(&ctx, &caller, &code).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// # Panics
/// At boot, when `settings.outfit_rate` is missing or has a zero limit.
pub fn routes(ctx: &AppContext) -> Routes {
    // Fails at boot, not on the first save.
    let _ = services::limits::of(ctx);
    Routes::new()
        .prefix("/api/outfits")
        .add("/", get(list).layer(public::cors()).merge(post(create)))
        .add(
            "/{code}",
            get(show).layer(public::cors()).merge(delete(remove)),
        )
        .add("/{code}/image", get(image).layer(public::cors()))
        .add("/{code}/dim", get(dim).layer(public::cors()))
}
