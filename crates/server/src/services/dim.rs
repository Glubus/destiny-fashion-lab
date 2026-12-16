//! Outfits read from DIM links.

use std::{sync::LazyLock, time::Duration};

use axum::http::StatusCode;
use dfl_types::account::Imported;
use loco_rs::app::AppContext;

use crate::{api_error::ApiError, dtos::me::imported};
use wardrobe::dim_loadout::{self, DimLoadout, Link};

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_default()
});

/// The outfit of the DIM loadout `link` leads to.
///
/// # Errors
/// `BadRequest` with the reason for a link that holds no usable loadout, `NotFound` for a share DIM does not have, `DimUnavailable`
/// when `dim.gg` does not answer.
pub async fn import(ctx: &AppContext, link: &str) -> Result<Imported, ApiError> {
    let loadout = match dim_loadout::read_link(link).map_err(wardrobe::Error::from)? {
        Link::Loadout(loadout) => loadout,
        Link::Share(id) => shared(&id).await?,
    };
    imported(loadout.outfit(&ctx.db).await?)
}

/// The loadout of the `dim.gg` share `id`, read from its page.
async fn shared(id: &str) -> Result<DimLoadout, ApiError> {
    let response = CLIENT
        .get(format!("https://dim.gg/{id}"))
        .send()
        .await
        .map_err(ApiError::dim_unavailable)?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found());
    }
    let page = response
        .error_for_status()
        .map_err(ApiError::dim_unavailable)?
        .text()
        .await
        .map_err(ApiError::dim_unavailable)?;
    Ok(dim_loadout::loadout_of_share_page(&page).map_err(wardrobe::Error::from)?)
}
