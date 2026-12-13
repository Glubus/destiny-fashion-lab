//! `DestinyGearAssetsDefinition`: the CDN files of an item (port of
//! `TGXMLoader.filterFilesToLoad`).

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Body, region};

/// Platform whose content is decoded.
const PLATFORM: &str = "mobile";

/// A `DestinyGearAssetsDefinition`: gear files and CDN file lists.
#[derive(Debug, Clone, Deserialize)]
pub struct GearAsset {
    /// Gear files (`<gear>.js`) of the item.
    #[serde(default)]
    pub gear: Vec<String>,
    /// File lists, one per platform.
    #[serde(default)]
    pub content: Vec<Content>,
}

/// The CDN files of an item on one platform.
#[derive(Debug, Clone, Deserialize)]
pub struct Content {
    /// `mobile` is the only platform decoded.
    pub platform: String,
    /// `.tgxm` geometry containers.
    #[serde(default)]
    pub geometry: Vec<String>,
    /// `.tgxm.bin` texture containers.
    #[serde(default)]
    pub textures: Vec<String>,
    /// Plate region files.
    #[serde(default)]
    pub plate_regions: Vec<String>,
    /// Files of the dye textures.
    pub dye_index_set: Option<IndexSet>,
    /// Files of the male geometry.
    pub male_index_set: Option<IndexSet>,
    /// Files of the female geometry.
    pub female_index_set: Option<IndexSet>,
    /// Region index (as a string) to its alternative patterns.
    #[serde(default)]
    pub region_index_sets: BTreeMap<String, Vec<IndexSet>>,
}

/// Indexes into [`Content`]'s file lists.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct IndexSet {
    /// Indexes into [`Content::geometry`].
    #[serde(default)]
    pub geometry: Vec<usize>,
    /// Indexes into [`Content::textures`].
    #[serde(default)]
    pub textures: Vec<usize>,
    /// Indexes into [`Content::plate_regions`].
    #[serde(default)]
    pub plate_regions: Vec<usize>,
}

/// CDN file names to download for an item, without duplicates, in index order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files<'a> {
    /// `.tgxm` geometry containers.
    pub geometry: Vec<&'a str>,
    /// `.tgxm.bin` texture containers.
    pub textures: Vec<&'a str>,
    /// Plate region files.
    pub plate_regions: Vec<&'a str>,
}

impl GearAsset {
    /// The files of the mobile content for `body`: the dye textures, plus
    /// the default pattern of each region, or the body's index set when the
    /// item has no regions (armor). `None` without mobile content.
    #[must_use]
    pub fn files(&self, body: Body) -> Option<Files<'_>> {
        let content = self.content.iter().find(|c| c.platform == PLATFORM)?;
        let sets: Vec<&IndexSet> = content.index_sets(body).collect();
        Some(Files {
            geometry: pick(&content.geometry, &sets, |s| &s.geometry),
            textures: pick(&content.textures, &sets, |s| &s.textures),
            plate_regions: pick(&content.plate_regions, &sets, |s| &s.plate_regions),
        })
    }

    /// The dye textures of the mobile content, part of [`Self::files`]:
    /// most armor shares the same ones.
    #[must_use]
    pub fn dye_textures(&self) -> Vec<&str> {
        self.content
            .iter()
            .find(|c| c.platform == PLATFORM)
            .and_then(|content| {
                let set = content.dye_index_set.as_ref()?;
                Some(pick(&content.textures, &[set], |s| &s.textures))
            })
            .unwrap_or_default()
    }
}

impl Content {
    /// The dye set, then the default pattern of every drawn region, or the
    /// body's set without regions.
    fn index_sets(&self, body: Body) -> impl Iterator<Item = &IndexSet> {
        let body_set = match body {
            Body::Male => self.male_index_set.as_ref(),
            Body::Female => self.female_index_set.as_ref(),
        };
        let body_set = body_set.filter(|_| self.region_index_sets.is_empty());
        let regions = self
            .region_index_sets
            .iter()
            .filter(|(key, _)| region::is_drawn_key(key))
            .filter_map(|(_, patterns)| patterns.first());
        self.dye_index_set.iter().chain(body_set).chain(regions)
    }
}

/// The files named by `indexes` of every set, deduplicated, in index order.
fn pick<'a>(
    files: &'a [String],
    sets: &[&IndexSet],
    indexes: fn(&IndexSet) -> &[usize],
) -> Vec<&'a str> {
    let mut picked: Vec<usize> = sets.iter().flat_map(|s| indexes(s)).copied().collect();
    picked.sort_unstable();
    picked.dedup();
    picked
        .into_iter()
        .filter_map(|i| files.get(i).map(String::as_str))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn picks_dye_and_body_files() {
        let asset: GearAsset = serde_json::from_value(json!({
            "gear": ["g.js"],
            "content": [{
                "platform": "mobile",
                "geometry": ["male.tgxm", "female.tgxm"],
                "textures": ["dye0", "dye1", "skin0", "skin1"],
                "dye_index_set": { "geometry": [], "textures": [0, 1] },
                "male_index_set": { "geometry": [0], "textures": [2, 3] },
                "female_index_set": { "geometry": [1], "textures": [2, 3] },
            }],
        }))
        .expect("asset");
        let female = asset.files(Body::Female).expect("mobile content");
        assert_eq!(female.geometry, ["female.tgxm"]);
        assert_eq!(female.textures, ["dye0", "dye1", "skin0", "skin1"]);
        assert_eq!(
            asset.files(Body::Male).expect("mobile").geometry,
            ["male.tgxm"]
        );
    }

    #[test]
    fn regions_replace_the_body_sets() {
        let asset: GearAsset = serde_json::from_value(json!({
            "content": [{
                "platform": "mobile",
                "geometry": ["a", "b", "c", "body"],
                "male_index_set": { "geometry": [3] },
                "region_index_sets": {
                    "0": [{ "geometry": [1] }, { "geometry": [0] }],
                    "27": [{ "geometry": [2] }],
                    "-1": [{ "geometry": [0] }],
                },
            }],
        }))
        .expect("asset");
        let files = asset.files(Body::Male).expect("mobile content");
        assert_eq!(files.geometry, ["a", "b"]);
    }

    #[test]
    fn needs_mobile_content() {
        let asset: GearAsset =
            serde_json::from_value(json!({ "content": [{ "platform": "ps4" }] })).expect("asset");
        assert_eq!(asset.files(Body::Male), None);
    }
}
