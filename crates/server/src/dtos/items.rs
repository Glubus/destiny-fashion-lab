use serde::{Deserialize, Serialize};

use cdn::AnimatedDyes;
use dfl_types::{
    catalog::{
        CatalogEntry, CatalogPage, DyePalette, ItemResponse, PoolOrnament, RandomPool, ShaderColor,
    },
    game::Game,
};

use super::common::Page;

use catalog::items;

/// A catalog entry in a list, without its asset.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogItem {
    /// The game of the entry, `destiny2` or `destiny1`; its hash is that
    /// game's.
    #[serde(default)]
    pub game: Game,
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
    /// A shader's dye tints on armor; absent for the rest, and until the
    /// import has read them.
    pub palette: Option<DyePalette>,
    /// The shader's color families, as the catalog's `colors` filter names
    /// them (`red,black`); empty for the rest, and until the import has read
    /// them.
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
}

/// The palette stored as JSON; a row that does not read has none.
fn palette(stored: Option<&str>) -> Option<DyePalette> {
    serde_json::from_str(stored?).ok()
}

/// The color families stored as a JSON array; a row that does not read has
/// none.
fn families(stored: Option<&str>) -> Vec<ShaderColor> {
    stored
        .and_then(|stored| serde_json::from_str(stored).ok())
        .unwrap_or_default()
}

impl CatalogItem {
    /// The list entry of `item`, `animated` from `animated_dyes`.
    #[must_use]
    pub fn new(item: items::Summary, animated_dyes: &AnimatedDyes) -> Self {
        Self {
            animated: animated_dyes.any(&item.dye_slots),
            game: Game::parse(&item.game).unwrap_or_default(),
            hash: item.hash,
            name: item.name,
            icon: item.icon,
            kind: item.kind,
            class: item.class,
            slot: item.slot,
            exotic: item.exotic,
            source: item.source,
            palette: palette(item.palette.as_deref()),
            colors: families(item.colors.as_deref()),
        }
    }
}

/// The response for `item`, `animated` from `animated_dyes`.
#[must_use]
pub fn item_response(item: items::Model, animated_dyes: &AnimatedDyes) -> ItemResponse {
    ItemResponse {
        animated: animated_dyes.any(&item.dye_slots),
        game: Game::parse(&item.game).unwrap_or_default(),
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
        palette: palette(item.palette.as_deref()),
    }
}

/// A page of the catalog, as the app reads it. The app has no use for the
/// kind, class and slot it searched by.
#[must_use]
pub fn catalog_page(page: Page<CatalogItem>) -> CatalogPage {
    CatalogPage {
        items: page.items.into_iter().filter_map(entry).collect(),
        page: page.page,
        total_pages: page.total_pages,
        total_items: page.total_items,
    }
}

/// The entry of the app for `item`; `None` for a hash that is not one.
fn entry(item: CatalogItem) -> Option<CatalogEntry> {
    Some(CatalogEntry {
        game: item.game,
        hash: u32::try_from(item.hash).ok()?,
        name: item.name,
        icon: item.icon,
        exotic: item.exotic,
        source: item.source,
        animated: item.animated,
        palette: item.palette,
        colors: item.colors,
    })
}

/// The random look's pool from every shader and the ornaments of each slot.
#[must_use]
pub fn random_pool(
    shaders: Vec<CatalogItem>,
    ornaments: Vec<(dfl_types::outfit::Slot, Vec<CatalogItem>)>,
) -> RandomPool {
    RandomPool {
        shaders: shaders.into_iter().filter_map(entry).collect(),
        ornaments: ornaments
            .into_iter()
            .flat_map(|(slot, items)| {
                items
                    .into_iter()
                    .filter_map(entry)
                    .map(move |entry| PoolOrnament { slot, entry })
            })
            .collect(),
    }
}

/// What a catalog search of the app asks, as the listing filter: shaders and
/// weapons fit every class and slot, so those are left out; a blank search is
/// no search.
///
/// # Errors
/// A 500 when the app's kind, class or slot has no counterpart: a fault of
/// ours, they are the same words.
pub fn catalog_filter(
    query: &dfl_types::query::catalog::CatalogQuery,
) -> Result<items::Filter, crate::api_error::ApiError> {
    let mut filter = serde_json::json!({
        "game": query.game.as_str(),
        "kind": query.kind.as_str(),
    });
    if let Some((class, slot)) = query.per_slot() {
        filter["class"] = class.as_str().into();
        filter["slot"] = slot.as_str().into();
    }
    let search = query.text.trim();
    if !search.is_empty() {
        filter["q"] = search.into();
    }
    if query.owned {
        filter["owned"] = true.into();
    }
    if query.effect {
        filter["effect"] = true.into();
    }
    if !query.colors.is_empty() {
        let colors: Vec<&str> = query.colors.iter().map(|color| color.as_str()).collect();
        filter["colors"] = colors.join(",").into();
    }
    if let Some(exotic) = query.exotic {
        filter["exotic"] = exotic.into();
    }
    serde_json::from_value(filter).map_err(crate::api_error::ApiError::internal)
}
