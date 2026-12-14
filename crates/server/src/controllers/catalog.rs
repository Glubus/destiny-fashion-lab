use axum::http::{HeaderMap, StatusCode};
use loco_rs::{controller::ErrorDetail, prelude::*};

use crate::models::accounts::ModelExt as _;
use crate::models::items::ModelExt as _;
use crate::{
    bungie::limiter::Limiter,
    controllers::{
        me::{refused, signed_in},
        public,
    },
    dtos::{
        common::{ErrorResponse, Page},
        items::{CatalogItem, ItemResponse},
    },
    models::{
        animated_dyes::AnimatedDyes,
        items,
        owned::{Owned, Status},
    },
};

/// Largest page a client may ask for.
const MAX_PAGE_SIZE: u64 = 100;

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
    headers: HeaderMap,
    Query(filter): Query<items::Filter>,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Response> {
    let pagination = super::bounded(pagination, MAX_PAGE_SIZE);
    let owned = if filter.owned == Some(true) {
        let (client, signed) = signed_in(&ctx, &headers).await?;
        Limiter::of(&ctx).hit(signed.account.id).map_err(refused)?;
        let owned = Owned::of_account(
            &ctx,
            &client,
            &signed.access_token,
            signed.account.id,
            signed.account.destiny_membership(),
            false,
        )
        .await?;
        if owned.status != Status::Ready {
            return Err(Error::CustomError(
                StatusCode::CONFLICT,
                ErrorDetail::new(
                    "owned_unavailable",
                    "Bungie could not tell what this account owns",
                ),
            ));
        }
        Some(owned)
    } else {
        None
    };
    let page = items::Model::search(
        &ctx.db,
        &filter,
        &pagination,
        owned.as_ref().map(|o| o.hashes.as_slice()),
    )
    .await?;
    let animated_dyes = AnimatedDyes::of(&ctx);
    let response = format::json(Page::map_query(page, |item| {
        CatalogItem::new(item, &animated_dyes)
    }))?;
    Ok(if owned.is_some() {
        let mut response = response;
        response.headers_mut().insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("private, no-store"),
        );
        response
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
pub(crate) async fn show(State(ctx): State<AppContext>, Path(hash): Path<u32>) -> Result<Response> {
    let item = items::Model::find_by_hash(&ctx.db, hash).await?;
    format::json(ItemResponse::new(item, &AnimatedDyes::of(&ctx)))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api")
        .add("/catalog", get(list).layer(public::cors()))
        .add("/items/{hash}", get(show).layer(public::cors()))
}
