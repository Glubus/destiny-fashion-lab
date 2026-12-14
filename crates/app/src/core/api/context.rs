use super::gallery::{GalleryPage, GalleryQuery};
use crate::core::outfit::{Payload, SharedOutfit};
use std::{future::Future, pin::Pin, sync::Arc};

/// Boxed future of the server's outfit loader.
pub type OutfitFuture = Pin<Box<dyn Future<Output = Option<SharedOutfit>> + Send>>;

/// Loads a saved outfit by code during server rendering. Provided as
/// context by the server.
#[derive(Clone)]
pub struct OutfitSource(pub Arc<dyn Fn(String) -> OutfitFuture + Send + Sync>);

/// Boxed future of the server's look loader.
pub type LookFuture = Pin<Box<dyn Future<Output = Option<Payload>> + Send>>;

/// Reads the outfit a share link holds (see [`crate::core::link`]) during server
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
