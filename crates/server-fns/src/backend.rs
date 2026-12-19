//! What the server does for the functions. The server implements [`Backend`]
//! and puts it in the context of every request and render; the bodies of the
//! functions only forward to it, so this crate names no database, no Bungie
//! client and no cache.

use std::sync::Arc;

use dfl_types::{
    account::{Imported, Me},
    catalog::{CatalogPage, ItemResponse, RandomPool},
    gallery::GalleryPage,
    game::Game,
    loadouts::Overview,
    my_outfits::MyOutfitsPage,
    outfit::{Class, CreatedOutfit, NewOutfit, Payload, SharedOutfit},
    owned::Inventory,
    query::{catalog::CatalogQuery, gallery::GalleryQuery},
    social::{Comment, Social},
    wear::Event,
};
use futures_util::stream::BoxStream;
use http::request::Parts;
use leptos::prelude::use_context;

use crate::{FnError, rpc_options};

/// One method per function, each given the request it answers (`who` holds
/// the session cookie and the peer address) and answering what the REST
/// route of the same name answers.
#[async_trait::async_trait]
pub trait Backend: Send + Sync + 'static {
    async fn catalog(&self, who: &Parts, query: CatalogQuery) -> Result<CatalogPage, FnError>;
    async fn item(&self, who: &Parts, game: Game, hash: u32) -> Result<ItemResponse, FnError>;
    /// What a random look of `class` draws among. No REST twin: only the app
    /// asks.
    async fn dice_pool(&self, who: &Parts, class: Class) -> Result<RandomPool, FnError>;
    async fn gallery(&self, who: &Parts, query: GalleryQuery) -> Result<GalleryPage, FnError>;
    /// A saved outfit, read by the browser: no view is counted.
    async fn outfit(&self, who: &Parts, code: String) -> Result<SharedOutfit, FnError>;
    /// A saved outfit, read to render its page: counts one view per visitor
    /// and hour. Only the server render calls it; it is not a function.
    async fn outfit_page(&self, who: &Parts, code: String) -> Result<SharedOutfit, FnError>;
    /// The outfit a share link holds, checked against the catalog. Only the
    /// server render calls it; the browser decodes the link itself.
    async fn look(&self, who: &Parts, link: String) -> Result<Payload, FnError>;

    async fn saved_codes(&self, who: &Parts) -> Result<Vec<String>, FnError>;
    async fn saved_page(&self, who: &Parts, page: u64) -> Result<GalleryPage, FnError>;
    async fn my_outfits_page(&self, who: &Parts, page: u64) -> Result<MyOutfitsPage, FnError>;
    async fn my_outfit_codes(&self, who: &Parts) -> Result<Vec<String>, FnError>;
    async fn me(&self, who: &Parts) -> Result<Me, FnError>;
    async fn character_outfit(&self, who: &Parts, id: String) -> Result<Imported, FnError>;
    async fn import_dim(&self, who: &Parts, link: String) -> Result<Imported, FnError>;
    async fn loadouts_overview(&self, who: &Parts) -> Result<Overview, FnError>;
    async fn owned(&self, who: &Parts) -> Result<Inventory, FnError>;

    async fn save_outfit(&self, who: &Parts, outfit: NewOutfit) -> Result<CreatedOutfit, FnError>;
    async fn delete_outfit(&self, who: &Parts, code: String) -> Result<(), FnError>;
    async fn set_saved(&self, who: &Parts, code: String, saved: bool) -> Result<(), FnError>;
    async fn outfit_social(&self, who: &Parts, code: String) -> Result<Social, FnError>;
    async fn set_liked(&self, who: &Parts, code: String, liked: bool) -> Result<Social, FnError>;
    async fn add_comment(&self, who: &Parts, code: String, body: String)
    -> Result<Comment, FnError>;
    async fn delete_comment(&self, who: &Parts, id: i64) -> Result<(), FnError>;
    async fn set_tags(
        &self,
        who: &Parts,
        code: String,
        tags: Vec<String>,
    ) -> Result<Vec<String>, FnError>;
    /// Ends the session; the answer is the `Set-Cookie` value that clears
    /// it, which only the server knows how to spell.
    async fn sign_out(&self, who: &Parts) -> Result<Option<String>, FnError>;
    /// Puts `payload` on a character's gear, or on the gear of its in-game
    /// loadout `loadout` (from 0), which is then saved. An error is for what
    /// is known before the run starts; each event is one step of the run,
    /// and an `Err` item ends it.
    async fn wear(
        &self,
        who: &Parts,
        id: String,
        payload: Payload,
        code: Option<String>,
        loadout: Option<usize>,
    ) -> Result<BoxStream<'static, Result<Event, FnError>>, FnError>;
}

/// The `Backend` the server provides, as it sits in the context.
pub type Shared = Arc<dyn Backend>;

/// The backend and the request, from the context of a call or a render.
///
/// # Errors
/// A 500 when the server did not provide them: a wiring mistake, not a panic.
pub fn backend() -> Result<(Shared, Parts), FnError> {
    use_context::<Shared>()
        .zip(use_context::<Parts>())
        .ok_or_else(|| {
            FnError::api(
                dfl_types::error::ErrorCode::InternalServerError,
                "The server is not set up to answer this.",
            )
        })
}

/// A saved outfit, read to render the page that shows it: counts one view
/// per visitor and hour. Only a server render calls it; it is no function,
/// so a browser cannot count a view by calling it.
///
/// # Errors
/// `NotFound` for an unknown code.
pub async fn outfit_for_page(code: String) -> Result<SharedOutfit, FnError> {
    let (backend, who) = backend()?;
    backend.outfit_page(&who, code).await
}

/// The outfit a share link holds, checked against the catalog, to render
/// the page that shows it. Only a server render calls it.
///
/// # Errors
/// `NotFound` for a link the server refuses.
pub async fn look_for_page(link: String) -> Result<Payload, FnError> {
    let (backend, who) = backend()?;
    backend.look(&who, link).await
}

/// Gives the HTTP answer of an `Api` error its status and `Retry-After`.
/// Only for a call made over HTTP: a render that runs a function in place
/// keeps the status of its own page.
pub fn respond<T>(result: Result<T, FnError>) -> Result<T, FnError> {
    if let (
        Err(FnError::Api {
            status,
            retry_after,
            ..
        }),
        Some(options),
    ) = (&result, rpc_options())
    {
        if let Ok(status) = http::StatusCode::from_u16(*status) {
            options.set_status(status);
        }
        if let Some(seconds) = retry_after {
            options.insert_header(http::header::RETRY_AFTER, (*seconds).into());
        }
    }
    result
}

/// Adds a `Set-Cookie` to the answer. A value that is not a header is dropped.
pub fn set_cookie(value: &str) {
    if let (Some(options), Ok(value)) = (rpc_options(), http::HeaderValue::from_str(value)) {
        options.append_header(http::header::SET_COOKIE, value);
    }
}

/// One line of the wear stream: the event as JSON, then a newline.
///
/// # Errors
/// A 500 if the event cannot be written.
pub fn event_line(event: &Event) -> Result<Vec<u8>, FnError> {
    let mut line = serde_json::to_vec(event)
        .map_err(|_| FnError::api(dfl_types::error::ErrorCode::InternalServerError, ""))?;
    line.push(b'\n');
    Ok(line)
}

/// Marks the answer of an account read as private and not to be stored.
pub fn no_store() {
    if let Some(options) = rpc_options() {
        options.insert_header(
            http::header::CACHE_CONTROL,
            http::HeaderValue::from_static("private, no-store"),
        );
    }
}
