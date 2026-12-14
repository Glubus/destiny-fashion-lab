//! `GET /api/me/outfits`: the outfits of the signed-in visitor.

use crate::core::api::GalleryEntry;
use serde::{Deserialize, Serialize};

/// An outfit of `GET /api/me/outfits`: a gallery entry that says whether the
/// gallery shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyOutfit {
    #[serde(flatten)]
    pub entry: GalleryEntry,
    pub listed: bool,
}

/// One page of `GET /api/me/outfits`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyOutfitsPage {
    pub items: Vec<MyOutfit>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}
