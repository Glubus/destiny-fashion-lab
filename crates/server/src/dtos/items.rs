use serde::{Deserialize, Serialize};

use crate::models::{animated_dyes::AnimatedDyes, items};

/// A catalog entry in a list, without its asset.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogItem {
    #[schema(example = 3_224_066_584_i64)]
    pub hash: i64,
    pub name: String,
    /// Path relative to `https://www.bungie.net`.
    #[schema(example = "/common/destiny2_content/icons/example.jpg")]
    pub icon: Option<String>,
    /// `armor`, `ornament`, `shader` or `weapon`.
    pub kind: String,
    /// `titan`, `hunter` or `warlock`; absent for what fits every class.
    pub class: Option<String>,
    /// `helmet`, `arms`, `chest`, `legs` or `class_item`, for armor and ornaments.
    pub slot: Option<String>,
    pub exotic: bool,
    /// Where the item comes from, as the game words it ("Eververse", a raid,
    /// a season pass...); absent when unknown.
    #[schema(example = "Eververse")]
    pub source: Option<String>,
    /// Whether one of the item's armor dyes is animated in game (a shader's
    /// color cycle, an ornament's moving glow). Always false when the site
    /// has no table of the animated dyes.
    pub animated: bool,
}

impl CatalogItem {
    /// The list entry of `item`, `animated` from `animated_dyes`.
    #[must_use]
    pub fn new(item: items::Summary, animated_dyes: &AnimatedDyes) -> Self {
        Self {
            animated: animated_dyes.any(&item.dye_slots),
            hash: item.hash,
            name: item.name,
            icon: item.icon,
            kind: item.kind,
            class: item.class,
            slot: item.slot,
            exotic: item.exotic,
            source: item.source,
        }
    }
}

/// One catalog entry with its `DestinyGearAssetsDefinition`.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ItemResponse {
    #[schema(example = 3_224_066_584_i64)]
    pub hash: i64,
    pub name: String,
    /// Path relative to `https://www.bungie.net`.
    #[schema(example = "/common/destiny2_content/icons/example.jpg")]
    pub icon: Option<String>,
    /// `armor`, `ornament`, `shader` or `weapon`.
    pub kind: String,
    /// `titan`, `hunter` or `warlock`; absent for what fits every class.
    pub class: Option<String>,
    /// `helmet`, `arms`, `chest`, `legs` or `class_item`, for armor and ornaments.
    pub slot: Option<String>,
    pub exotic: bool,
    /// Where the item comes from, as the game words it; absent when unknown.
    #[schema(example = "Eververse")]
    pub source: Option<String>,
    pub season: Option<i64>,
    /// Bungie's `DestinyGearAssetsDefinition`, which the viewer loads.
    #[schema(value_type = Object)]
    pub asset: serde_json::Value,
    /// Dye investment hash → armor dye channel (0 plate, 1 cloth, 2 suit).
    #[schema(value_type = BTreeMap<String, u8>)]
    pub dye_slots: serde_json::Value,
    /// Whether one of the item's armor dyes is animated in game, as in
    /// [`CatalogItem`].
    pub animated: bool,
}

impl ItemResponse {
    /// The response for `item`, `animated` from `animated_dyes`.
    #[must_use]
    pub fn new(item: items::Model, animated_dyes: &AnimatedDyes) -> Self {
        Self {
            animated: animated_dyes.any(&item.dye_slots),
            hash: item.hash,
            name: item.name,
            icon: item.icon,
            kind: item.kind,
            class: item.class,
            slot: item.slot,
            exotic: item.exotic,
            source: item.source,
            season: item.season,
            asset: item.asset,
            dye_slots: item.dye_slots,
        }
    }
}
