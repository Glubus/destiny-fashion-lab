use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::Path,
    time::Duration,
};

use axum::body::Bytes;
use sea_orm::{Database, DatabaseConnection};
use serde::Deserialize;

use crate::{
    Error,
    items::{Entry, Kind},
    manifest::{
        definition::Definition,
        definitions::{self, Kind as Extra, ModelExt as _},
        imports::{self, ModelExt as _},
        placement::Placement,
        seasons::{SeasonDefinition, Seasons},
    },
};

/// Covers the ~200 MB definitions download on a slow link.
const HTTP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MANIFEST_PATH: &str = "/Platform/Destiny2/Manifest/";
const DEFINITIONS: &str = "DestinyInventoryItemDefinition";
const COLLECTIBLES: &str = "DestinyCollectibleDefinition";
const SEASONS: &str = "DestinySeasonDefinition";
const LANGUAGE: &str = "en";
/// The source of what Eververse sells, cleaned (see [`clean_source`]).
const EVERVERSE: &str = "Eververse";
/// `itemTypeDisplayName` of an Eververse bundle and of a Bright Engram, in
/// the [`LANGUAGE`] of the definitions read.
const PACKAGE: &str = "Package";
const BRIGHT_ENGRAM: &str = "Bright Engram";
/// The definitions of what an in-game loadout shows: where the manifest
/// lists them, the definition field read, and what it is stored as.
const LOADOUT_DEFINITIONS: [(&str, &str, Extra); 3] = [
    ("DestinyLoadoutNameDefinition", "name", Extra::LoadoutName),
    (
        "DestinyLoadoutIconDefinition",
        "iconImagePath",
        Extra::LoadoutIcon,
    ),
    (
        "DestinyLoadoutColorDefinition",
        "colorImagePath",
        Extra::LoadoutColor,
    ),
];

/// Replaces the catalog (and the loadout and weapon definitions beside it)
/// with the manifest of the Bungie API at `base_url`, unless that version
/// is already imported and the definitions are there; `force` imports it
/// anyway. The seasons of the items come from the watermark table at
/// `watermarks_url` (see [`WATERMARKS_URL`](super::seasons::WATERMARKS_URL)).
///
/// # Errors
/// When the manifest or the definitions cannot be downloaded or read, or
/// on database errors.
pub async fn import(
    db: &DatabaseConnection,
    base_url: &str,
    watermarks_url: &str,
    force: bool,
) -> Result<(), Error> {
    let bungie = Bungie::new(base_url)?;

    let manifest = bungie.manifest().await?;
    let latest = imports::Model::latest(db).await?;
    if !force
        && latest.is_some_and(|l| l.version == manifest.version)
        && !definitions::Model::is_empty(db).await?
    {
        tracing::info!(version = manifest.version, "manifest already imported");
        return Ok(());
    }

    let paths = manifest
        .json_world_component_content_paths
        .get(LANGUAGE)
        .ok_or(Error::Manifest {
            what: "English definitions",
        })?;
    let definitions_path = paths.get(DEFINITIONS).ok_or(Error::Manifest {
        what: "English DestinyInventoryItemDefinition",
    })?;
    let gear_path = &manifest
        .mobile_gear_asset_data_bases
        .last()
        .ok_or(Error::Manifest {
            what: "mobileGearAssetDataBases",
        })?
        .path;

    let seasons = bungie.seasons(paths.get(SEASONS), watermarks_url).await?;
    let (candidates, bundles) = bungie.candidates(definitions_path).await?;
    let sources = bungie.sources(paths.get(COLLECTIBLES)).await?;
    let (mut entries, mut extras) = bungie
        .entries(gear_path, candidates, &sources, &bundles, &seasons)
        .await?;
    share_sources(&mut entries);
    extras.extend(bungie.loadout_definitions(paths).await?);
    let weapons = entries
        .iter()
        .filter(|e| e.placement.kind == Kind::Weapon)
        .count();
    let import = imports::Model::import(db, &manifest.version, entries).await?;
    let extras_count = extras.len();
    definitions::Model::replace_all(db, extras).await?;
    tracing::info!(
        version = import.version,
        armor = import.armor,
        ornaments = import.ornaments,
        shaders = import.shaders,
        weapons,
        definitions = extras_count,
        "manifest imported"
    );
    Ok(())
}

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(rename = "Response")]
    response: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: String,
    json_world_component_content_paths: HashMap<String, HashMap<String, String>>,
    mobile_gear_asset_data_bases: Vec<GearDatabase>,
}

/// The fields of a `DestinyCollectibleDefinition` the import reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Collectible {
    hash: u32,
    #[serde(default)]
    source_string: String,
}

#[derive(Deserialize)]
struct GearDatabase {
    path: String,
}

/// Where Eververse sells each item, read from what the packages (its
/// bundles) and the Bright Engrams hold.
#[derive(Default)]
struct Bundles {
    /// Item hash → name of the package holding it; of several, the first by
    /// name.
    packages: HashMap<u32, String>,
    bright_engrams: HashSet<u32>,
}

impl Bundles {
    fn read(&mut self, definition: &Definition) {
        let Some(preview) = &definition.preview else {
            return;
        };
        match definition.item_type_display_name.as_str() {
            PACKAGE => {
                let name = &definition.display_properties.name;
                if name.is_empty() {
                    return;
                }
                for hash in preview.held() {
                    let kept = self.packages.entry(hash).or_insert_with(|| name.clone());
                    if name < kept {
                        kept.clone_from(name);
                    }
                }
            }
            BRIGHT_ENGRAM => self.bright_engrams.extend(preview.held()),
            _ => {}
        }
    }

    /// `source`, with where in Eververse when Eververse sells the item: its
    /// bundle ("Eververse (Polar Wolf Set)"), else the Bright Engrams.
    fn detail(&self, hash: u32, source: String) -> String {
        if source != EVERVERSE {
            return source;
        }
        if let Some(package) = self.packages.get(&hash) {
            format!("{source} ({package})")
        } else if self.bright_engrams.contains(&hash) {
            format!("{source} (Bright Engrams)")
        } else {
            source
        }
    }
}

/// Gives a copy of an item without a source (a reissue often has no
/// collectible) the source of the newest copy of the same look that has one:
/// the catalog shows one copy per look, the newest, which may be the one
/// that lacks it.
fn share_sources(entries: &mut [Entry]) {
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

/// `sqlite:<path>?mode=ro`, with forward slashes: `sqlite://C:\…` is not a
/// valid URL (`C` reads as a host) and sea-orm rejects it.
fn read_only_sqlite_url(path: &Path) -> String {
    format!(
        "sqlite:{}?mode=ro",
        path.display().to_string().replace('\\', "/")
    )
}

struct Bungie {
    client: reqwest::Client,
    base_url: String,
}

impl Bungie {
    fn new(base_url: &str) -> Result<Self, Error> {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(Error::Client)?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    async fn get(&self, path: &str) -> Result<Bytes, Error> {
        self.fetch(format!("{}{path}", self.base_url)).await
    }

    async fn fetch(&self, url: String) -> Result<Bytes, Error> {
        let download = async {
            self.client
                .get(&url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)?
                .bytes()
                .await
        };
        download
            .await
            .map_err(|source| Error::Download { url, source })
    }

    async fn manifest(&self) -> Result<Manifest, Error> {
        let body = self.get(MANIFEST_PATH).await?;
        let envelope: Envelope<Manifest> = serde_json::from_slice(&body)?;
        Ok(envelope.response)
    }

    /// Downloads the item definitions, keeps the catalog candidates and
    /// reads what the Eververse bundles hold.
    async fn candidates(
        &self,
        path: &str,
    ) -> Result<(HashMap<u32, (Definition, Placement)>, Bundles), Error> {
        let body = self.get(path).await?;
        let definitions: HashMap<String, Definition> = serde_json::from_slice(&body)?;
        drop(body);
        let mut bundles = Bundles::default();
        let candidates = definitions
            .into_values()
            .filter_map(|d| {
                bundles.read(&d);
                let placement = d.placement()?;
                Some((d.hash, (d, placement)))
            })
            .collect();
        Ok((candidates, bundles))
    }

    /// The seasons of the manifest at `path`, and the table of watermark →
    /// season at `watermarks_url`. Without a path (the manifest lists no
    /// seasons) seasons have no names; without the table (it cannot be
    /// read) items have the season their `seasonHash` says only.
    async fn seasons(&self, path: Option<&String>, watermarks_url: &str) -> Result<Seasons, Error> {
        let definitions: HashMap<String, SeasonDefinition> = match path {
            Some(path) => serde_json::from_slice(&self.get(path).await?)?,
            None => {
                tracing::warn!("manifest lists no English DestinySeasonDefinition");
                HashMap::new()
            }
        };
        let watermarks = match self.fetch(watermarks_url.to_owned()).await {
            Ok(body) => serde_json::from_slice(&body).unwrap_or_else(|error| {
                tracing::warn!(%error, watermarks_url, "season watermark table unreadable");
                HashMap::new()
            }),
            Err(error) => {
                tracing::warn!(%error, "season watermark table unavailable");
                HashMap::new()
            }
        };
        Ok(Seasons::new(definitions.into_values(), watermarks))
    }

    /// Where each collectible says its item comes from, cleaned (see
    /// [`clean_source`]); collectibles without a source are left out. Without
    /// a path (the manifest lists no collectibles) no item has a source.
    async fn sources(&self, path: Option<&String>) -> Result<HashMap<u32, String>, Error> {
        let Some(path) = path else {
            tracing::warn!("manifest lists no English DestinyCollectibleDefinition");
            return Ok(HashMap::new());
        };
        let body = self.get(path).await?;
        let collectibles: HashMap<String, Collectible> = serde_json::from_slice(&body)?;
        Ok(collectibles
            .into_values()
            .filter_map(|c| Some((c.hash, clean_source(&c.source_string)?)))
            .collect())
    }

    /// The name of each in-game loadout definition the manifest lists. A
    /// table the manifest does not list is skipped: the loadouts then go by
    /// their slot.
    async fn loadout_definitions(
        &self,
        paths: &HashMap<String, String>,
    ) -> Result<Vec<definitions::Row>, Error> {
        let mut rows = Vec::new();
        for (table, field, kind) in LOADOUT_DEFINITIONS {
            let Some(path) = paths.get(table) else {
                tracing::warn!(table, "manifest lists no such definitions");
                continue;
            };
            let body = self.get(path).await?;
            let definitions: HashMap<String, serde_json::Value> = serde_json::from_slice(&body)?;
            rows.extend(definitions.into_values().filter_map(|definition| {
                let hash = u32::try_from(definition.get("hash")?.as_u64()?).ok()?;
                let value = definition.get(field)?.as_str()?.to_owned();
                (!value.is_empty()).then_some(definitions::Row { kind, hash, value })
            }));
        }
        Ok(rows)
    }

    /// Downloads the gear asset database (a zip holding one `SQLite` file)
    /// and pairs each candidate with its asset; candidates without 3D data
    /// are dropped. Also gives the bucket of each weapon kept.
    async fn entries(
        &self,
        path: &str,
        mut candidates: HashMap<u32, (Definition, Placement)>,
        sources: &HashMap<u32, String>,
        bundles: &Bundles,
        seasons: &Seasons,
    ) -> Result<(Vec<Entry>, Vec<definitions::Row>), Error> {
        let zipped = self.get(path).await?;
        let dir = tempfile::tempdir()?;
        let db_path = dir.path().join("gear.sqlite");
        {
            let mut archive = zip::ZipArchive::new(Cursor::new(zipped))?;
            let mut content = archive.by_index(0)?;
            let mut file = std::fs::File::create(&db_path)?;
            std::io::copy(&mut content, &mut file)?;
        }

        let gear = Database::connect(read_only_sqlite_url(&db_path)).await?;
        let rows = queries::manifest_definitions::gear_assets(&gear).await;
        gear.close().await?;

        let mut entries = Vec::with_capacity(candidates.len());
        let mut buckets = Vec::new();
        for (id, json) in rows? {
            // Ids are the item hashes stored as signed 32-bit integers:
            // truncating keeps the low 32 bits, which are the hash.
            let hash = id as u32;
            let Some((definition, placement)) = candidates.remove(&hash) else {
                continue;
            };
            let asset: serde_json::Value = serde_json::from_str(&json)?;
            let bucket = definition.inventory.bucket_type_hash;
            let season = seasons.of(&definition);
            if let Some(mut entry) = definition.into_entry(placement, asset, season) {
                entry.source = entry
                    .collectible_hash
                    .and_then(|collectible| sources.get(&collectible).cloned())
                    .map(|source| seasons.detail(bundles.detail(hash, source), season));
                if placement.kind == Kind::Weapon {
                    buckets.push(definitions::Row {
                        kind: Extra::WeaponBucket,
                        hash,
                        value: bucket.to_string(),
                    });
                }
                entries.push(entry);
            }
        }
        Ok((entries, buckets))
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

    fn copy(hash: u32, name: &str, season: Option<u32>, source: Option<&str>) -> Entry {
        Entry {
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
