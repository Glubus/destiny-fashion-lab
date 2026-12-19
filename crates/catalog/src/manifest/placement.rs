use std::collections::BTreeMap;

use dfl_types::{game::Game, guardian::Class};

use super::definition::{Definition, TranslationBlock};
use crate::items::{Entry, Kind, Slot, has_render_data};

/// `itemType` of armor pieces.
pub(crate) const ITEM_TYPE_ARMOR: i32 = 2;
/// `itemType` of weapons.
const ITEM_TYPE_WEAPON: i32 = 3;
/// `inventory.tierType` of exotic items.
pub(crate) const TIER_EXOTIC: i32 = 6;
/// Plug category of every shader.
const SHADER_PLUG: &str = "shader";
/// `DestinyArtDyeChannelDefinition` hashes of the armor dye channels, in
/// channel order: plate, cloth, suit.
const ARMOR_DYE_CHANNELS: [u32; 3] = [662_199_250, 1_367_384_683, 218_592_586];
/// Hashes of the weapon dye channels, in channel order: Weapon1, Weapon2,
/// Weapon3.
const WEAPON_DYE_CHANNELS: [u32; 3] = [1_667_433_279, 1_667_433_278, 1_667_433_277];

/// Where a definition lands in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub kind: Kind,
    pub class: Option<Class>,
    pub slot: Option<Slot>,
    pub exotic: bool,
}

impl Definition {
    /// Classifies the definition, or `None` when it is not a catalog object
    /// or cannot be shown (redacted, unnamed).
    ///
    /// Armor is tested first: current armor pieces are also plugs of the
    /// `armor_skins_*` categories (they double as transmog ornaments).
    #[must_use]
    pub fn placement(&self) -> Option<Placement> {
        if self.redacted || self.display_properties.name.is_empty() {
            return None;
        }
        if self.item_type == ITEM_TYPE_ARMOR {
            return Some(Placement {
                kind: Kind::Armor,
                class: Some(Class::from_class_type(self.class_type)?),
                slot: Some(Slot::from_bucket(self.inventory.bucket_type_hash)?),
                exotic: self.inventory.tier_type == TIER_EXOTIC,
            });
        }
        if self.item_type == ITEM_TYPE_WEAPON {
            return Some(Placement {
                kind: Kind::Weapon,
                class: None,
                slot: None,
                exotic: self.inventory.tier_type == TIER_EXOTIC,
            });
        }
        let category = self.plug.as_ref()?.plug_category_identifier.as_str();
        if category == SHADER_PLUG {
            return Some(Placement {
                kind: Kind::Shader,
                class: None,
                slot: None,
                exotic: false,
            });
        }
        ornament_placement(category)
    }

    /// Builds the catalog row of season number `season`, or `None` when the
    /// gear asset has no 3D data for this kind of object.
    #[must_use]
    pub fn into_entry(
        self,
        placement: Placement,
        asset: serde_json::Value,
        season: Option<u32>,
    ) -> Option<Entry> {
        if !has_render_data(placement.kind, &asset) {
            return None;
        }
        let dye_slots = self.dye_slots(placement.kind);
        Some(Entry {
            game: Game::Destiny2,
            hash: self.hash,
            placement,
            name: self.display_properties.name,
            icon: self.display_properties.icon,
            season,
            collectible_hash: self.collectible_hash,
            source: None,
            asset,
            dye_slots,
        })
    }

    /// Dye investment hash → channel index, for the dyes of the translation
    /// block that color this kind of object: weapon channels for weapons,
    /// armor channels for everything else. Shaders carry dyes for both with
    /// distinct hashes; keeping them apart stops armor from picking a weapon
    /// dye, as both map onto indices 0..2.
    fn dye_slots(&self, kind: Kind) -> BTreeMap<u32, u8> {
        self.translation_block
            .as_ref()
            .map_or_else(BTreeMap::new, |block| dye_slots(block, kind))
    }
}

/// Dye investment hash → channel index, for the dyes of `block` that color
/// this kind of object (see [`Definition::dye_slots`]). Destiny 1 lists its
/// dyes the same way, with the same channel hashes, in its
/// `equippingBlock`.
pub(crate) fn dye_slots(block: &TranslationBlock, kind: Kind) -> BTreeMap<u32, u8> {
    let channels = match kind {
        Kind::Weapon => &WEAPON_DYE_CHANNELS,
        Kind::Armor | Kind::Ornament | Kind::Shader => &ARMOR_DYE_CHANNELS,
    };
    [&block.default_dyes, &block.custom_dyes, &block.locked_dyes]
        .into_iter()
        .flatten()
        .filter_map(|dye| {
            let channel = channels.iter().position(|&c| c == dye.channel_hash)?;
            Some((dye.dye_hash, u8::try_from(channel).expect("3 channels")))
        })
        .collect()
}

/// Parses `armor_skins_<class|shared>[_exotic]_<slot>`. Faction-era
/// categories (`v300_armor_skins_*`, ...) and `armor_skins_empty` don't match.
fn ornament_placement(category: &str) -> Option<Placement> {
    let rest = category.strip_prefix("armor_skins_")?;
    let (owner, rest) = rest.split_once('_')?;
    let (exotic, slot) = match rest.strip_prefix("exotic_") {
        Some(slot) => (true, slot),
        None => (false, rest),
    };
    let class = match owner {
        "shared" => None,
        token => Some(Class::from_token(token)?),
    };
    Some(Placement {
        kind: Kind::Ornament,
        class,
        slot: Some(Slot::from_token(slot)?),
        exotic,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    const PLATE: u32 = ARMOR_DYE_CHANNELS[0];
    const WEAPON1: u32 = WEAPON_DYE_CHANNELS[0];
    const WEAPON2: u32 = WEAPON_DYE_CHANNELS[1];

    fn definition(value: serde_json::Value) -> Definition {
        serde_json::from_value(value).expect("valid definition")
    }

    #[test]
    fn places_exotic_weapons_with_weapon_dyes_only() {
        let def = definition(json!({
            "hash": 3_698_448_090_u32,
            "displayProperties": { "name": "Choir of One" },
            "itemType": 3,
            "inventory": { "tierType": 6 },
            "translationBlock": {
                "defaultDyes": [
                    { "dyeHash": 11, "channelHash": WEAPON1 },
                    { "dyeHash": 12, "channelHash": PLATE },
                ],
            },
        }));
        let placement = def.placement().expect("weapons are catalog objects");
        assert_eq!(
            placement,
            Placement {
                kind: Kind::Weapon,
                class: None,
                slot: None,
                exotic: true,
            }
        );
        assert_eq!(def.dye_slots(placement.kind), BTreeMap::from([(11, 0)]));
    }

    #[test]
    fn shaders_map_armor_dyes_but_not_weapon_ones() {
        let def = definition(json!({
            "hash": 1,
            "displayProperties": { "name": "Shader" },
            "plug": { "plugCategoryIdentifier": "shader" },
            "translationBlock": {
                "defaultDyes": [
                    { "dyeHash": 21, "channelHash": WEAPON1 },
                    { "dyeHash": 22, "channelHash": WEAPON2 },
                    { "dyeHash": 23, "channelHash": PLATE },
                ],
            },
        }));
        let placement = def.placement().expect("shader");
        assert_eq!(placement.kind, Kind::Shader);
        assert_eq!(def.dye_slots(placement.kind), BTreeMap::from([(23, 0)]));
    }

    #[test]
    fn parses_ornament_categories() {
        assert_eq!(
            ornament_placement("armor_skins_hunter_exotic_head"),
            Some(Placement {
                kind: Kind::Ornament,
                class: Some(Class::Hunter),
                slot: Some(Slot::Helmet),
                exotic: true,
            })
        );
        assert_eq!(
            ornament_placement("armor_skins_shared_head"),
            Some(Placement {
                kind: Kind::Ornament,
                class: None,
                slot: Some(Slot::Helmet),
                exotic: false,
            })
        );
        assert_eq!(
            ornament_placement("armor_skins_warlock_class").and_then(|p| p.slot),
            Some(Slot::ClassItem)
        );
        for ignored in [
            "armor_skins_empty",
            "v300_armor_skins_titan_head",
            "v350_plugs_armor_skins_titan_broken_head0",
            "armor_skins_titan_head0",
        ] {
            assert_eq!(ornament_placement(ignored), None, "{ignored}");
        }
    }
}
