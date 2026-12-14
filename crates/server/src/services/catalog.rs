//! Reading the catalog.

use axum::http::StatusCode;
use dfl_types::{catalog::ItemResponse, error::ErrorCode};
use loco_rs::{app::AppContext, model::query::PaginationQuery};

use super::{Caller, bounded, session};
use crate::{
    api_error::ApiError,
    dtos::{
        common::Page,
        items::{CatalogItem, item_response},
    },
    limiter,
};
use accounts::ModelExt as _;
use catalog::items::{self, ModelExt as _};
use wardrobe::owned::{Owned, Status};

/// Largest page a client may ask for.
const MAX_PAGE_SIZE: u64 = 100;

/// A page of the catalog. With `owned`, only what the account owns: a 401
/// signed out, a 409 `owned_unavailable` when Bungie cannot tell.
pub async fn list(
    ctx: &AppContext,
    caller: &Caller,
    filter: &items::Filter,
    pagination: PaginationQuery,
) -> Result<Page<CatalogItem>, ApiError> {
    let pagination = bounded(pagination, MAX_PAGE_SIZE);
    let owned = if filter.owned == Some(true) {
        let (client, signed) = session::signed_in(ctx, caller).await?;
        limiter::of(ctx)
            .hit(signed.account.id)
            .map_err(session::refused)?;
        let owned = Owned::of_account(
            ctx,
            &client,
            &signed.access_token,
            signed.account.id,
            signed.account.destiny_membership(),
            false,
        )
        .await?;
        if owned.status != Status::Ready {
            return Err(ApiError::custom(
                StatusCode::CONFLICT,
                ErrorCode::OwnedUnavailable,
                "Bungie could not tell what this account owns",
            ));
        }
        Some(owned)
    } else {
        None
    };
    let animated_dyes = crate::animated_dyes::of(ctx);
    // What `effect` keeps the shaders of; nothing else reads the table here.
    let effect_dyes = if filter.effect == Some(true) {
        animated_dyes.hashes()
    } else {
        Vec::new()
    };
    let page = items::Model::search(
        &ctx.db,
        filter,
        &pagination,
        owned.as_ref().map(|o| o.hashes.as_slice()),
        &effect_dyes,
    )
    .await?;
    Ok(Page::map_query(page, |item| {
        CatalogItem::new(item, &animated_dyes)
    }))
}

/// One catalog entry with its asset, or a 404.
pub async fn item(ctx: &AppContext, hash: u32) -> Result<ItemResponse, ApiError> {
    let item = items::Model::find_by_hash(&ctx.db, hash).await?;
    Ok(item_response(item, &crate::animated_dyes::of(ctx)))
}
