use std::collections::HashMap;

use serde::Deserialize;

use crate::items::Entry;

/// The fields of a `DestinyCollectibleDefinition` the import reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Collectible {
    pub(super) hash: u32,
    #[serde(default)]
    pub(super) source_string: String,
}

/// Gives a copy of an item without a source (a reissue often has no
/// collectible) the source of the newest copy of the same look that has one:
/// the catalog shows one copy per look, the newest, which may be the one
/// that lacks it.
pub(super) fn share_sources(entries: &mut [Entry]) {
    let keys: Vec<String> = entries
        .iter()
        .map(|entry| crate::items::look_key(entry.placement, &entry.name, &entry.asset))
        .collect();
    let mut known: HashMap<&str, (Option<u32>, u32, String)> = HashMap::new();
    for (entry, key) in entries.iter().zip(&keys) {
        let Some(source) = &entry.source else {
            continue;
        };
        let candidate = (entry.season, entry.hash, source.clone());
        known
            .entry(key.as_str())
            .and_modify(|best| {
                if (candidate.0, candidate.1) > (best.0, best.1) {
                    best.clone_from(&candidate);
                }
            })
            .or_insert(candidate);
    }
    for (entry, key) in entries.iter_mut().zip(&keys) {
        if entry.source.is_none() {
            entry.source = known.get(key.as_str()).map(|(_, _, source)| source.clone());
        }
    }
}

/// What a collectible's `sourceString` says about where the item comes from,
/// without the "Source: " prefix the game puts on it (the site writes its own
/// label). `None` when nothing is left.
#[must_use]
pub fn clean_source(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let text = raw.strip_prefix("Source:").unwrap_or(raw).trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{items::Kind, manifest::placement::Placement};

    fn copy(hash: u32, name: &str, season: Option<u32>, source: Option<&str>) -> Entry {
        Entry {
            game: dfl_types::game::Game::Destiny2,
            hash,
            placement: Placement {
                kind: Kind::Armor,
                class: None,
                slot: None,
                exotic: false,
            },
            name: name.to_owned(),
            icon: None,
            season,
            collectible_hash: None,
            source: source.map(str::to_owned),
            asset: serde_json::json!({ "content": [{ "geometry": ["m.tgxm"] }] }),
            dye_slots: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn a_copy_without_a_source_takes_the_newest_source_of_its_look() {
        let mut entries = [
            copy(
                1,
                "Helm",
                Some(10),
                Some("Season Pass Reward (Season of the Worthy)"),
            ),
            copy(2, "Helm", Some(12), Some("Eververse")),
            copy(3, "Helm", Some(28), None),
            copy(4, "Other", Some(28), None),
            copy(5, "Helm", Some(28), Some("Raid")),
        ];
        share_sources(&mut entries);
        let sources: Vec<Option<&str>> = entries.iter().map(|e| e.source.as_deref()).collect();
        assert_eq!(
            sources,
            [
                Some("Season Pass Reward (Season of the Worthy)"),
                Some("Eververse"),
                Some("Raid"),
                None,
                Some("Raid"),
            ]
        );
    }

    #[test]
    fn source_loses_its_prefix_and_padding() {
        assert_eq!(
            clean_source("Source: Raid: Vault of Glass").as_deref(),
            Some("Raid: Vault of Glass")
        );
        assert_eq!(
            clean_source("  Source:   Eververse \n").as_deref(),
            Some("Eververse")
        );
        assert_eq!(
            clean_source("Complete the quest").as_deref(),
            Some("Complete the quest")
        );
        assert_eq!(clean_source("Source:"), None);
        assert_eq!(clean_source("Source:  "), None);
        assert_eq!(clean_source("  "), None);
        assert_eq!(clean_source(""), None);
    }
}
