//! The import of the Bungie manifest into the catalog.

mod bundles;
mod client;
mod destiny1;
mod sources;

use dfl_types::game::Game;
use sea_orm::DatabaseConnection;

use crate::{
    Error,
    items::Kind,
    manifest::{
        definitions::{self, ModelExt as _},
        imports::{self, ModelExt as _},
    },
};
use client::Bungie;
use sources::share_sources;

pub use destiny1::import_destiny1;
pub use sources::clean_source;

const DEFINITIONS: &str = "DestinyInventoryItemDefinition";
const COLLECTIBLES: &str = "DestinyCollectibleDefinition";
const SEASONS: &str = "DestinySeasonDefinition";
const LANGUAGE: &str = "en";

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
    let latest = imports::Model::latest(db, Game::Destiny2).await?;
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
    let import = imports::Model::import(db, Game::Destiny2, &manifest.version, entries).await?;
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
