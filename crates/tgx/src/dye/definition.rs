//! A dye as a gear file declares it.

use serde::Deserialize;

use super::MaterialProperties;

/// One dye of a gear file.
#[derive(Debug, Clone, Deserialize)]
pub struct Dye {
    /// Matches `dyeHash` in the item definition's translation block; keys
    /// the dye's animation in [`super::DyeAnimations`].
    pub investment_hash: u32,
    /// Slot the gear file gives; the channel comes from the definition.
    pub slot_type_index: u8,
    /// Shader inputs of the dye's two layers.
    pub material_properties: MaterialProperties,
    /// Detail textures.
    #[serde(default)]
    pub textures: DyeTextures,
}

/// Detail textures of a dye, by name in the texture containers.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DyeTextures {
    /// Detail diffuse texture.
    pub diffuse: Option<TextureRef>,
    /// Detail normal map.
    pub normal: Option<TextureRef>,
}

/// A texture named in the texture containers.
#[derive(Debug, Clone, Deserialize)]
pub struct TextureRef {
    /// Texture name.
    pub name: String,
}
