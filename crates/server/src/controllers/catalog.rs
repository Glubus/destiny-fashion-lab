use loco_rs::prelude::*;

use crate::{
    api_error::ApiError,
    controllers::{private, public},
    dtos::{
        common::{ErrorResponse, Page},
        items::CatalogItem,
    },
    services::{self, Caller},
};
use catalog::items;
use dfl_types::catalog::ItemResponse;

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
        (status = 401, description = "`owned=true` without a signed-in session.", body = ErrorResponse),
        (status = 409, description = "`owned=true` but Bungie could not tell what the account owns (`owned_unavailable`).", body = ErrorResponse),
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
        (status = 404, description = "Unknown hash.", body = ErrorResponse),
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
}
