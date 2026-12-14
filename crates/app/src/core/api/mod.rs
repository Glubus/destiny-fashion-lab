//! Data access. In the browser: our HTTP API. On the server: the outfit
//! loader the server provides as context, so `/o/{code}` renders without a
//! round trip.

mod catalog;
#[cfg(feature = "hydrate")]
pub mod client;
mod context;
mod gallery;
mod loaders;
mod url;

pub(crate) use self::url::encode_component;
pub use self::{
    catalog::{CatalogEntry, CatalogPage, CatalogQuery},
    context::{
        GalleryFuture, GallerySource, LookFuture, LookSource, OutfitFuture, OutfitSource,
        PublicUrl, SessionHint,
    },
    gallery::{GalleryEntry, GalleryPage, GalleryQuery, GallerySort, Piece, Swatch},
    loaders::{OriginFuture, gallery_loader, look_loader, origin_loader, outfit_loader},
    url::icon_url,
};

/// Why a save failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// Refused by validation: message by field (`name` or a slot).
    Invalid(Vec<(String, String)>),
    /// Anything else, as a message.
    Other(String),
}
