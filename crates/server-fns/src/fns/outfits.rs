use dfl_types::{
    account::Imported,
    gallery::GalleryPage,
    my_outfits,
    outfit::{CreatedOutfit, NewOutfit, SharedOutfit},
    query::gallery::GalleryQuery,
};
use leptos::{
    prelude::server,
    server_fn::codec::{GetUrl, Json},
};

use crate::FnError;

/// One page of the gallery.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn gallery(query: GalleryQuery) -> Result<GalleryPage, FnError> {
    forward!(gallery(query))
}

/// A saved outfit by share code. Reading it this way never counts a view.
///
/// # Errors
/// `NotFound` for an unknown code.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn outfit(code: String) -> Result<SharedOutfit, FnError> {
    forward!(outfit(code))
}

/// The share codes of the outfits the signed-in account saved.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn saved_codes() -> Result<Vec<String>, FnError> {
    forward!(private saved_codes())
}

/// One page of the outfits the signed-in account saved, newest first.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn saved_page(page: u64) -> Result<GalleryPage, FnError> {
    forward!(private saved_page(page))
}

/// One page of the outfits the signed-in account made, listed or not.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn my_outfits_page(page: u64) -> Result<my_outfits::MyOutfitsPage, FnError> {
    forward!(private my_outfits_page(page))
}

/// The share codes of the outfits the signed-in account made.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn my_outfit_codes() -> Result<Vec<String>, FnError> {
    forward!(private my_outfit_codes())
}

/// Saves an outfit and answers its share code.
///
/// # Errors
/// `Unauthorized`, `InvalidOutfit` (with its `errors` by field),
/// `OutfitLimit`, `RateLimited`.
#[server(prefix = "/rpc", input = Json)]
pub async fn save_outfit(outfit: NewOutfit) -> Result<CreatedOutfit, FnError> {
    forward!(save_outfit(outfit))
}

/// Deletes an outfit its author made.
///
/// # Errors
/// `Unauthorized`, `Forbidden` for another's outfit, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn delete_outfit(code: String) -> Result<(), FnError> {
    forward!(delete_outfit(code))
}

/// Saves (`saved`) or unsaves an outfit for the signed-in account.
///
/// # Errors
/// `Unauthorized`, `NotFound`.
#[server(prefix = "/rpc", input = Json)]
pub async fn set_saved(code: String, saved: bool) -> Result<(), FnError> {
    forward!(set_saved(code, saved))
}

/// The outfit of the DIM loadout a pasted link leads to (a `dim.gg` share, or DIM's import page). A `POST` though it changes
/// nothing: a DIM link holds the whole loadout and can outgrow what a query string may carry.
///
/// # Errors
/// `BadRequest` with the reason for a link without a usable loadout, `NotFound` for an unknown share, `DimUnavailable`.
#[server(prefix = "/rpc", input = Json)]
pub async fn import_dim(link: String) -> Result<Imported, FnError> {
    forward!(import_dim(link))
}
