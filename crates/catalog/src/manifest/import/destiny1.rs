//! The import of the Destiny 1 manifest: its armor and armor shaders, beside
//! the Destiny 2 catalog. Bungie no longer changes it, so it is imported
//! once (again with `force`), apart from the daily Destiny 2 import.

use std::collections::{BTreeSet, HashMap};

use dfl_types::{game::Game, guardian::Class};
use sea_orm::DatabaseConnection;
use serde::Deserialize;

use super::client::{Bungie, GearDatabase};
use crate::{
    Error,
    items::{Entry, Kind, Slot, has_render_data},
    manifest::{
        definition::TranslationBlock,
        imports::{self, ModelExt as _},
        placement::{ITEM_TYPE_ARMOR, Placement, TIER_EXOTIC, dye_slots},
    },
};

/// The Destiny 1 manifest: unlike Destiny 2's, it needs the API key.
const MANIFEST_PATH: &str = "/d1/Platform/Destiny/Manifest/";
const LANGUAGE: &str = "en";
/// `bucketTypeHash` of armor shaders.
const SHADER_BUCKET: u32 = 2_973_005_342;

/// The answer of a Destiny 1 platform call.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Envelope<T> {
    response: Option<T>,
    #[serde(default)]
    error_status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: String,
    /// Language → path of the zipped `SQLite` world database.
    mobile_world_content_paths: HashMap<String, String>,
    /// The last one holds every asset; the first only stubs.
    mobile_gear_asset_data_bases: Vec<GearDatabase>,
}

/// The fields of a Destiny 1 `DestinyInventoryItemDefinition` the import
/// reads.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Definition {
    item_hash: u32,
    #[serde(default)]
    item_name: String,
    icon: Option<String>,
    #[serde(default)]
    item_type: i32,
    #[serde(default)]
    class_type: i32,
    #[serde(default)]
    bucket_type_hash: u32,
    #[serde(default)]
    tier_type: i32,
    #[serde(default)]
    redacted: bool,
    /// The dyes of the item, as Destiny 2's `translationBlock` lists them.
    equipping_block: Option<TranslationBlock>,
    /// Reward sources (`DestinyRewardSourceDefinition`): where the item
    /// comes from.
    #[serde(default)]
    source_hashes: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RewardSource {
    hash: u32,
    #[serde(default)]
    source_name: String,
}

impl Definition {
    /// Armor of a class and slot, or an armor shader; `None` for the rest
    /// and for what cannot be shown (redacted, unnamed).
    fn placement(&self) -> Option<Placement> {
        if self.redacted || self.item_name.is_empty() {
            return None;
        }
        if self.bucket_type_hash == SHADER_BUCKET {
            return Some(Placement {
                kind: Kind::Shader,
                class: None,
                slot: None,
                exotic: false,
            });
        }
        if self.item_type != ITEM_TYPE_ARMOR {
            return None;
        }
        Some(Placement {
            kind: Kind::Armor,
            class: Some(Class::from_class_type(self.class_type)?),
            slot: Some(Slot::from_bucket(self.bucket_type_hash)?),
            exotic: self.tier_type == TIER_EXOTIC,
        })
    }

    /// The catalog row, or `None` when the asset has no 3D data for this
    /// kind of object. The source names every reward source, in order.
    fn into_entry(
        self,
        placement: Placement,
        asset: serde_json::Value,
        sources: &HashMap<u32, String>,
    ) -> Option<Entry> {
        if !has_render_data(placement.kind, &asset) {
            return None;
        }
        let mut seen = BTreeSet::new();
        let names: Vec<&str> = self
            .source_hashes
            .iter()
            .filter_map(|hash| sources.get(hash))
            .filter(|name| seen.insert(name.as_str()))
            .map(String::as_str)
            .collect();
        Some(Entry {
            game: Game::Destiny1,
            hash: self.item_hash,
            placement,
            dye_slots: self
                .equipping_block
                .as_ref()
                .map(|block| dye_slots(block, placement.kind))
                .unwrap_or_default(),
            name: self.item_name,
            icon: self.icon,
            season: None,
            collectible_hash: None,
            source: (!names.is_empty()).then(|| names.join(", ")),
            asset,
        })
    }
}

/// Replaces the Destiny 1 catalog with the Destiny 1 manifest of the Bungie
/// API at `base_url`, read with the application's `api_key`, unless that
/// version is already imported; `force` imports it anyway. The Destiny 2
/// catalog is left as it is.
///
/// # Errors
/// [`Error::ApiKeyMissing`] without a key, [`Error::Refused`] when Bungie
/// refuses the call; when the manifest or its databases cannot be
/// downloaded or read, or on database errors.
pub async fn import_destiny1(
    db: &DatabaseConnection,
    base_url: &str,
    api_key: &str,
    force: bool,
) -> Result<(), Error> {
    if api_key.trim().is_empty() {
        return Err(Error::ApiKeyMissing);
    }
    let bungie = Bungie::new(base_url)?;
    let body = bungie.get_with_key(MANIFEST_PATH, api_key).await?;
    let envelope: Envelope<Manifest> = serde_json::from_slice(&body)?;
    let manifest = envelope.response.ok_or(Error::Refused {
        status: envelope.error_status,
    })?;

    let latest = imports::Model::latest(db, Game::Destiny1).await?;
    if !force && latest.is_some_and(|l| l.version == manifest.version) {
        tracing::info!(
            version = manifest.version,
            "Destiny 1 manifest already imported"
        );
        return Ok(());
    }
    let world_path = manifest
        .mobile_world_content_paths
        .get(LANGUAGE)
        .ok_or(Error::Manifest {
            what: "English Destiny 1 world database",
        })?;
    let gear_path = &manifest
        .mobile_gear_asset_data_bases
        .last()
        .ok_or(Error::Manifest {
            what: "mobileGearAssetDataBases",
        })?
        .path;

    let (items, sources) = bungie
        .read_sqlite(world_path, async |world| {
            let items = queries::manifest_definitions::destiny1_items(world).await?;
            let sources = queries::manifest_definitions::destiny1_reward_sources(world).await?;
            Ok((items, sources))
        })
        .await?;
    let candidates = candidates(&items)?;
    let sources = source_names(&sources)?;
    let assets = bungie
        .read_sqlite(gear_path, queries::manifest_definitions::gear_assets)
        .await?;
    let entries = entries(candidates, &assets, &sources)?;

    let import = imports::Model::import(db, Game::Destiny1, &manifest.version, entries).await?;
    tracing::info!(
        version = import.version,
        armor = import.armor,
        shaders = import.shaders,
        "Destiny 1 manifest imported"
    );
    Ok(())
}

/// The armor and armor shaders among the `(id, json)` item definitions, by
/// hash.
fn candidates(rows: &[(i64, String)]) -> Result<HashMap<u32, (Definition, Placement)>, Error> {
    let mut candidates = HashMap::new();
    for (_, json) in rows {
        let definition: Definition = serde_json::from_str(json)?;
        if let Some(placement) = definition.placement() {
            candidates.insert(definition.item_hash, (definition, placement));
        }
    }
    Ok(candidates)
}

/// The name of each reward source that has one.
fn source_names(rows: &[(i64, String)]) -> Result<HashMap<u32, String>, Error> {
    let mut names = HashMap::new();
    for (_, json) in rows {
        let source: RewardSource = serde_json::from_str(json)?;
        let name = source.source_name.trim();
        if !name.is_empty() {
            names.insert(source.hash, name.to_owned());
        }
    }
    Ok(names)
}

/// Pairs each candidate with its asset from the `(id, json)` rows of the gear
/// asset database; candidates without 3D data are dropped.
fn entries(
    mut candidates: HashMap<u32, (Definition, Placement)>,
    assets: &[(i64, String)],
    sources: &HashMap<u32, String>,
) -> Result<Vec<Entry>, Error> {
    let mut entries = Vec::with_capacity(candidates.len());
    for (id, json) in assets {
        // Ids are the item hashes stored as signed 32-bit integers:
        // truncating keeps the low 32 bits, which are the hash.
        let hash = *id as u32;
        let Some((definition, placement)) = candidates.remove(&hash) else {
            continue;
        };
        let asset: serde_json::Value = serde_json::from_str(json)?;
        entries.extend(definition.into_entry(placement, asset, sources));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    const PLATE: u32 = 662_199_250;
    const CLOTH: u32 = 1_367_384_683;
    const SUIT: u32 = 218_592_586;

    /// The Spliced Cosmoclast Helm as the world database holds it (the
    /// fields the import reads, and a few it skips).
    fn helm() -> serde_json::Value {
        json!({
            "itemHash": 3_138_343_136_u32,
            "itemName": "Spliced Cosmoclast Helm",
            "icon": "/common/destiny_content/icons/d8e503872e86f63c8512d1fb243f8140.jpg",
            "tierType": 5,
            "itemTypeName": "Helmet",
            "bucketTypeHash": 3_448_274_439_u32,
            "equippingBlock": {
                "gearArtArrangementIndex": 4033,
                "defaultDyes": [
                    { "channelHash": PLATE, "dyeHash": 453_715_891 },
                    { "channelHash": CLOTH, "dyeHash": 3_602_605_694_u32 },
                    { "channelHash": SUIT, "dyeHash": 1_497_189_765 },
                ],
                "lockedDyes": [],
                "customDyes": [],
            },
            "hasGeometry": true,
            "itemType": 2,
            "classType": 0,
            "sourceHashes": [4_160_622_434_u32, 2_964_550_958_u32, 4_160_622_434_u32],
            "redacted": false,
        })
    }

    /// The Sulfur Burnish armor shader.
    fn shader() -> serde_json::Value {
        json!({
            "itemHash": 2_561_402_280_u32,
            "itemName": "Sulfur Burnish",
            "icon": "/common/destiny_content/icons/e66307ed1ff8c4c61cdc31dca0d702b5.jpg",
            "tierType": 5,
            "itemTypeName": "Armor Shader",
            "bucketTypeHash": SHADER_BUCKET,
            "equippingBlock": {
                "defaultDyes": [{ "channelHash": PLATE, "dyeHash": 1_311_673_267 }],
                "lockedDyes": [],
                "customDyes": [
                    { "channelHash": PLATE, "dyeHash": 1_311_673_267 },
                    { "channelHash": CLOTH, "dyeHash": 165_595_774 },
                    { "channelHash": SUIT, "dyeHash": 2_788_874_629_u32 },
                ],
            },
            "itemType": 0,
            "classType": 3,
            "sourceHashes": [],
        })
    }

    fn row(hash: u32, value: &serde_json::Value) -> (i64, String) {
        (i64::from(hash.cast_signed()), value.to_string())
    }

    #[test]
    fn imports_armor_and_armor_shaders_with_their_dyes_and_sources() {
        let ghost = json!({
            "itemHash": 7, "itemName": "Ghost Shell", "itemType": 2,
            "classType": 3, "bucketTypeHash": 4_023_194_814_u32,
        });
        let redacted = json!({
            "itemHash": 8, "itemName": "Helm", "itemType": 2, "classType": 0,
            "bucketTypeHash": 3_448_274_439_u32, "redacted": true,
        });
        let no_asset = json!({
            "itemHash": 9, "itemName": "Helm", "itemType": 2, "classType": 1,
            "bucketTypeHash": 3_448_274_439_u32,
        });
        let definitions = [
            row(3_138_343_136, &helm()),
            row(2_561_402_280, &shader()),
            row(7, &ghost),
            row(8, &redacted),
            row(9, &no_asset),
        ];
        let candidates = candidates(&definitions).expect("definitions");
        let mut kept: Vec<u32> = candidates.keys().copied().collect();
        kept.sort_unstable();
        assert_eq!(kept, [9, 2_561_402_280, 3_138_343_136]);

        let sources = source_names(&[
            row(
                4_160_622_434,
                &json!({ "hash": 4_160_622_434_u32, "sourceName": "Rise of Iron" }),
            ),
            row(
                2_964_550_958,
                &json!({ "hash": 2_964_550_958_u32, "sourceName": "Archon's Forge" }),
            ),
            row(5, &json!({ "hash": 5, "sourceName": "" })),
        ])
        .expect("sources");
        let mesh = json!({
            "gear": ["f7138111960253a61f0c7a17720c453b.js"],
            "content": [{ "platform": "mobile", "geometry": ["3fd6.tgxm"], "textures": [] }],
        });
        let dyes = json!({ "gear": ["acb62bfde6fc2adb650b0f74d892038b.js"], "content": [] });
        let assets = [
            row(3_138_343_136, &mesh),
            row(2_561_402_280, &dyes),
            row(8, &mesh),
        ];
        let mut entries = entries(candidates, &assets, &sources).expect("entries");
        entries.sort_by_key(|entry| entry.hash);

        let [shader, helm] = entries.as_slice() else {
            panic!("two entries, got {entries:?}");
        };
        assert_eq!(helm.game, Game::Destiny1);
        assert_eq!(
            helm.placement,
            Placement {
                kind: Kind::Armor,
                class: Some(Class::Titan),
                slot: Some(Slot::Helmet),
                exotic: false,
            }
        );
        assert_eq!(helm.name, "Spliced Cosmoclast Helm");
        assert_eq!(
            helm.dye_slots,
            BTreeMap::from([(453_715_891, 0), (3_602_605_694, 1), (1_497_189_765, 2)])
        );
        assert_eq!(helm.source.as_deref(), Some("Rise of Iron, Archon's Forge"));
        assert_eq!((helm.season, helm.collectible_hash), (None, None));
        assert_eq!(helm.asset, mesh);

        assert_eq!(shader.placement.kind, Kind::Shader);
        assert_eq!(shader.placement.class, None);
        assert_eq!(
            shader.dye_slots,
            BTreeMap::from([(1_311_673_267, 0), (165_595_774, 1), (2_788_874_629, 2)])
        );
        assert_eq!(shader.source, None);
    }
}
