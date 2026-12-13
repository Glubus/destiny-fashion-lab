//! Picks the dye of each armor channel (port of `resolveGearDyes` and
//! `processGearDyes`).

use std::collections::BTreeMap;

use super::Dye;
use crate::Gear;

/// Armor dye channels: plate, cloth, suit.
pub const ARMOR_CHANNELS: usize = 3;

/// A gear file and the armor channel of each of its dyes (investment hash →
/// channel `0..3`, from the item definition's translation block).
#[derive(Debug, Clone, Copy)]
pub struct DyeSource<'a> {
    /// The gear file holding the dyes.
    pub gear: &'a Gear,
    /// Investment hash to armor channel.
    pub channels: &'a BTreeMap<u32, u8>,
}

impl<'a> DyeSource<'a> {
    /// The dyes of `dyes` that color armor, with their channel.
    fn armor(self, dyes: &'a [Dye]) -> impl Iterator<Item = (usize, &'a Dye)> {
        dyes.iter().filter_map(move |dye| {
            let channel = usize::from(*self.channels.get(&dye.investment_hash)?);
            (channel < ARMOR_CHANNELS).then_some((channel, dye))
        })
    }
}

/// The dye of each armor channel: the item's default dyes, overridden by
/// the shader's custom dyes (the item's own without a shader), then by the
/// item's locked dyes.
#[must_use]
pub fn resolve_dyes<'a>(
    item: DyeSource<'a>,
    shader: Option<DyeSource<'a>>,
) -> [Option<&'a Dye>; ARMOR_CHANNELS] {
    let custom = shader.unwrap_or(item);
    let layers = item
        .armor(&item.gear.default_dyes)
        .chain(custom.armor(&custom.gear.custom_dyes))
        .chain(item.armor(&item.gear.locked_dyes));
    let mut resolved = [None; ARMOR_CHANNELS];
    for (channel, dye) in layers {
        resolved[channel] = Some(dye);
    }
    resolved
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn gear(default: &[(u32, u8)], custom: &[(u32, u8)], locked: &[(u32, u8)]) -> Gear {
        let dyes = |list: &[(u32, u8)]| -> Vec<serde_json::Value> {
            list.iter()
                .map(|&(hash, slot)| {
                    json!({
                        "investment_hash": hash,
                        "slot_type_index": slot,
                        "material_properties": { "primary_albedo_tint": [f64::from(hash), 0.0, 0.0, 1.0] },
                    })
                })
                .collect()
        };
        serde_json::from_value(json!({
            "default_dyes": dyes(default),
            "custom_dyes": dyes(custom),
            "locked_dyes": dyes(locked),
        }))
        .expect("gear")
    }

    fn hashes(resolved: [Option<&Dye>; 3]) -> [Option<u32>; 3] {
        resolved.map(|d| d.map(|d| d.investment_hash))
    }

    #[test]
    fn shader_custom_dyes_override_defaults_and_locked_dyes_win() {
        let item = gear(&[(1, 0), (2, 1), (3, 2)], &[(4, 0)], &[(5, 2)]);
        let item_channels = BTreeMap::from([(1, 0), (2, 1), (3, 2), (4, 0), (5, 2)]);
        let shader = gear(&[], &[(10, 0), (11, 1), (12, 0)], &[]);
        // 12 is a weapon dye: not in the armor channel map.
        let shader_channels = BTreeMap::from([(10, 0), (11, 1)]);

        let item = DyeSource {
            gear: &item,
            channels: &item_channels,
        };
        let shader = DyeSource {
            gear: &shader,
            channels: &shader_channels,
        };
        assert_eq!(
            hashes(resolve_dyes(item, Some(shader))),
            [Some(10), Some(11), Some(5)]
        );
        assert_eq!(
            hashes(resolve_dyes(item, None)),
            [Some(4), Some(2), Some(5)]
        );
    }

    #[test]
    fn channels_come_from_the_translation_block_not_the_gear_file() {
        let item = gear(&[(1, 2)], &[], &[]);
        let channels = BTreeMap::from([(1, 0)]);
        let source = DyeSource {
            gear: &item,
            channels: &channels,
        };
        assert_eq!(hashes(resolve_dyes(source, None)), [Some(1), None, None]);
    }

    #[test]
    fn ignores_channels_past_the_armor() {
        let item = gear(&[(1, 0)], &[], &[]);
        let channels = BTreeMap::from([(1, 3)]);
        let source = DyeSource {
            gear: &item,
            channels: &channels,
        };
        assert_eq!(hashes(resolve_dyes(source, None)), [None; 3]);
    }
}
