//! Texture plates: where an item's textures go on the plated atlases.

use std::collections::BTreeMap;

use serde::Deserialize;

/// One set of plated atlases.
#[derive(Debug, Clone, Deserialize)]
pub struct TexturePlate {
    /// Keyed by plate type: `diffuse`, `normal`, `gearstack`.
    pub plate_set: BTreeMap<String, Plate>,
}

/// One atlas and the textures placed on it.
#[derive(Debug, Clone, Deserialize)]
pub struct Plate {
    /// Index of the atlas.
    pub plate_index: u32,
    /// Width and height of the atlas, in pixels.
    pub plate_size: [u32; 2],
    /// Textures copied onto the atlas.
    #[serde(default)]
    pub texture_placements: Vec<TexturePlacement>,
}

/// A texture copied onto an atlas.
#[derive(Debug, Clone, Deserialize)]
pub struct TexturePlacement {
    /// Name of the texture in the texture containers.
    pub texture_tag_name: String,
    /// Left edge on the atlas, in pixels.
    pub position_x: u32,
    /// Top edge on the atlas, in pixels.
    pub position_y: u32,
    /// Width of the texture, in pixels.
    pub texture_size_x: u32,
    /// Height of the texture, in pixels.
    pub texture_size_y: u32,
}
