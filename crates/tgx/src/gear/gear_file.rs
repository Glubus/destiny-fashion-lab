//! Gear files (`<gear>.js`): art arrangements and dyes of an item (port of
//! `TGXMLoader.selectArrangement`).

use serde::Deserialize;

use super::{Arrangement, ArtContentSet, Body, Pattern};
use crate::Dye;

/// A gear file (`<gear>.js`): the item's art arrangements and dyes.
#[derive(Debug, Clone, Deserialize)]
pub struct Gear {
    /// Arrangement used without class-specific ones.
    pub art_content: Option<Arrangement>,
    /// Class-specific arrangements.
    #[serde(default)]
    pub art_content_sets: Vec<ArtContentSet>,
    /// Dyes the item comes with.
    #[serde(default)]
    pub default_dyes: Vec<Dye>,
    /// Dyes the item applies as a shader.
    #[serde(default)]
    pub custom_dyes: Vec<Dye>,
    /// Dyes no shader overrides.
    #[serde(default)]
    pub locked_dyes: Vec<Dye>,
}

impl Gear {
    /// Geometry hashes (TGXM identifiers) to draw for `body`. With several
    /// art content sets, the one for `class_hash` wins; with one, it is used
    /// whatever its class.
    #[must_use]
    pub fn geometry_hashes(&self, body: Body, class_hash: u32) -> Vec<&str> {
        self.patterns(body, class_hash)
            .flat_map(|p| p.geometry_hashes.iter().map(String::as_str))
            .collect()
    }

    /// The patterns drawn for `body`, picked like
    /// [`Gear::geometry_hashes`].
    pub fn patterns(&self, body: Body, class_hash: u32) -> impl Iterator<Item = &Pattern> {
        self.arrangement(class_hash)
            .into_iter()
            .flat_map(move |arrangement| arrangement.gear_set.patterns(body))
    }

    fn arrangement(&self, class_hash: u32) -> Option<&Arrangement> {
        match self.art_content_sets.as_slice() {
            [] => self.art_content.as_ref(),
            [only] => Some(&only.arrangement),
            sets => sets
                .iter()
                .find(|s| s.class_hash == class_hash)
                .map(|s| &s.arrangement)
                .or(self.art_content.as_ref()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn female_falls_back_to_base_arrangement() {
        let gear: Gear = serde_json::from_value(json!({
            "art_content_sets": [{ "classHash": 0, "arrangement": { "gear_set": {
                "regions": [],
                "base_art_arrangement": { "hash": 1, "geometry_hashes": ["1-0"] },
                "female_override_art_arrangement": { "hash": 2, "geometry_hashes": ["2-0"] },
            }}}],
        }))
        .expect("gear");
        assert_eq!(gear.geometry_hashes(Body::Female, 0), ["2-0"]);
        assert_eq!(gear.geometry_hashes(Body::Male, 0), ["1-0"]);

        let base_only: Gear = serde_json::from_value(json!({
            "art_content": { "gear_set": {
                "base_art_arrangement": { "hash": 1, "geometry_hashes": ["1-0"] },
            }},
        }))
        .expect("gear");
        assert_eq!(base_only.geometry_hashes(Body::Female, 0), ["1-0"]);
    }

    #[test]
    fn picks_the_class_set_and_region_defaults() {
        let set = |class: u32, hash: &str| {
            json!({ "classHash": class, "arrangement": { "gear_set": {
                "regions": [
                    { "region_index": 0, "pattern_list": [
                        { "hash": 1, "geometry_hashes": [hash] },
                        { "hash": 2, "geometry_hashes": ["alt"] },
                    ]},
                    { "region_index": 30, "pattern_list": [{ "hash": 3, "geometry_hashes": ["skipped"] }] },
                ],
                "base_art_arrangement": { "hash": 4, "geometry_hashes": ["base"] },
            }}})
        };
        let gear: Gear =
            serde_json::from_value(json!({ "art_content_sets": [set(1, "one"), set(2, "two")] }))
                .expect("gear");
        assert_eq!(gear.geometry_hashes(Body::Male, 2), ["two"]);
        assert!(gear.geometry_hashes(Body::Male, 3).is_empty());
    }
}
