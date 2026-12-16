//! Saved outfits: the gallery, reading one, saving, deleting.

use std::net::IpAddr;

use axum::http::StatusCode;
use dfl_types::{error::ErrorCode, outfit::SharedOutfit};
use loco_rs::{app::AppContext, model::query::PaginationQuery};
use sea_orm::DatabaseConnection;

use super::{Caller, bounded, limits, session};
use crate::{
    api_error::ApiError,
    client_ip::ClientIp,
    dtos::{
        common::Page,
        outfits::{CreatedOutfit, DimLink, OutfitResponse, OutfitSummary, reread, shared_outfit},
    },
};
use accounts::sessions::{self, ModelExt as _};
use wardrobe::outfits::{self, ModelExt as _, NewOutfit};

/// Largest gallery page a client may ask for.
pub(crate) const MAX_PAGE_SIZE: u64 = 50;

/// One page of the gallery: the listed outfits, never the others.
pub async fn gallery(
    ctx: &AppContext,
    filter: &outfits::Filter,
    pagination: PaginationQuery,
) -> Result<Page<OutfitSummary>, ApiError> {
    let pagination = bounded(pagination, MAX_PAGE_SIZE);
    let page = outfits::Model::list(&ctx.db, filter, &pagination).await?;
    let mut details = outfits::Model::details(&ctx.db, &page.page).await?;
    Ok(Page::map_query(page, |outfit| {
        OutfitSummary::new(outfit, &mut details)
    }))
}

/// An outfit, listed or not: whoever has the code can read it.
pub async fn show(ctx: &AppContext, code: &str) -> Result<OutfitResponse, ApiError> {
    let outfit = outfits::Model::find_by_code(&ctx.db, code).await?;
    let author = outfit.author(&ctx.db).await?;
    let saves = outfit.save_count(&ctx.db).await?;
    Ok(OutfitResponse::new(outfit, author, saves))
}

/// The DIM address that puts the fashion of the outfit `code` on the gear a player has equipped.
pub async fn dim(ctx: &AppContext, code: &str) -> Result<DimLink, ApiError> {
    let outfit = outfits::Model::find_by_code(&ctx.db, code).await?;
    let payload: dfl_types::outfit::Payload = reread(&outfit.payload)?;
    Ok(DimLink {
        url: dfl_types::dim::fashion_url(&payload, &outfit.name),
    })
}

/// The bytes of an outfit's preview image.
pub async fn image(ctx: &AppContext, code: &str) -> Result<Vec<u8>, ApiError> {
    let outfit = outfits::Model::find_by_code(&ctx.db, code).await?;
    Ok(outfit.image(&ctx.storage).await?)
}

/// Deletes the outfit `code`, which only its author may.
pub async fn remove(ctx: &AppContext, caller: &Caller, code: &str) -> Result<(), ApiError> {
    let account = session::account_id(ctx, caller).await?;
    let outfit = outfits::Model::find_by_code(&ctx.db, code).await?;
    if outfit.owner_id != Some(account) {
        return Err(ApiError::custom(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "Only the author can delete an outfit",
        ));
    }
    outfit.remove(&ctx.db, &ctx.storage).await?;
    Ok(())
}

/// Saves an outfit for `owner`: its rate and number are limited. `parse`
/// reads the outfit, and runs once the limits allow it, so that a refused
/// visitor costs no parsing.
pub async fn create(
    ctx: &AppContext,
    owner: i64,
    parse: impl FnOnce() -> Result<NewOutfit, ApiError>,
) -> Result<CreatedOutfit, ApiError> {
    let limits = limits::of(ctx);
    if let Err(wait) = limits.take(owner) {
        let seconds = wait.as_secs() + 1;
        return Err(ApiError::custom(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorCode::RateLimited,
            format!("Too many requests: try again in {seconds} seconds"),
        )
        .retry_after(seconds));
    }
    // A few concurrent saves may overshoot the cap by the burst, no more.
    if outfits::Model::count_owned(&ctx.db, owner).await? >= limits.max_per_account {
        return Err(ApiError::custom(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::OutfitLimit,
            format!(
                "You keep {} outfits, the most allowed: delete one to save another",
                limits.max_per_account
            ),
        ));
    }
    let outfit = parse()?;
    let mut problems = outfit.problems(&ctx.db).await?;
    let image = match outfit.preview() {
        Ok(image) => image,
        Err(problem) => {
            problems.insert(problem);
            None
        }
    };
    if !problems.is_empty() {
        return Err(ApiError::invalid_outfit(problems.into_fields()));
    }
    let outfit =
        outfits::Model::create(&ctx.db, &ctx.storage, &outfit, image.as_ref(), owner).await?;
    Ok(CreatedOutfit { code: outfit.code })
}

/// Who is asking, for counting a view once per hour: the account of a valid
/// session (a cookie anyone can make up proves nothing), else the network:
/// an IPv6 address stands for its /64, which one subscriber holds whole.
async fn visitor(db: &DatabaseConnection, session: Option<&str>, ip: Option<IpAddr>) -> String {
    if let Some(token) = session
        && let Ok(Some(account)) = sessions::Model::account_id(db, token).await
    {
        return format!("account:{account}");
    }
    ip.map_or_else(
        || "unknown".to_owned(),
        |ip| format!("ip:{}", ClientIp::bucket(ip)),
    )
}

/// The outfit as the page of `/o/{code}` reads it. Counts as a view, once
/// per hour for the same visitor.
pub async fn page(
    ctx: &AppContext,
    ledger: &outfits::ViewLedger,
    caller: &Caller,
    code: &str,
) -> Result<SharedOutfit, ApiError> {
    let visitor = visitor(&ctx.db, caller.session(), caller.ip()).await;
    let outfit = outfits::Model::find_and_count_view(&ctx.db, code, ledger, &visitor).await?;
    shared_outfit(outfit).ok_or_else(ApiError::not_found)
}

/// The outfit a share link holds, for `/look/{link}`: decoded and checked
/// like an outfit to save. Nothing is stored and no view is counted; a link
/// that does not pass is a 404.
pub async fn look(ctx: &AppContext, link: &str) -> Result<dfl_types::outfit::Payload, ApiError> {
    let payload = state::link::decode(link).ok_or_else(ApiError::not_found)?;
    // The server's own reading of the same JSON (the format is shared).
    let stored: outfits::Payload =
        serde_json::from_value(serde_json::to_value(&payload).map_err(ApiError::internal)?)
            .map_err(|_| ApiError::not_found())?;
    if stored.problems(&ctx.db).await?.is_empty() {
        Ok(payload)
    } else {
        Err(ApiError::not_found())
    }
}
