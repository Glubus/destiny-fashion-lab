use super::{get, url};
use crate::api::query;
use crate::outfit::Label;
use dfl_types::catalog::{CatalogPage, CatalogQuery};

/// What [`catalog`] fails with when the server cannot filter by
/// ownership (signed out, or Bungie cannot say): the caller falls back
/// to the whole list, quietly.
pub const OWNED_REFUSED: &str = "owned filter refused";

/// # Errors
/// Network or HTTP failure, unexpected body; [`OWNED_REFUSED`] when an
/// `owned` search is answered 401 or 409.
pub async fn catalog(query: CatalogQuery) -> Result<CatalogPage, String> {
    let response = reqwest::get(url(&format!("/api/catalog?{}", query::catalog(&query))))
        .await
        .map_err(|e| e.to_string())?;
    if query.owned && matches!(response.status().as_u16(), 401 | 409) {
        return Err(OWNED_REFUSED.to_owned());
    }
    let bytes = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// An item's display data and what the viewer needs to load it.
///
/// # Errors
/// Network or HTTP failure, unexpected body.
pub async fn item(hash: u32) -> Result<(Label, viewer::CatalogItem), String> {
    let bytes = get(&format!("/api/items/{hash}"))
        .await?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    let label = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let item = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok((label, item))
}
