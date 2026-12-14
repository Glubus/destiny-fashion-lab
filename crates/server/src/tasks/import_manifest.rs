use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::Path,
    time::Duration,
};

use axum::body::Bytes;
use loco_rs::prelude::*;
use sea_orm::{Database, DbBackend, Statement};
use serde::Deserialize;

use crate::models::manifest_definitions::ModelExt as _;
use crate::models::manifest_imports::ModelExt as _;
use crate::{
    models::{
        items::{Definition, Entry, Kind, Placement, clean_source},
        manifest_definitions::{self, Kind as Extra},
        manifest_imports,
    },
    settings::Settings,
};

/// Covers the ~200 MB definitions download on a slow link.
const HTTP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MANIFEST_PATH: &str = "/Platform/Destiny2/Manifest/";
const DEFINITIONS: &str = "DestinyInventoryItemDefinition";
const COLLECTIBLES: &str = "DestinyCollectibleDefinition";
const LANGUAGE: &str = "en";
/// The source of what Eververse sells, cleaned (see [`clean_source`]).
const EVERVERSE: &str = "Eververse";
/// `itemTypeDisplayName` of an Eververse bundle and of a Bright Engram, in
/// the [`LANGUAGE`] of the definitions read.
const PACKAGE: &str = "Package";
const BRIGHT_ENGRAM: &str = "Bright Engram";
/// The definitions of what an in-game loadout shows: where the manifest
/// lists them, the definition field read, and what it is stored as.
const LOADOUT_DEFINITIONS: [(&str, &str, Extra); 1] =
    [("DestinyLoadoutNameDefinition", "name", Extra::LoadoutName)];

pub struct ImportManifest;

#[async_trait]
impl Task for ImportManifest {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "import_manifest".to_string(),
            detail: "Replace the catalog (and the loadout and weapon definitions beside it) \
                     with the current Bungie manifest, if its version changed or those \
                     definitions are missing (`force:true` imports it anyway)"
                .to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let settings: Settings = ctx.config.settings()?;
        let bungie = Bungie::new(&settings.bungie_base_url)?;
        let force = vars.cli_arg("force").is_ok_and(|v| v == "true");

        let manifest = bungie.manifest().await?;
        let latest = manifest_imports::Model::latest(&ctx.db).await?;
        if !force
            && latest.is_some_and(|l| l.version == manifest.version)
            && !manifest_definitions::Model::is_empty(&ctx.db).await?
        {
            tracing::info!(version = manifest.version, "manifest already imported");
            return Ok(());
        }

        let paths = manifest
            .json_world_component_content_paths
            .get(LANGUAGE)
            .or_err("manifest lists no English definitions")?;
        let definitions_path = paths
            .get(DEFINITIONS)
            .or_err("manifest lists no English DestinyInventoryItemDefinition")?;
        let gear_path = &manifest
            .mobile_gear_asset_data_bases
            .last()
            .or_err("manifest lists no mobileGearAssetDataBases")?
            .path;

        let (candidates, bundles) = bungie.candidates(definitions_path).await?;
        let sources = bungie.sources(paths.get(COLLECTIBLES)).await?;
        let (entries, mut extras) = bungie
            .entries(gear_path, candidates, &sources, &bundles)
            .await?;
        extras.extend(bungie.loadout_definitions(paths).await?);
        let weapons = entries
            .iter()
            .filter(|e| e.placement.kind == Kind::Weapon)
            .count();
        let import = manifest_imports::Model::import(&ctx.db, &manifest.version, entries).await?;
        let extras_count = extras.len();
        manifest_definitions::Model::replace_all(&ctx.db, extras).await?;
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
    fn new(base_url: &str) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .or_err("building the HTTP client")?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    async fn get(&self, path: &str) -> Result<Bytes> {
        let url = format!("{}{path}", self.base_url);
        self.client
            .get(&url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .or_err_with(|| format!("GET {url}"))?
            .bytes()
            .await
            .or_err_with(|| format!("reading {url}"))
    }

    async fn manifest(&self) -> Result<Manifest> {
        let body = self.get(MANIFEST_PATH).await?;
        let envelope: Envelope<Manifest> = serde_json::from_slice(&body)?;
        Ok(envelope.response)
    }

    /// Downloads the item definitions, keeps the catalog candidates and
    /// reads what the Eververse bundles hold.
    async fn candidates(
        &self,
        path: &str,
    ) -> Result<(HashMap<u32, (Definition, Placement)>, Bundles)> {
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

    /// Where each collectible says its item comes from, cleaned (see
    /// [`clean_source`]); collectibles without a source are left out. Without
    /// a path (the manifest lists no collectibles) no item has a source.
    async fn sources(&self, path: Option<&String>) -> Result<HashMap<u32, String>> {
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
    ) -> Result<Vec<manifest_definitions::Row>> {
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
                (!value.is_empty()).then_some(manifest_definitions::Row { kind, hash, value })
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
    ) -> Result<(Vec<Entry>, Vec<manifest_definitions::Row>)> {
        let zipped = self.get(path).await?;
        let dir = tempfile::tempdir()?;
        let db_path = dir.path().join("gear.sqlite");
        {
            let mut archive =
                zip::ZipArchive::new(Cursor::new(zipped)).or_err("opening gear zip")?;
            let mut content = archive.by_index(0).or_err("reading gear zip")?;
            let mut file = std::fs::File::create(&db_path)?;
            std::io::copy(&mut content, &mut file)?;
        }

        let gear = Database::connect(read_only_sqlite_url(&db_path)).await?;
        let rows = gear
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT id, json FROM DestinyGearAssetsDefinition",
            ))
            .await;
        gear.close().await?;

        let mut entries = Vec::with_capacity(candidates.len());
        let mut buckets = Vec::new();
        for row in rows? {
            let id: i64 = row.try_get("", "id")?;
            // Ids are the item hashes stored as signed 32-bit integers:
            // truncating keeps the low 32 bits, which are the hash.
            let hash = id as u32;
            let Some((definition, placement)) = candidates.remove(&hash) else {
                continue;
            };
            let json: String = row.try_get("", "json")?;
            let asset: serde_json::Value = serde_json::from_str(&json)?;
            let bucket = definition.inventory.bucket_type_hash;
            if let Some(mut entry) = definition.into_entry(placement, asset) {
                entry.source = entry
                    .collectible_hash
                    .and_then(|collectible| sources.get(&collectible).cloned())
                    .map(|source| bundles.detail(hash, source));
                if placement.kind == Kind::Weapon {
                    buckets.push(manifest_definitions::Row {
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
