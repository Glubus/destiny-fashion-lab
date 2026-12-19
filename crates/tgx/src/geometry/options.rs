//! What [`crate::decode_geometry`] keeps (port of `TGXLoaderConfig`).

use super::Lod;
use crate::Game;

/// Render stages drawn by default: gbuffer, decals, investment decals,
/// additive decals, transparents.
pub const DEFAULT_RENDER_STAGES: [u8; 5] = [0, 1, 2, 6, 7];

/// Which stage parts [`crate::decode_geometry`] keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeOptions {
    /// Parts not drawn at this level are dropped.
    pub lod: Lod,
    /// Parts drawn in none of these stages are dropped.
    pub render_stages: Vec<u8>,
    /// The game of the container. Destiny 1 geometry differs in three ways:
    /// - drawn parts often have no render flag;
    /// - a part's dye comes from its `gear_dye_change_color_index`, the
    ///   normals carry none;
    /// - `texcoord2` is the tiling of the detail textures over `uv0`.
    ///
    /// Its dyes have their own properties (see [`crate::Gear::from_json`]).
    pub game: Game,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            lod: Lod::L0,
            render_stages: DEFAULT_RENDER_STAGES.to_vec(),
            game: Game::Destiny2,
        }
    }
}
