//! The signed-in user's saved outfits and their own.

use loco_rs::{app::AppContext, model::query::PaginationQuery};

use super::{Caller, bounded, outfits::MAX_PAGE_SIZE, session};
use crate::{
    api_error::ApiError,
    dtos::{
        common::Page,
        outfits::{MyOutfitSummary, OutfitSummary},
    },
};
use wardrobe::outfits::{self, ModelExt as _};
use wardrobe::saved_outfits::{self, ModelExt as _};

/// One page of the saved outfits, the last saved first, as the gallery
/// lists them.
pub async fn list(
    ctx: &AppContext,
    caller: &Caller,
    pagination: PaginationQuery,
) -> Result<Page<OutfitSummary>, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    let pagination = bounded(pagination, MAX_PAGE_SIZE);
    let page = saved_outfits::Model::list(&ctx.db, account, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    Ok(Page::map_query(page, |outfit| {
        OutfitSummary::new(outfit, &mut details)
    }))
}

/// One page of the outfits the account saved while signed in, listed or
/// not, the newest first.
pub async fn mine(
    ctx: &AppContext,
    caller: &Caller,
    pagination: PaginationQuery,
) -> Result<Page<MyOutfitSummary>, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    let pagination = bounded(pagination, MAX_PAGE_SIZE);
    let page = outfits::Model::list_owned(&ctx.db, account, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    Ok(Page::map_query(page, |outfit| {
        MyOutfitSummary::new(outfit, &mut details)
    }))
}

/// The share codes of every outfit the account saved while signed in.
pub async fn mine_codes(ctx: &AppContext, caller: &Caller) -> Result<Vec<String>, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    Ok(outfits::Model::codes_owned(&ctx.db, account).await?)
}

/// The share codes of every saved outfit, the last saved first.
pub async fn codes(ctx: &AppContext, caller: &Caller) -> Result<Vec<String>, ApiError> {
    let account = session::account_id(ctx, caller).await?;
    Ok(saved_outfits::Model::codes(&ctx.db, account).await?)
}

/// Saves an outfit, or takes it off the saved ones; either is fine when
/// already so.
pub async fn set(
    ctx: &AppContext,
    caller: &Caller,
    code: &str,
    saved: bool,
) -> Result<(), ApiError> {
    let account = session::account_id(ctx, caller).await?;
    if saved {
        saved_outfits::Model::add(&ctx.db, account, code).await?;
    } else {
        saved_outfits::Model::remove(&ctx.db, account, code).await?;
    }
    Ok(())
}
