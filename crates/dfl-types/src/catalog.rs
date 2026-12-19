use crate::{
    game::Game,
    outfit::{Label, Slot},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A color family of a shader, for the catalog's color filter
/// (`colors=red,black`): a shader is in the families of its main dye tints
/// and in the one its icon is mostly in. Stored per shader by the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ShaderColor {
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Brown,
    White,
    Gray,
    Black,
}

impl ShaderColor {
    /// Every family, in the order a color picker lists them: the hues
    /// around the wheel, then brown and the neutrals from light to dark.
    pub const ALL: [Self; 12] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Brown,
        Self::White,
        Self::Gray,
        Self::Black,
    ];

    /// The spelling the catalog stores and the API takes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Brown => "brown",
            Self::White => "white",
            Self::Gray => "gray",
            Self::Black => "black",
        }
    }

    /// Readable name, for labels.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Cyan => "Cyan",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
            Self::White => "White",
            Self::Gray => "Gray",
            Self::Black => "Black",
        }
    }

    /// A CSS color that stands for the family, for its swatch.
    #[must_use]
    pub const fn swatch(self) -> &'static str {
        match self {
            Self::Red => "#d9413d",
            Self::Orange => "#ee8a2b",
            Self::Yellow => "#eac534",
            Self::Green => "#4caf5a",
            Self::Cyan => "#3cc3cf",
            Self::Blue => "#3f7fe0",
            Self::Purple => "#8a5bd6",
            Self::Pink => "#ec7fb6",
            Self::Brown => "#8a5a34",
            Self::White => "#e6e7ea",
            Self::Gray => "#8a8d93",
            Self::Black => "#18181b",
        }
    }

    /// The family [`as_str`](Self::as_str) spells, as the catalog stores it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.as_str() == name)
    }
}

/// A shader's dye colors on armor, as CSS colors (`#rrggbb`): the primary
/// and the secondary tint of each channel, in that order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DyePalette {
    pub plate: [String; 2],
    pub cloth: [String; 2],
    pub suit: [String; 2],
}

/// A catalog entry in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    /// The game of the entry; its hash is that game's.
    #[serde(default)]
    pub game: Game,
    pub hash: u32,
    pub name: String,
    pub icon: Option<String>,
    pub exotic: bool,
    /// Where the item comes from; `null` when unknown.
    #[serde(default)]
    pub source: Option<String>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
    /// A shader's dye colors; `null` for the rest, and until the import has
    /// read them.
    #[serde(default)]
    pub palette: Option<DyePalette>,
    /// The color families the catalog's `colors` filter matches, in the
    /// import's order; empty for the rest, and until the import has read
    /// them.
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
}

impl CatalogEntry {
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            game: self.game,
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
            palette: self.palette.clone(),
        }
    }
}

/// One page of `GET /api/catalog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<CatalogEntry>,
    pub page: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

/// A non-exotic ornament of a [`RandomPool`], with the armor slot it fits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolOrnament {
    pub slot: Slot,
    pub entry: CatalogEntry,
}

/// What a random look draws among for one class, in full: every shader and
/// every ornament (those of the class and the shared ones, exotic ones
/// left out), each as the catalog's searches list it (the newest of its
/// look). A few hundred entries: the browser keeps them and draws locally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RandomPool {
    pub shaders: Vec<CatalogEntry>,
    pub ornaments: Vec<PoolOrnament>,
}

/// One catalog entry with its `DestinyGearAssetsDefinition`, as
/// `GET /api/items/{hash}` answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ItemResponse {
    /// The game of the item; its hash is that game's.
    #[serde(default)]
    pub game: Game,
    #[cfg_attr(feature = "openapi", schema(example = 3_224_066_584_i64))]
    pub hash: i64,
    pub name: String,
    /// Path relative to `https://www.bungie.net`.
    #[cfg_attr(
        feature = "openapi",
        schema(example = "/common/destiny2_content/icons/example.jpg")
    )]
    pub icon: Option<String>,
    /// `armor`, `ornament`, `shader` or `weapon`.
    pub kind: String,
    /// `titan`, `hunter` or `warlock`; absent for what fits every class.
    pub class: Option<String>,
    /// `helmet`, `arms`, `chest`, `legs` or `class_item`, for armor and ornaments.
    pub slot: Option<String>,
    pub exotic: bool,
    /// Where the item comes from, as the game words it; absent when unknown.
    #[cfg_attr(feature = "openapi", schema(example = "Eververse"))]
    pub source: Option<String>,
    pub season: Option<i64>,
    /// Bungie's `DestinyGearAssetsDefinition`, which the viewer loads.
    #[cfg_attr(feature = "openapi", schema(value_type = Object))]
    pub asset: serde_json::Value,
    /// Dye investment hash → armor dye channel (0 plate, 1 cloth, 2 suit).
    #[cfg_attr(feature = "openapi", schema(value_type = BTreeMap<String, u8>))]
    pub dye_slots: serde_json::Value,
    /// Whether one of the item's armor dyes is animated in game.
    pub animated: bool,
    /// A shader's dye colors on armor; absent for the rest, and until the
    /// import has read them.
    pub palette: Option<DyePalette>,
}

impl ItemResponse {
    /// What the item is called, shown, and where it comes from.
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            game: self.game,
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
            palette: self.palette.clone(),
        }
    }

    /// The armor dye channel of each dye investment hash. An entry that is
    /// not a channel is left out.
    #[must_use]
    pub fn dye_channels(&self) -> BTreeMap<u32, u8> {
        serde_json::from_value(self.dye_slots.clone()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_family_round_trips_through_its_name() {
        for color in ShaderColor::ALL {
            assert_eq!(ShaderColor::from_name(color.as_str()), Some(color));
            assert_eq!(
                serde_json::to_value(color).expect("serializes"),
                color.as_str()
            );
            assert!(color.swatch().starts_with('#'));
        }
        assert_eq!(ShaderColor::from_name("Red"), None);
    }

    #[test]
    fn an_item_answer_gives_its_label_and_dye_channels() {
        let item: ItemResponse = serde_json::from_str(
            r#"{"hash":1,"name":"Helm","icon":null,"kind":"armor","class":"titan","slot":"helmet",
                "exotic":true,"source":"Raid","season":3,"asset":{"gear":[]},
                "dye_slots":{"10":0,"11":2},"animated":true}"#,
        )
        .expect("an item");
        assert_eq!(item.label().source.as_deref(), Some("Raid"));
        // An answer from before the games were told apart is Destiny 2's.
        assert_eq!(item.label().game, Game::Destiny2);
        assert!(item.label().animated);
        assert_eq!(item.dye_channels(), BTreeMap::from([(10, 0), (11, 2)]));
    }
}
