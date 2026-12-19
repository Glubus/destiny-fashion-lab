use dfl_types::{
    catalog::{CatalogPage, ItemResponse, RandomPool},
    game::Game,
    outfit::Class,
    query::catalog::CatalogQuery,
};
use leptos::{prelude::server, server_fn::codec::GetUrl};

use crate::FnError;

/// One page of catalog search. An `owned` search is the account's.
///
/// # Errors
/// `Unauthorized` or `OwnedUnavailable` when an `owned` search cannot be
/// answered.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn catalog(query: CatalogQuery) -> Result<CatalogPage, FnError> {
    if query.owned {
        crate::backend::no_store();
    }
    forward!(catalog(query))
}

/// An item of `game` with its display data and what the viewer loads for
/// it. Without `game` (a page loaded before Destiny 1 came), Destiny 2's.
///
/// # Errors
/// `NotFound` for a hash the catalog does not have in that game.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn item(hash: u32, #[server(default)] game: Game) -> Result<ItemResponse, FnError> {
    forward!(item(game, hash))
}

/// Every shader and every non-exotic ornament a random look of `class`
/// can draw, for the browser to draw among locally.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn dice_pool(class: Class) -> Result<RandomPool, FnError> {
    forward!(dice_pool(class))
}
