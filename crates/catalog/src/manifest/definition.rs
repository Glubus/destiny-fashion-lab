use serde::Deserialize;

/// The fields of a `DestinyInventoryItemDefinition` that the catalog uses.
/// Everything else in the ~200 MB file is skipped by serde.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub hash: u32,
    #[serde(default)]
    pub display_properties: DisplayProperties,
    #[serde(default)]
    pub item_type: i32,
    #[serde(default)]
    pub class_type: i32,
    #[serde(default)]
    pub inventory: Inventory,
    pub plug: Option<Plug>,
    #[serde(default)]
    pub redacted: bool,
    pub season_hash: Option<u32>,
    /// The season's watermark drawn on the icon, and the one once the season is over (see `Seasons`).
    pub icon_watermark: Option<String>,
    pub icon_watermark_shelved: Option<String>,
    pub translation_block: Option<TranslationBlock>,
    /// The collectible (`DestinyCollectibleDefinition`) that records whether
    /// the account unlocked this item.
    pub collectible_hash: Option<u32>,
    /// What the game calls this kind of item ("Package", "Bright Engram"),
    /// in the language of the definitions read.
    #[serde(default)]
    pub item_type_display_name: String,
    /// What a package or an engram holds.
    pub preview: Option<Preview>,
}

/// The `preview` of a definition: the items a package or an engram holds.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    #[serde(default)]
    pub derived_item_categories: Vec<DerivedCategory>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DerivedCategory {
    #[serde(default)]
    pub items: Vec<DerivedItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedItem {
    pub item_hash: u32,
}

impl Preview {
    /// The hashes of the items held.
    pub fn held(&self) -> impl Iterator<Item = u32> + '_ {
        self.derived_item_categories
            .iter()
            .flat_map(|category| &category.items)
            .map(|item| item.item_hash)
    }
}

/// Which dye channel each dye of the item's gear file applies to.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationBlock {
    #[serde(default)]
    pub default_dyes: Vec<DyeReference>,
    #[serde(default)]
    pub custom_dyes: Vec<DyeReference>,
    #[serde(default)]
    pub locked_dyes: Vec<DyeReference>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DyeReference {
    /// The `investment_hash` of a dye in the gear file.
    pub dye_hash: u32,
    pub channel_hash: u32,
}

#[derive(Debug, Default, Deserialize)]
pub struct DisplayProperties {
    #[serde(default)]
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    #[serde(default)]
    pub bucket_type_hash: u32,
    #[serde(default)]
    pub tier_type: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plug {
    #[serde(default)]
    pub plug_category_identifier: String,
}
