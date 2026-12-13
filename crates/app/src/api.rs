//! Data access. In the browser: our HTTP API. On the server: the outfit
//! loader the server provides as context, so `/o/{code}` renders without a
//! round trip.

use std::{future::Future, pin::Pin, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::outfit::{Class, Kind, Label, Payload, SharedOutfit, Slot};

/// Boxed future of the server's outfit loader.
pub type OutfitFuture = Pin<Box<dyn Future<Output = Option<SharedOutfit>> + Send>>;

/// Loads a saved outfit by code during server rendering. Provided as
/// context by the server.
#[derive(Clone)]
pub struct OutfitSource(pub Arc<dyn Fn(String) -> OutfitFuture + Send + Sync>);

/// Boxed future of the server's look loader.
pub type LookFuture = Pin<Box<dyn Future<Output = Option<Payload>> + Send>>;

/// Reads the outfit a share link holds (see [`crate::link`]) during server
/// rendering: decoded, then checked against the catalog like a saved outfit;
/// `None` for a link the server refuses. Provided as context by the server.
#[derive(Clone)]
pub struct LookSource(pub Arc<dyn Fn(String) -> LookFuture + Send + Sync>);

/// Whether the request for the page carried a session cookie. Provided as
/// context by the server so the page can lay out the signed-in view before
/// it learns who is signed in; a hint only, the session may have ended.
#[derive(Debug, Clone, Copy)]
pub struct SessionHint(pub bool);

/// The site's origin (`https://host`, no trailing slash) for the absolute
/// URLs of `og:` tags and API examples. Provided as context by the server
/// from `settings.site.public_url`.
#[derive(Debug, Clone)]
pub struct PublicUrl(pub String);

/// Boxed future of the server's gallery loader.
pub type GalleryFuture = Pin<Box<dyn Future<Output = Option<GalleryPage>> + Send>>;

/// Loads a gallery page during server rendering. Provided as context by
/// the server.
#[derive(Clone)]
pub struct GallerySource(pub Arc<dyn Fn(GalleryQuery) -> GalleryFuture + Send + Sync>);

/// Gallery order, as the API's `sort` parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GallerySort {
    #[default]
    Recent,
    Popular,
}

impl GallerySort {
    pub const ALL: [Self; 2] = [Self::Recent, Self::Popular];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Popular => "popular",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Popular => "Popular",
        }
    }
}

/// What the gallery shows: an order, a class, a page (from 1), and
/// optionally one creator's outfits (an account id), which `/creator/{id}`
/// shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryQuery {
    pub sort: GallerySort,
    pub class: Option<Class>,
    pub page: u64,
    pub author: Option<i64>,
}

impl Default for GalleryQuery {
    fn default() -> Self {
        Self {
            sort: GallerySort::default(),
            class: None,
            page: 1,
            author: None,
        }
    }
}

impl GalleryQuery {
    /// Outfits per page.
    pub const PAGE_SIZE: u64 = 12;

    /// Reads the parameters of the `/gallery` URL (`sort`, `class`, `page`);
    /// a missing or unknown value is the default.
    #[must_use]
    pub fn from_params(get: impl Fn(&str) -> Option<String>) -> Self {
        let sort = get("sort")
            .and_then(|s| GallerySort::ALL.into_iter().find(|v| v.as_str() == s))
            .unwrap_or_default();
        let class = get("class").and_then(|c| Class::ALL.into_iter().find(|v| v.as_str() == c));
        let page = get("page")
            .and_then(|p| p.parse().ok())
            .filter(|&p| p >= 1)
            .unwrap_or(1);
        Self {
            sort,
            class,
            page,
            author: None,
        }
    }

    /// Query string of `GET /api/outfits`.
    #[must_use]
    pub fn api_query(&self) -> String {
        let mut query = format!(
            "sort={}&page={}&page_size={}",
            self.sort.as_str(),
            self.page,
            Self::PAGE_SIZE
        );
        if let Some(class) = self.class {
            query.push_str("&class=");
            query.push_str(class.as_str());
        }
        if let Some(author) = self.author {
            query.push_str(&format!("&author={author}"));
        }
        query
    }

    /// The page showing this query, defaults left out: `/gallery`, or
    /// `/creator/{id}` for one creator's.
    #[must_use]
    pub fn href(&self) -> String {
        let mut params = Vec::new();
        if self.sort != GallerySort::default() {
            params.push(format!("sort={}", self.sort.as_str()));
        }
        if let Some(class) = self.class {
            params.push(format!("class={}", class.as_str()));
        }
        if self.page > 1 {
            params.push(format!("page={}", self.page));
        }
        let base = match self.author {
            Some(author) => format!("/creator/{author}"),
            None => "/gallery".to_owned(),
        };
        if params.is_empty() {
            base
        } else {
            format!("{base}?{}", params.join("&"))
        }
    }

    /// The same view of one creator's outfits, back on the first page.
    #[must_use]
    pub fn with_author(self, author: Option<i64>) -> Self {
        Self {
            author,
            page: 1,
            ..self
        }
    }

    /// The same view in another order, back on the first page.
    #[must_use]
    pub fn with_sort(self, sort: GallerySort) -> Self {
        Self {
            sort,
            page: 1,
            ..self
        }
    }

    /// The same view of another class (`None`: all), back on the first page.
    #[must_use]
    pub fn with_class(self, class: Option<Class>) -> Self {
        Self {
            class,
            page: 1,
            ..self
        }
    }

    #[must_use]
    pub fn with_page(self, page: u64) -> Self {
        Self { page, ..self }
    }
}

/// An outfit in the gallery, as `GET /api/outfits` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryEntry {
    pub code: String,
    pub name: String,
    /// `titan`, `hunter` or `warlock`.
    pub class: String,
    /// `male` or `female`.
    pub body: String,
    pub views: u64,
    /// Accounts that saved it.
    pub saves: u64,
    /// Runs of "Wear in game" started from it.
    pub wears: u64,
    /// Path of the preview image on the server, if it has one.
    pub image: Option<String>,
    /// Bungie name of whoever saved it signed in.
    pub author: Option<String>,
    /// Account id of that author: their page is `/creator/{author_id}`.
    #[serde(default)]
    pub author_id: Option<i64>,
    /// The pieces the outfit visibly wears, to tell the viewer which they own.
    #[serde(default)]
    pub look: Vec<Piece>,
}

/// A piece the guardian visibly wears: the ornament when one is applied,
/// else the piece itself, with its shader. The same shape in the gallery's
/// summaries and in `GET /api/me/loadouts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub shader: Option<Swatch>,
    /// Catalog hash of what is shown (the ornament if one is applied), to
    /// test it against what the viewer owns.
    #[serde(default)]
    pub hash: Option<u32>,
    /// A piece of an in-game loadout no longer in the inventory or vault.
    #[serde(default)]
    pub gone: bool,
}

/// A shader on a piece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swatch {
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub hash: Option<u32>,
}

impl GalleryEntry {
    /// The page of the entry's author, when it has one.
    #[must_use]
    pub fn author_href(&self) -> Option<String> {
        self.author_id.map(|id| format!("/creator/{id}"))
    }

    /// "Female Hunter".
    #[must_use]
    pub fn label(&self) -> String {
        fn capitalized(word: &str) -> String {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
        format!("{} {}", capitalized(&self.body), capitalized(&self.class))
    }
}

/// One page of `GET /api/outfits`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryPage {
    pub items: Vec<GalleryEntry>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

/// A catalog entry in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub hash: u32,
    pub name: String,
    pub icon: Option<String>,
    pub exotic: bool,
    /// Where the item comes from; `null` when unknown.
    #[serde(default)]
    pub source: Option<String>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
}

impl CatalogEntry {
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
        }
    }
}

/// One page of `GET /api/catalog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<CatalogEntry>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

/// A catalog search. `slot` is `None` for the weapon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogQuery {
    pub kind: Kind,
    pub class: Class,
    pub slot: Option<Slot>,
    pub text: String,
    pub page: u64,
    /// Only what the signed-in account owns (`owned=true`).
    pub owned: bool,
}

impl CatalogQuery {
    pub const PAGE_SIZE: u64 = 48;

    /// Query string of `GET /api/catalog`. Shaders and weapons fit every
    /// class and slot.
    #[must_use]
    pub fn query_string(&self) -> String {
        let mut query = format!(
            "kind={}&page={}&page_size={}",
            self.kind.as_str(),
            self.page,
            Self::PAGE_SIZE
        );
        if let Some(slot) = self.slot
            && self.kind.per_slot()
        {
            query.push_str(&format!(
                "&class={}&slot={}",
                self.class.as_str(),
                slot.as_str()
            ));
        }
        let text = self.text.trim();
        if !text.is_empty() {
            query.push_str("&q=");
            query.push_str(&encode_component(text));
        }
        if self.owned {
            query.push_str("&owned=true");
        }
        query
    }
}

/// Percent-encodes a query string value.
pub(crate) fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Full URL of a Bungie icon path.
#[must_use]
pub fn icon_url(icon: &str) -> String {
    // The server serves the icons folder as WebP; other paths (Bungie's
    // placeholder images) stay on bungie.net.
    if icon.starts_with("/common/destiny2_content/icons/") {
        format!("/cdn{icon}")
    } else {
        format!("https://www.bungie.net{icon}")
    }
}

/// Why a save failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// Refused by validation: message by field (`name` or a slot).
    Invalid(Vec<(String, String)>),
    /// Anything else, as a message.
    Other(String),
}

/// The loader of `/o/{code}`: the server's [`OutfitSource`] during server
/// rendering, the API in the browser.
pub fn outfit_loader() -> impl Fn(String) -> OutfitFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<OutfitSource>();
        move |code: String| -> OutfitFuture {
            match &source {
                Some(source) => (source.0)(code),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |code: String| -> OutfitFuture {
            #[cfg(feature = "hydrate")]
            {
                Box::pin(send_wrapper::SendWrapper::new(async move {
                    client::outfit(&code).await
                }))
            }
            #[cfg(not(feature = "hydrate"))]
            {
                let _ = code;
                Box::pin(async { None })
            }
        }
    }
}

/// The loader of `/look/{link}`: the server's [`LookSource`] during server
/// rendering. In the browser the link is only decoded: nothing is stored
/// there and the page is the visitor's own, so the catalog check the server
/// made when it rendered the page is not repeated.
pub fn look_loader() -> impl Fn(String) -> LookFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<LookSource>();
        move |link: String| -> LookFuture {
            match &source {
                Some(source) => (source.0)(link),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |link: String| -> LookFuture { Box::pin(async move { crate::link::decode(&link) }) }
    }
}

/// The loader of the site's origin: the server's [`PublicUrl`] during
/// server rendering, the address bar's origin in the browser. Takes `()`
/// to fit `Resource::new`.
pub fn origin_loader() -> impl Fn(()) -> OriginFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    let origin = leptos::prelude::use_context::<PublicUrl>()
        .map(|url| url.0)
        .unwrap_or_default();
    #[cfg(not(feature = "ssr"))]
    let origin = {
        #[cfg(feature = "hydrate")]
        {
            client::origin()
        }
        #[cfg(not(feature = "hydrate"))]
        {
            String::new()
        }
    };
    move |()| -> OriginFuture {
        let origin = origin.clone();
        Box::pin(async move { origin })
    }
}

/// Boxed future of [`origin_loader`].
pub type OriginFuture = Pin<Box<dyn Future<Output = String> + Send>>;

/// The loader of gallery pages: the server's [`GallerySource`] during
/// server rendering, the API in the browser.
pub fn gallery_loader() -> impl Fn(GalleryQuery) -> GalleryFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<GallerySource>();
        move |query: GalleryQuery| -> GalleryFuture {
            match &source {
                Some(source) => (source.0)(query),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |query: GalleryQuery| -> GalleryFuture {
            #[cfg(feature = "hydrate")]
            {
                Box::pin(send_wrapper::SendWrapper::new(async move {
                    client::gallery(&query).await
                }))
            }
            #[cfg(not(feature = "hydrate"))]
            {
                let _ = query;
                Box::pin(async { None })
            }
        }
    }
}

#[cfg(feature = "hydrate")]
pub mod client {
    //! Calls to our API from the browser.

    use serde::de::DeserializeOwned;
    use serde_json::json;

    use super::{CatalogPage, CatalogQuery, GalleryPage, GalleryQuery, SaveError};
    use crate::api::encode_component;
    use crate::outfit::{Label, Payload, SharedOutfit};

    /// The address bar's origin, without a trailing slash.
    pub fn origin() -> String {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }

    fn url(path: &str) -> String {
        format!("{}{path}", origin())
    }

    async fn get(path: &str) -> Result<reqwest::Response, String> {
        reqwest::get(url(path))
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.to_string())
    }

    async fn get_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
        let bytes = get(path).await?.bytes().await.map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    /// What [`catalog`] fails with when the server cannot filter by
    /// ownership (signed out, or Bungie cannot say): the caller falls back
    /// to the whole list, quietly.
    pub const OWNED_REFUSED: &str = "owned filter refused";

    /// # Errors
    /// Network or HTTP failure, unexpected body; [`OWNED_REFUSED`] when an
    /// `owned` search is answered 401 or 409.
    pub async fn catalog(query: CatalogQuery) -> Result<CatalogPage, String> {
        let response = reqwest::get(url(&format!("/api/catalog?{}", query.query_string())))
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

    /// Who is signed in, and whether signing in is offered.
    ///
    /// # Errors
    /// Network or HTTP failure, unexpected body.
    pub async fn me() -> Result<crate::account::Me, String> {
        get_json("/api/me").await
    }

    /// The outfit a character of the signed-in account wears.
    ///
    /// # Errors
    /// A message for the user: signed out, unknown character, Bungie down.
    pub async fn character_outfit(id: &str) -> Result<crate::account::Imported, String> {
        me_json(&format!("/api/me/characters/{id}/outfit")).await
    }

    /// Every character of the signed-in account with what it wears and its
    /// in-game loadouts.
    ///
    /// # Errors
    /// A message for the user: signed out, Bungie down. Bungie withholding
    /// the loadouts is not an error: the answer says so.
    pub async fn loadouts_overview() -> Result<crate::loadouts::Overview, String> {
        me_json("/api/me/loadouts").await
    }

    /// An `/api/me` path, with the failures as messages.
    async fn me_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
        let response = reqwest::get(url(path)).await.map_err(|e| e.to_string())?;
        let status = response.status();
        if status.is_success() {
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
        }
        Err(match status.as_u16() {
            401 => "Your Bungie session has ended: sign in again.".to_owned(),
            404 => "This character was not found.".to_owned(),
            502 => "Bungie did not answer, try again in a moment.".to_owned(),
            code => format!("Reading it from Bungie failed (error {code})."),
        })
    }

    /// Ends the session.
    ///
    /// # Errors
    /// Network or HTTP failure.
    pub async fn sign_out() -> Result<(), String> {
        reqwest::Client::new()
            .post(url("/auth/logout"))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub async fn outfit(code: &str) -> Option<SharedOutfit> {
        get_json(&format!("/api/outfits/{code}")).await.ok()
    }

    pub async fn gallery(query: &GalleryQuery) -> Option<GalleryPage> {
        get_json(&format!("/api/outfits?{}", query.api_query()))
            .await
            .ok()
    }

    /// The share codes of every outfit the signed-in account saved.
    ///
    /// # Errors
    /// Network or HTTP failure (401 signed out), unexpected body.
    pub async fn saved_codes() -> Result<Vec<String>, String> {
        get_json("/api/me/saved-codes").await
    }

    /// What the signed-in account owns. An old server without the route
    /// answers 404, which reads like a signed-out visitor: no marks.
    ///
    /// # Errors
    /// Network or HTTP failure (401 signed out, 404 no such route),
    /// unexpected body.
    pub async fn owned() -> Result<crate::owned::Inventory, String> {
        get_json("/api/me/owned").await
    }

    /// One page of the outfits the signed-in account saved, newest first.
    ///
    /// # Errors
    /// A message for the user: signed out, network failure.
    pub async fn saved_page(page: u64) -> Result<GalleryPage, String> {
        let path = format!(
            "/api/me/saved?page={page}&page_size={}",
            GalleryQuery::PAGE_SIZE
        );
        let response = reqwest::get(url(&path)).await.map_err(|e| e.to_string())?;
        let status = response.status();
        if status.is_success() {
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
        }
        Err(match status.as_u16() {
            401 => "Sign in to see your saved outfits.".to_owned(),
            code => format!("Reading your saved outfits failed (error {code})."),
        })
    }

    /// One page of the outfits the signed-in account made, listed or not,
    /// newest first.
    ///
    /// # Errors
    /// A message for the user: signed out, network failure.
    pub async fn my_outfits_page(page: u64) -> Result<crate::my_outfits::MyOutfitsPage, String> {
        let path = format!(
            "/api/me/outfits?page={page}&page_size={}",
            GalleryQuery::PAGE_SIZE
        );
        let response = reqwest::get(url(&path)).await.map_err(|e| e.to_string())?;
        let status = response.status();
        if status.is_success() {
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
        }
        Err(match status.as_u16() {
            401 => "Sign in to see your outfits.".to_owned(),
            code => format!("Reading your outfits failed (error {code})."),
        })
    }

    /// The share codes of every outfit the signed-in account made.
    ///
    /// # Errors
    /// Network or HTTP failure (401 signed out), unexpected body.
    pub async fn my_outfit_codes() -> Result<Vec<String>, String> {
        get_json("/api/me/outfit-codes").await
    }

    /// Deletes the outfit `code`, which the signed-in account made.
    ///
    /// # Errors
    /// A message for the user.
    pub async fn delete_outfit(code: &str) -> Result<(), String> {
        let status = reqwest::Client::new()
            .delete(url(&format!("/api/outfits/{}", encode_component(code))))
            .send()
            .await
            .map_err(|_| "The server did not answer, try again.".to_owned())?
            .status();
        match status.as_u16() {
            200..=299 => Ok(()),
            401 => Err("Your Bungie session has ended: sign in again.".to_owned()),
            403 => Err("Only the author can delete this outfit.".to_owned()),
            404 => Err("This outfit does not exist any more.".to_owned()),
            code => Err(format!("Deleting the outfit failed (error {code}).")),
        }
    }

    /// Saves (`saved`) or unsaves the outfit `code` for the signed-in account.
    ///
    /// # Errors
    /// A message for the user.
    pub async fn set_saved(code: &str, saved: bool) -> Result<(), String> {
        let target = url(&format!("/api/me/saved/{}", encode_component(code)));
        let client = reqwest::Client::new();
        let request = if saved {
            client.put(target)
        } else {
            client.delete(target)
        };
        let status = request
            .send()
            .await
            .map_err(|_| "The server did not answer, try again.".to_owned())?
            .status();
        match status.as_u16() {
            200..=299 => Ok(()),
            401 => Err("Your Bungie session has ended: sign in again.".to_owned()),
            404 => Err("This outfit does not exist any more.".to_owned()),
            code => Err(format!("Saving the outfit failed (error {code}).")),
        }
    }

    /// Saves the outfit and returns its share code. `image` is the base64
    /// WebP preview; if the server refuses it the outfit is saved without.
    ///
    /// # Errors
    /// [`SaveError::Invalid`] on a validation refusal, else
    /// [`SaveError::Other`].
    pub async fn save(
        name: &str,
        payload: &Payload,
        listed: bool,
        image: Option<&str>,
    ) -> Result<String, SaveError> {
        match post(name, payload, listed, image).await {
            Err(SaveError::Invalid(errors))
                if image.is_some() && errors.iter().any(|(field, _)| field == "image") =>
            {
                post(name, payload, listed, None).await
            }
            result => result,
        }
    }

    async fn post(
        name: &str,
        payload: &Payload,
        listed: bool,
        image: Option<&str>,
    ) -> Result<String, SaveError> {
        let body = json!({ "name": name, "payload": payload, "listed": listed, "image": image })
            .to_string();
        let response = reqwest::Client::new()
            .post(url("/api/outfits"))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| SaveError::Other(e.to_string()))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|e| SaveError::Other(e.to_string()))?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        if status.is_success() {
            return value["code"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| SaveError::Other("response without a code".to_owned()));
        }
        match status.as_u16() {
            401 => {
                return Err(SaveError::Other(
                    "Sign in with Bungie to save outfits.".to_owned(),
                ));
            }
            429 => {
                return Err(SaveError::Other(
                    "Too many saves, try again in a few moments.".to_owned(),
                ));
            }
            _ => {}
        }
        match value["errors"].as_object() {
            Some(errors) => Err(SaveError::Invalid(
                errors
                    .iter()
                    .map(|(field, message)| {
                        (
                            field.clone(),
                            message.as_str().unwrap_or_default().to_owned(),
                        )
                    })
                    .collect(),
            )),
            // A refusal that is not about a field, such as the limit of
            // stored outfits, says why itself.
            None => Err(SaveError::Other(
                value["description"]
                    .as_str()
                    .map_or_else(|| format!("error {status}"), str::to_owned),
            )),
        }
    }

    /// Puts the ornaments and shaders of `payload` on the gear a character
    /// of the signed-in account wears now, handing each line the server
    /// sends to `on_event` as it comes: the plan, each change, the end.
    /// `code` is the shared outfit it comes from, which counts the wear.
    ///
    /// # Errors
    /// A message for the user: signed out, unknown character, an outfit of
    /// another class, Bungie down, the answer cut short. Bungie refusing a
    /// change, or the whole run, is in the events, not an error.
    pub async fn wear_outfit(
        id: &str,
        payload: &Payload,
        code: Option<&str>,
        mut on_event: impl FnMut(crate::wear::Event),
    ) -> Result<(), String> {
        use futures_util::StreamExt;

        const CUT: &str = "The answer was cut short: look in game for what changed.";
        let body = json!({ "payload": payload, "code": code }).to_string();
        let response = reqwest::Client::new()
            .post(url(&format!("/api/me/characters/{id}/apply")))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|_| "The server did not answer, try again.".to_owned())?;
        let status = response.status();
        if status.is_success() {
            let mut chunks = response.bytes_stream();
            let mut buffer = Vec::new();
            while let Some(chunk) = chunks.next().await {
                buffer.extend_from_slice(&chunk.map_err(|_| CUT.to_owned())?);
                while let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=end).collect();
                    on_event(serde_json::from_slice(&line).map_err(|_| CUT.to_owned())?);
                }
            }
            return Ok(());
        }
        Err(match status.as_u16() {
            400 => "This outfit is for another class than this character.".to_owned(),
            401 => "Your Bungie session has ended: sign in again.".to_owned(),
            404 => "This character was not found.".to_owned(),
            502 => "Bungie did not answer, try again in a moment.".to_owned(),
            code => format!("Wearing the outfit failed (error {code})."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_urls_round_trip_and_ignore_junk() {
        let query = GalleryQuery {
            sort: GallerySort::Popular,
            class: Some(Class::Warlock),
            page: 3,
            author: None,
        };
        assert_eq!(query.href(), "/gallery?sort=popular&class=warlock&page=3");
        assert_eq!(
            query.api_query(),
            "sort=popular&page=3&page_size=12&class=warlock"
        );
        let params = [("sort", "popular"), ("class", "warlock"), ("page", "3")];
        let read = GalleryQuery::from_params(|key| {
            params
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        });
        assert_eq!(read, query);

        let junk = GalleryQuery::from_params(|key| {
            Some(match key {
                "page" => "0".to_owned(),
                _ => "nonsense".to_owned(),
            })
        });
        assert_eq!(junk, GalleryQuery::default());
        assert_eq!(junk.href(), "/gallery");
        // One creator's outfits live at their own page and ask the API for them.
        let creator = query.with_author(Some(7));
        assert_eq!(creator.href(), "/creator/7?sort=popular&class=warlock");
        assert_eq!(
            creator.api_query(),
            "sort=popular&page=1&page_size=12&class=warlock&author=7"
        );
        // Changing the order or the class goes back to the first page.
        assert_eq!(query.with_sort(GallerySort::Recent).page, 1);
        assert_eq!(query.with_class(None).page, 1);
    }

    #[test]
    fn gallery_entries_are_labelled_by_body_and_class() {
        let entry = GalleryEntry {
            code: "AbCd1234".to_owned(),
            name: "Frost".to_owned(),
            class: "hunter".to_owned(),
            body: "female".to_owned(),
            views: 1,
            saves: 0,
            wears: 0,
            image: None,
            author: Some("Osef".to_owned()),
            author_id: Some(7),
            look: Vec::new(),
        };
        assert_eq!(entry.label(), "Female Hunter");
        assert_eq!(entry.author_href().as_deref(), Some("/creator/7"));
    }

    #[test]
    fn gallery_entries_read_their_look_and_tolerate_its_absence() {
        let entry: GalleryEntry = serde_json::from_str(
            r#"{"code":"a","name":"n","class":"titan","body":"male","views":0,"saves":2,"wears":1,"image":null,"author":null,
                "look":[{"name":"Helm","icon":"/h.jpg","hash":5,"shader":{"name":"Iron","icon":null,"hash":9}},
                        {"name":"Gloves"}]}"#,
        )
        .expect("entry");
        assert_eq!(entry.look[0].hash, Some(5));
        assert_eq!(entry.look[0].shader.as_ref().and_then(|s| s.hash), Some(9));
        assert_eq!(entry.look[1].hash, None);
        let old: GalleryEntry = serde_json::from_str(
            r#"{"code":"a","name":"n","class":"titan","body":"male","views":0,"saves":0,"wears":0,"image":null,"author":null}"#,
        )
        .expect("old entry");
        assert!(old.look.is_empty());
    }

    #[test]
    fn shader_searches_skip_class_and_slot_and_encode_text() {
        let query = CatalogQuery {
            kind: Kind::Shader,
            class: Class::Hunter,
            slot: Some(Slot::Arms),
            text: " Rouge & or ".to_owned(),
            page: 2,
            owned: false,
        };
        assert_eq!(
            query.query_string(),
            "kind=shader&page=2&page_size=48&q=Rouge%20%26%20or"
        );
        let armor = CatalogQuery {
            kind: Kind::Armor,
            text: String::new(),
            ..query
        };
        assert_eq!(
            armor.query_string(),
            "kind=armor&page=2&page_size=48&class=hunter&slot=arms"
        );
        let weapon = CatalogQuery {
            kind: Kind::Weapon,
            slot: None,
            ..armor
        };
        assert_eq!(weapon.query_string(), "kind=weapon&page=2&page_size=48");
        let mine = CatalogQuery {
            owned: true,
            ..weapon
        };
        assert_eq!(
            mine.query_string(),
            "kind=weapon&page=2&page_size=48&owned=true"
        );
    }
}
