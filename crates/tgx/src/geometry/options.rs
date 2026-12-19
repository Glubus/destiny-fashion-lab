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
    /// The game of the container, which changes how parts are kept and
    /// dyed.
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
