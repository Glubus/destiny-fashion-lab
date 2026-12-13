//! Art arrangements of a gear file: the geometries of each body and region.

use serde::Deserialize;

use super::{Body, region};

/// The art arrangement of one class.
#[derive(Debug, Clone, Deserialize)]
pub struct ArtContentSet {
    /// Class the arrangement is for.
    #[serde(rename = "classHash")]
    pub class_hash: u32,
    /// The class's arrangement.
    pub arrangement: Arrangement,
}

/// An art arrangement.
#[derive(Debug, Clone, Deserialize)]
pub struct Arrangement {
    /// Its geometries.
    pub gear_set: GearSet,
}

/// The geometries of an arrangement, by body or by region.
#[derive(Debug, Clone, Deserialize)]
pub struct GearSet {
    /// Regions of items built from parts; empty for armor.
    #[serde(default)]
    pub regions: Vec<Region>,
    /// The geometry without regions.
    pub base_art_arrangement: Option<Pattern>,
    /// The female geometry without regions, if it differs.
    pub female_override_art_arrangement: Option<Pattern>,
}

/// A region and its alternative patterns.
#[derive(Debug, Clone, Deserialize)]
pub struct Region {
    /// Region index; only `-1..=26` are drawn.
    pub region_index: i32,
    /// Alternatives, the first being the default.
    #[serde(default)]
    pub pattern_list: Vec<Pattern>,
}

/// A set of geometries.
#[derive(Debug, Clone, Deserialize)]
pub struct Pattern {
    /// Pattern hash.
    pub hash: u32,
    /// TGXM identifiers of the geometries.
    #[serde(default)]
    pub geometry_hashes: Vec<String>,
}

impl GearSet {
    /// The patterns drawn for `body`: the default of every drawn region, or
    /// without regions the body's arrangement. The female arrangement
    /// falls back to the base one.
    pub(super) fn patterns(&self, body: Body) -> impl Iterator<Item = &Pattern> {
        let female = match body {
            Body::Female => self.female_override_art_arrangement.as_ref(),
            Body::Male => None,
        };
        let whole = female
            .or(self.base_art_arrangement.as_ref())
            .filter(|_| self.regions.is_empty());
        let regions = self
            .regions
            .iter()
            .filter(|r| region::is_drawn(r.region_index))
            .filter_map(|r| r.pattern_list.first());
        whole.into_iter().chain(regions)
    }
}
