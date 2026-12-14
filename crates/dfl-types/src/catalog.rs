use crate::outfit::{Class, Kind, Label, Slot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A catalog entry in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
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
}

impl CatalogEntry {
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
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

/// One catalog entry with its `DestinyGearAssetsDefinition`, as
/// `GET /api/items/{hash}` answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ItemResponse {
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
}

impl ItemResponse {
    /// What the item is called, shown, and where it comes from.
    #[must_use]
    pub fn label(&self) -> Label {
        Label {
            name: self.name.clone(),
            icon: self.icon.clone(),
            exotic: self.exotic,
            source: self.source.clone(),
            animated: self.animated,
        }
    }

    /// The armor dye channel of each dye investment hash. An entry that is
    /// not a channel is left out.
    #[must_use]
    pub fn dye_channels(&self) -> BTreeMap<u32, u8> {
        serde_json::from_value(self.dye_slots.clone()).unwrap_or_default()
    }
}

/// A catalog search. `slot` is `None` for the weapon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogQuery {
    pub kind: Kind,
    pub class: Class,
    pub slot: Option<Slot>,
    pub text: String,
    pub page: u64,
    /// Only what the signed-in account owns (`owned=true`).
    pub owned: bool,
}

impl CatalogQuery {
    pub const PAGE_SIZE: u64 = 48;

    /// Whether the search is narrowed to a class and slot: shaders and
    /// weapons fit every class and slot.
    #[must_use]
    pub fn per_slot(&self) -> Option<(Class, Slot)> {
        self.slot
            .filter(|_| self.kind.per_slot())
            .map(|slot| (self.class, slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(kind: Kind, slot: Option<Slot>) -> CatalogQuery {
        CatalogQuery {
            kind,
            class: Class::Hunter,
            slot,
            text: String::new(),
            page: 2,
            owned: false,
        }
    }

    #[test]
    fn shaders_and_weapons_skip_class_and_slot() {
        assert_eq!(
            query(Kind::Armor, Some(Slot::Arms)).per_slot(),
            Some((Class::Hunter, Slot::Arms))
        );
        assert_eq!(query(Kind::Shader, Some(Slot::Arms)).per_slot(), None);
        assert_eq!(query(Kind::Weapon, None).per_slot(), None);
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
        assert!(item.label().animated);
        assert_eq!(item.dye_channels(), BTreeMap::from([(10, 0), (11, 2)]));
    }
}
