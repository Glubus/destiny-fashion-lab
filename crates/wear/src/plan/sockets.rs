//! Where the ornament and the shader of a piece of gear sit.

use bungie::SocketEntry;
use wardrobe::character_outfit::DEFAULT_SHADER;

/// The "Default Ornament" plugs of armor and weapons: what an ornament
/// socket holds when no ornament is applied.
pub const DEFAULT_ORNAMENTS: [u32; 4] = [2_931_483_505, 1_959_648_454, 702_981_643, 3_854_296_178];

/// The sockets of a piece of gear that hold its ornament and its shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosmeticSockets {
    pub ornament: Option<OrnamentSocket>,
    pub shader: Option<ShaderSocket>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrnamentSocket {
    pub index: usize,
    /// The plug that restores the base look.
    pub default_plug: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderSocket {
    pub index: usize,
    /// The plug set listing the shaders the player can put in.
    pub plug_set: Option<u32>,
}

impl CosmeticSockets {
    /// Finds them among the socket entries of an item's definition: the
    /// ornament socket starts with a default ornament, the shader socket
    /// with the default shader.
    #[must_use]
    pub fn find(entries: &[SocketEntry]) -> Self {
        let ornament = entries.iter().enumerate().find_map(|(index, entry)| {
            DEFAULT_ORNAMENTS
                .contains(&entry.single_initial_item_hash)
                .then_some(OrnamentSocket {
                    index,
                    default_plug: entry.single_initial_item_hash,
                })
        });
        let shader = entries.iter().enumerate().find_map(|(index, entry)| {
            (entry.single_initial_item_hash == DEFAULT_SHADER).then_some(ShaderSocket {
                index,
                plug_set: entry.reusable_plug_set_hash,
            })
        });
        Self { ornament, shader }
    }
}

#[cfg(test)]
mod tests {
    use bungie::ItemDefinition;
    use serde_json::json;

    use super::*;
    use crate::test_support::{armor_definition, entries};

    #[test]
    fn finds_the_sockets_by_what_they_start_with() {
        let found = CosmeticSockets::find(entries(&armor_definition(5)));
        assert_eq!(
            found.shader,
            Some(ShaderSocket {
                index: 4,
                plug_set: Some(236_342_179)
            })
        );
        assert_eq!(
            found.ornament,
            Some(OrnamentSocket {
                index: 10,
                default_plug: 702_981_643
            })
        );
    }

    #[test]
    fn a_piece_without_cosmetic_sockets_has_none() {
        let definition: ItemDefinition = serde_json::from_value(json!({
            "sockets": { "socketEntries": [
                { "singleInitialItemHash": 5 }, {}, { "singleInitialItemHash": 951_340_179 },
            ] },
        }))
        .expect("valid definition");
        assert_eq!(
            CosmeticSockets::find(entries(&definition)),
            CosmeticSockets {
                ornament: None,
                shader: None
            }
        );
        // A weapon: a shader socket and the other default ornament.
        let weapon: ItemDefinition = serde_json::from_value(json!({
            "sockets": { "socketEntries": [
                { "singleInitialItemHash": 1_959_648_454_u32 },
                { "singleInitialItemHash": 4_248_210_736_u32 },
            ] },
        }))
        .expect("valid definition");
        let found = CosmeticSockets::find(entries(&weapon));
        assert_eq!(found.shader.map(|s| s.index), Some(1));
        assert_eq!(
            found.ornament.map(|o| (o.index, o.default_plug)),
            Some((0, 1_959_648_454))
        );
    }
}
