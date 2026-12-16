use axum::http::StatusCode;
use loco_rs::prelude::*;

use crate::{
    api_error::ApiError,
    controllers::{private, public},
    dtos::{common::Page, items::CatalogItem},
    services::{self, Caller},
};
use catalog::items;
use dfl_types::{catalog::ItemResponse, error::ErrorBody};

/// The newest imported manifest: its version and what it brought.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct ManifestResponse {
    /// The manifest's version string, as the import recorded it.
    pub version: String,
    pub armor: i64,
    pub ornaments: i64,
    pub shaders: i64,
}

/// Reads the newest imported manifest
///
/// The client-side snapshot and the shell's `Check for updates` compare their
/// own version with this one; with nothing imported yet the route answers
/// `404` with an empty body.
#[utoipa::path(
    get,
    path = "/api/manifest",
    tag = "Catalog",
    operation_id = "getManifest",
    responses(
        (status = 200, description = "The newest imported manifest's version and counts.", body = ManifestResponse),
        (status = 404, description = "No manifest has been imported yet."),
    ),
)]
#[debug_handler]
pub(crate) async fn manifest(State(ctx): State<AppContext>) -> Result<Response, ApiError> {
    let Some(import) = queries::manifest_imports::latest(&ctx.db).await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    Ok(Json(ManifestResponse {
        version: import.version,
        armor: import.armor,
        ornaments: import.ornaments,
        shaders: import.shaders,
    })
    .into_response())
}

/// Lists the catalog
///
/// Armor, ornaments, shaders and weapons, sorted by name, one entry per
/// look. With `owned=true` and the session cookie, only what the account
/// owns (answers 401 signed out, 409 `owned_unavailable` when Bungie
/// cannot tell).
#[utoipa::path(
    get,
    path = "/api/catalog",
    tag = "Catalog",
    operation_id = "listCatalog",
    params(
        items::Filter,
        ("page" = Option<u64>, Query, description = "Page number, from 1 (default 1).", minimum = 1),
        ("page_size" = Option<u64>, Query, description = "Entries per page, 1 to 100 (default 25).", minimum = 1, maximum = 100),
    ),
    responses(
        (status = 200, description = "A page of the catalog.", body = Page<CatalogItem>),
        (status = 401, description = "`owned=true` without a signed-in session.", body = ErrorBody),
        (status = 409, description = "`owned=true` but Bungie could not tell what the account owns (`owned_unavailable`).", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn list(
    State(ctx): State<AppContext>,
    caller: Caller,
    Query(filter): Query<items::Filter>,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response, ApiError> {
    let page = services::catalog::list(&ctx, &caller, &filter, pagination).await?;
    let response = Json(page).into_response();
    Ok(if filter.owned == Some(true) {
        private(response)
    } else {
        response
    })
}

/// Reads one catalog entry
///
/// The fields of a catalog entry plus its `season`, `asset` and `dye_slots`.
#[utoipa::path(
    get,
    path = "/api/items/{hash}",
    tag = "Catalog",
    operation_id = "getItem",
    params(("hash" = u32, Path, format = Int64, description = "The item's hash, as in the catalog.")),
    responses(
        (status = 200, description = "The catalog entry.", body = ItemResponse),
        (status = 404, description = "Unknown hash.", body = ErrorBody),
    ),
)]
#[debug_handler]
pub(crate) async fn show(
    State(ctx): State<AppContext>,
    Path(hash): Path<u32>,
) -> Result<Response, ApiError> {
    Ok(Json(services::catalog::item(&ctx, hash).await?).into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api")
        .add("/catalog", get(list).layer(public::cors()))
        .add("/items/{hash}", get(show).layer(public::cors()))
        .add("/manifest", get(manifest).layer(public::cors()))
}
