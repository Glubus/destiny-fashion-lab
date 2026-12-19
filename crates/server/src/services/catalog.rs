//! Reading the catalog.

use axum::http::StatusCode;
use dfl_types::{
    catalog::{ItemResponse, RandomPool},
    error::ErrorCode,
    game::Game,
    outfit::{Class, Slot},
};
use loco_rs::{app::AppContext, model::query::PaginationQuery};

use super::{Caller, bounded, session};
use crate::{
    api_error::ApiError,
    dtos::{
        common::Page,
        items::{CatalogItem, item_response, random_pool as random_pool_of},
    },
    limiter,
};
use accounts::ModelExt as _;
use catalog::items::{self, ModelExt as _};
use wardrobe::owned::{Owned, Status};

/// Largest page a client may ask for.
const MAX_PAGE_SIZE: u64 = 100;

/// A page of the catalog. With `owned`, only what the account owns: a 401
/// signed out, a 409 `owned_unavailable` when Bungie cannot tell. Bungie
/// tells it of Destiny 2 alone: an `owned` Destiny 1 page is empty.
pub async fn list(
    ctx: &AppContext,
    caller: &Caller,
    filter: &items::Filter,
    pagination: PaginationQuery,
) -> Result<Page<CatalogItem>, ApiError> {
    let pagination = bounded(pagination, MAX_PAGE_SIZE);
    let owned_only = filter.owned == Some(true);
    let owned = if owned_only && filter.game.unwrap_or_default() == Game::Destiny2 {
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
    let only: Option<&[u32]> = match &owned {
        Some(owned) => Some(&owned.hashes),
        None => owned_only.then_some(&[]),
    };
    let animated_dyes = crate::animated_dyes::of(ctx);
    // What `effect` keeps the shaders of; nothing else reads the table here.
    let effect_dyes = if filter.effect == Some(true) {
        animated_dyes.hashes()
    } else {
        Vec::new()
    };
    let page = items::Model::search(&ctx.db, filter, &pagination, only, &effect_dyes).await?;
    Ok(Page::map_query(page, |item| {
        CatalogItem::new(item, &animated_dyes)
    }))
}

/// Most entries of a kind read at once for a random pool: far above what
/// the catalog holds.
const POOL_LIMIT: u64 = 10_000;

/// Every entry `filter` finds, each as a listing shows it.
async fn every(
    ctx: &AppContext,
    filter: serde_json::Value,
    animated_dyes: &cdn::AnimatedDyes,
) -> Result<Vec<CatalogItem>, ApiError> {
    let filter: items::Filter = serde_json::from_value(filter).map_err(ApiError::internal)?;
    let pagination = PaginationQuery {
        page: 1,
        page_size: POOL_LIMIT,
    };
    let page = items::Model::search(&ctx.db, &filter, &pagination, None, &[]).await?;
    Ok(page
        .page
        .into_iter()
        .map(|item| CatalogItem::new(item, animated_dyes))
        .collect())
}

/// What a random look of `class` draws among: all the shaders, and the
/// non-exotic ornaments of each slot.
pub async fn random_pool(ctx: &AppContext, class: Class) -> Result<RandomPool, ApiError> {
    let animated_dyes = crate::animated_dyes::of(ctx);
    let shaders = every(ctx, serde_json::json!({ "kind": "shader" }), &animated_dyes).await?;
    let mut ornaments = Vec::with_capacity(Slot::ALL.len());
    for slot in Slot::ALL {
        let filter = serde_json::json!({
            "kind": "ornament",
            "class": class.as_str(),
            "slot": slot.as_str(),
            "exotic": false,
        });
        ornaments.push((slot, every(ctx, filter, &animated_dyes).await?));
    }
    Ok(random_pool_of(shaders, ornaments))
}

/// One catalog entry of `game` with its asset, or a 404.
pub async fn item(ctx: &AppContext, game: Game, hash: u32) -> Result<ItemResponse, ApiError> {
    let item = items::Model::find_by_hash(&ctx.db, game, hash).await?;
    Ok(item_response(item, &crate::animated_dyes::of(ctx)))
}
