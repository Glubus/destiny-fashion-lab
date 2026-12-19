//! Downloads and decodes everything an item needs before it reaches the
//! GPU: gear file, geometry containers, texture containers, plated textures.
//! Port of `TGXMLoader.loadItemFiles`, `parseGeometries` and `processPlates`.

mod cdn;
mod image;
mod parse;

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use tgx::{Body, Game, Gear, GearAsset, Mesh};

use crate::Error;
use parse::{Parsed, decode_images, encoded_files};

pub use cdn::{Cdn, DownloadStore, Prefetch};
pub use image::{Image, Plates};

/// Render stage of translucent parts.
pub(crate) const STAGE_TRANSPARENTS: u8 = 7;
/// Shader type of the hologram sheets of some class items.
pub(crate) const SHADER_HOLOGRAM: i32 = 2;

/// A catalog entry as served by `GET /api/items/{hash}`.
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogItem {
    pub hash: u32,
    pub asset: GearAsset,
    /// Dye investment hash → armor dye channel.
    #[serde(default)]
    pub dye_slots: BTreeMap<u32, u8>,
    /// The game of the item's files; Destiny 2 unless the entry says so.
    #[serde(default)]
    pub game: Game,
}

/// One geometry container of an item, decoded.
#[derive(Debug, Clone)]
pub struct ItemGeometry {
    /// Hash of the art arrangement pattern the geometry belongs to.
    pub pattern: u32,
    pub meshes: Vec<Mesh>,
    /// `None` for geometries whose parts name their textures instead
    /// (gloves and collar shared by every gauntlet, for one).
    pub plates: Option<Plates>,
}

/// An item (armor, ornament or shader) ready to be uploaded.
#[derive(Debug, Clone)]
pub struct LoadedItem {
    pub gear: Gear,
    /// Dye investment hash → armor dye channel.
    pub dye_slots: BTreeMap<u32, u8>,
    /// Hashes of the art arrangement patterns drawn: what the item
    /// broadcasts to the other equipped items (see [`tgx::CoopTable`]).
    pub patterns: Vec<u32>,
    /// Empty for shaders.
    pub geometries: Vec<ItemGeometry>,
    /// The textures the item uses, by name: plate placements, the named
    /// textures of plate-less parts and the dyes' detail textures.
    pub images: HashMap<String, Image>,
    /// The other textures the parts of plated geometries name, still
    /// encoded: the game's own materials decode the ones they draw with
    /// ([`Self::image`]).
    pub encoded: HashMap<String, Vec<u8>>,
}

impl LoadedItem {
    /// Decodes downloaded files. `geometry` and `textures` are container
    /// bytes, in any order.
    ///
    /// # Errors
    /// Malformed gear JSON, container, metadata or image.
    pub fn from_files(
        item: &CatalogItem,
        body: Body,
        gear: &[u8],
        geometry: &[Vec<u8>],
        textures: &[Vec<u8>],
    ) -> Result<Self, Error> {
        let parsed = Parsed::new(body, item.game, gear, geometry)?;
        let used = parsed.used_textures();
        let images = decode_images(textures, &used)?;
        let encoded = encoded_files(textures, &parsed.kept_textures(&used))?;
        Ok(parsed.finish(item, images, encoded))
    }

    /// The texture named `name`: decoded now when it was kept encoded.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<std::borrow::Cow<'_, Image>> {
        if let Some(image) = self.images.get(name) {
            return Some(std::borrow::Cow::Borrowed(image));
        }
        let bytes = self.encoded.get(name)?;
        Image::decode(bytes).ok().map(std::borrow::Cow::Owned)
    }
}
