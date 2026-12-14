//! Data access. In the browser: our HTTP API. On the server: the outfit
//! loader the server provides as context, so `/o/{code}` renders without a
//! round trip.

#[cfg(feature = "hydrate")]
pub mod client;
mod context;
mod loaders;
mod query;
mod url;

pub use self::url::encode_component;
pub use self::{
    context::{
        GalleryFuture, GallerySource, LookFuture, LookSource, OutfitFuture, OutfitSource,
        PublicUrl, SessionHint,
    },
    loaders::{OriginFuture, gallery_loader, look_loader, origin_loader, outfit_loader},
    url::icon_url,
};
// Until the server imports them from `dfl_types::gallery` itself.
pub use dfl_types::gallery::{GalleryEntry, GalleryPage, GalleryQuery, GallerySort, Piece, Swatch};

/// Why a save failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// Refused by validation: message by field (`name` or a slot).
    Invalid(Vec<(String, String)>),
    /// Anything else, as a message.
    Other(String),
}
