use std::{collections::HashMap, io::Cursor, path::Path, time::Duration};

use axum::body::Bytes;
use sea_orm::{Database, DatabaseConnection};
use serde::Deserialize;

use super::{
    bundles::Bundles,
    sources::{Collectible, clean_source},
};
use crate::{
    Error,
    items::{Entry, Kind},
    manifest::{
        definition::Definition,
        definitions::{self, Kind as Extra},
        placement::Placement,
        seasons::{SeasonDefinition, Seasons},
    },
};

/// Covers the ~200 MB definitions download on a slow link.
const HTTP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MANIFEST_PATH: &str = "/Platform/Destiny2/Manifest/";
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

#[derive(Deserialize)]
pub(super) struct Envelope<T> {
    #[serde(rename = "Response")]
    pub(super) response: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Manifest {
    pub(super) version: String,
    pub(super) json_world_component_content_paths: HashMap<String, HashMap<String, String>>,
    pub(super) mobile_gear_asset_data_bases: Vec<GearDatabase>,
}

#[derive(Deserialize)]
pub(super) struct GearDatabase {
    pub(super) path: String,
}

/// `sqlite:<path>?mode=ro`, with forward slashes: `sqlite://C:\…` is not a
/// valid URL (`C` reads as a host) and sea-orm rejects it.
fn read_only_sqlite_url(path: &Path) -> String {
    format!(
        "sqlite:{}?mode=ro",
        path.display().to_string().replace('\\', "/")
    )
}

pub(super) struct Bungie {
    client: reqwest::Client,
    base_url: String,
}

impl Bungie {
    pub(super) fn new(base_url: &str) -> Result<Self, Error> {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(Error::Client)?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    pub(super) async fn get(&self, path: &str) -> Result<Bytes, Error> {
        self.fetch(format!("{}{path}", self.base_url)).await
    }

    /// A platform call that needs the application's API key (the Destiny 1
    /// API does; the Destiny 2 manifest does not).
    pub(super) async fn get_with_key(&self, path: &str, api_key: &str) -> Result<Bytes, Error> {
        let url = format!("{}{path}", self.base_url);
        let request = self.client.get(&url).header("X-API-Key", api_key);
        self.send(request, url).await
    }

    async fn fetch(&self, url: String) -> Result<Bytes, Error> {
        self.send(self.client.get(&url), url).await
    }

    async fn send(&self, request: reqwest::RequestBuilder, url: String) -> Result<Bytes, Error> {
        let download = async {
            request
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

    pub(super) async fn manifest(&self) -> Result<Manifest, Error> {
        let body = self.get(MANIFEST_PATH).await?;
        let envelope: Envelope<Manifest> = serde_json::from_slice(&body)?;
        Ok(envelope.response)
    }

    /// Downloads the item definitions, keeps the catalog candidates and
    /// reads what the Eververse bundles hold.
    pub(super) async fn candidates(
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
    pub(super) async fn seasons(
        &self,
        path: Option<&String>,
        watermarks_url: &str,
    ) -> Result<Seasons, Error> {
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
    pub(super) async fn sources(
        &self,
        path: Option<&String>,
    ) -> Result<HashMap<u32, String>, Error> {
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
    pub(super) async fn loadout_definitions(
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
    pub(super) async fn entries(
        &self,
        path: &str,
        mut candidates: HashMap<u32, (Definition, Placement)>,
        sources: &HashMap<u32, String>,
        bundles: &Bundles,
        seasons: &Seasons,
    ) -> Result<(Vec<Entry>, Vec<definitions::Row>), Error> {
        let rows = self
            .read_sqlite(path, queries::manifest_definitions::gear_assets)
            .await?;

        let mut entries = Vec::with_capacity(candidates.len());
        let mut buckets = Vec::new();
        for (id, json) in rows {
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

    /// Downloads the manifest database at `path` (a zip holding one
    /// `SQLite` file) and gives `read` a read-only connection to it; the
    /// file is gone afterwards.
    pub(super) async fn read_sqlite<T>(
        &self,
        path: &str,
        read: impl AsyncFnOnce(&DatabaseConnection) -> Result<T, sea_orm::DbErr>,
    ) -> Result<T, Error> {
        let zipped = self.get(path).await?;
        let dir = tempfile::tempdir()?;
        let db_path = dir.path().join("manifest.sqlite");
        {
            let mut archive = zip::ZipArchive::new(Cursor::new(zipped))?;
            let mut content = archive.by_index(0)?;
            let mut file = std::fs::File::create(&db_path)?;
            std::io::copy(&mut content, &mut file)?;
        }
        let db = Database::connect(read_only_sqlite_url(&db_path)).await?;
        let read = read(&db).await;
        db.close().await?;
        Ok(read?)
    }
}
