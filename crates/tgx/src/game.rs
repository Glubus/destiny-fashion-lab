//! Which game an item comes from: its files share the D2 formats, but a few
//! fields mean something else.

use serde::Deserialize;

/// The game of an item's files. Always given, never guessed from the data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Game {
    /// Destiny 2.
    #[default]
    Destiny2,
    /// Destiny 1 (`destiny_content`). Its geometry differs in three ways:
    /// - drawn parts often have no render flag;
    /// - a part's dye comes from its `gear_dye_change_color_index`, the
    ///   normals carry none;
    /// - `texcoord2` is the tiling of the detail textures over `uv0`.
    ///
    /// Its dyes have their own properties (see [`crate::Gear::from_json`]).
    Destiny1,
}
