//! Which season an item belongs to. The manifest no longer says it: `seasonHash` is left on a few dozen items, and nothing in it ties the watermark every
//! seasonal item carries to its season. The import reads that tie from DIM's community table ([`WATERMARKS_URL`]) and the seasons' names from the manifest.

use std::collections::HashMap;

use serde::Deserialize;

use super::definition::{Definition, DisplayProperties};

/// DIM's table of watermark icon path → season number (`d2-additional-info`, MIT), kept up to date by its maintainers each season.
pub const WATERMARKS_URL: &str = "https://raw.githubusercontent.com/DestinyItemManager/d2-additional-info/master/output/watermark-to-season.json";

/// The source the game gives what the season pass rewards, cleaned (see `clean_source`).
const SEASON_PASS: &str = "Season Pass Reward";

/// The fields of a `DestinySeasonDefinition` the import reads.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonDefinition {
    pub hash: u32,
    #[serde(default)]
    pub season_number: u32,
    #[serde(default)]
    pub display_properties: DisplayProperties,
}

/// The seasons, keyed every way an item points at one.
#[derive(Debug, Default)]
pub struct Seasons {
    /// Season hash → season number.
    numbers: HashMap<u32, u32>,
    /// Season number → name ("Season of the Wish").
    names: HashMap<u32, String>,
    /// Watermark icon path → season number.
    watermarks: HashMap<String, u32>,
}

impl Seasons {
    #[must_use]
    pub fn new(
        definitions: impl IntoIterator<Item = SeasonDefinition>,
        watermarks: HashMap<String, u32>,
    ) -> Self {
        let mut seasons = Self {
            watermarks,
            ..Self::default()
        };
        for season in definitions {
            let number = season.season_number;
            seasons.numbers.insert(season.hash, number);
            if !season.display_properties.name.is_empty() {
                seasons.names.insert(number, season.display_properties.name);
            }
        }
        seasons
    }

    /// The season number of an item: its `seasonHash`'s, else its watermark's (current or shelved).
    #[must_use]
    pub fn of(&self, definition: &Definition) -> Option<u32> {
        definition
            .season_hash
            .and_then(|hash| self.numbers.get(&hash).copied())
            .or_else(|| {
                [
                    &definition.icon_watermark,
                    &definition.icon_watermark_shelved,
                ]
                .into_iter()
                .flatten()
                .find_map(|watermark| self.watermarks.get(watermark).copied())
            })
    }

    /// `source`, with the season's name when it is the season pass's ("Season Pass Reward (Season of the Wish)").
    #[must_use]
    pub fn detail(&self, source: String, season: Option<u32>) -> String {
        match season.and_then(|season| self.names.get(&season)) {
            Some(name) if source == SEASON_PASS => format!("{source} ({name})"),
            _ => source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn season(hash: u32, number: u32, name: &str) -> SeasonDefinition {
        SeasonDefinition {
            hash,
            season_number: number,
            display_properties: DisplayProperties {
                name: name.to_owned(),
                icon: None,
            },
        }
    }

    fn item(
        season_hash: Option<u32>,
        watermark: Option<&str>,
        shelved: Option<&str>,
    ) -> Definition {
        serde_json::from_value(serde_json::json!({
            "hash": 1, "seasonHash": season_hash, "iconWatermark": watermark, "iconWatermarkShelved": shelved,
        }))
        .expect("definition")
    }

    fn seasons() -> Seasons {
        let watermarks = HashMap::from([
            ("/wish.png".to_owned(), 23),
            ("/wish-shelved.png".to_owned(), 23),
        ]);
        Seasons::new(
            [
                season(7, 22, "Season of the Witch"),
                season(8, 23, "Season of the Wish"),
            ],
            watermarks,
        )
    }

    #[test]
    fn an_item_takes_its_season_hash_else_its_watermark() {
        let seasons = seasons();
        assert_eq!(
            seasons.of(&item(Some(7), Some("/wish.png"), None)),
            Some(22)
        );
        assert_eq!(seasons.of(&item(None, Some("/wish.png"), None)), Some(23));
        assert_eq!(
            seasons.of(&item(None, Some("/unknown.png"), Some("/wish-shelved.png"))),
            Some(23)
        );
        assert_eq!(seasons.of(&item(None, Some("/unknown.png"), None)), None);
        assert_eq!(seasons.of(&item(Some(99), None, None)), None);
    }

    #[test]
    fn only_the_season_pass_source_is_named_after_its_season() {
        let seasons = seasons();
        assert_eq!(
            seasons.detail(SEASON_PASS.to_owned(), Some(23)),
            "Season Pass Reward (Season of the Wish)"
        );
        assert_eq!(seasons.detail(SEASON_PASS.to_owned(), None), SEASON_PASS);
        assert_eq!(seasons.detail(SEASON_PASS.to_owned(), Some(5)), SEASON_PASS);
        assert_eq!(
            seasons.detail("Eververse".to_owned(), Some(23)),
            "Eververse"
        );
    }
}
