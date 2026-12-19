//! The `manifest_definitions` table: small manifest definitions that sit
//! next to the catalog, and the read of the downloaded Bungie gear database.

use std::collections::HashMap;

use entities::manifest_definitions::{ActiveModel, Column, Entity};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, DbErr, EntityTrait, QueryFilter, Statement,
};

use crate::sql;

/// Rows per insert statement: 5 bound columns each stays far below
/// `SQLite`'s 32 766 variables.
const INSERT_BATCH: usize = 1000;

/// See `sql/manifest_definitions/gear_assets.sql`.
const GEAR_ASSETS: &str = sql::body(include_str!("../sql/manifest_definitions/gear_assets.sql"));

/// See `sql/manifest_definitions/destiny1_items.sql`.
const DESTINY1_ITEMS: &str = sql::body(include_str!(
    "../sql/manifest_definitions/destiny1_items.sql"
));

/// See `sql/manifest_definitions/destiny1_reward_sources.sql`.
const DESTINY1_REWARD_SOURCES: &str = sql::body(include_str!(
    "../sql/manifest_definitions/destiny1_reward_sources.sql"
));

/// Whether the table holds no definition.
///
/// # Errors
/// Database errors.
pub async fn is_empty(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(Entity::find().one(db).await?.is_none())
}

/// Replaces every definition with `rows`.
///
/// # Errors
/// Database errors; run it in a transaction to change nothing then.
pub async fn replace_all(db: &impl ConnectionTrait, rows: Vec<ActiveModel>) -> Result<(), DbErr> {
    Entity::delete_many().exec(db).await?;
    crate::insert_in_batches(db, rows, INSERT_BATCH).await
}

/// The values of the definitions of `kind` with these hashes, keyed by hash;
/// unknown hashes are absent.
///
/// # Errors
/// Database errors.
pub async fn values(
    db: &impl ConnectionTrait,
    kind: &str,
    hashes: &[u32],
) -> Result<HashMap<u32, String>, DbErr> {
    let rows = Entity::find()
        .filter(Column::Kind.eq(kind))
        .filter(Column::Hash.is_in(hashes.iter().copied().map(i64::from)))
        .all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| Some((u32::try_from(row.hash).ok()?, row.value)))
        .collect())
}

/// Every `(id, json)` row of the gear asset database `gear`, a connection to
/// the manifest's `SQLite` file; `id` is an item hash as a signed integer.
///
/// # Errors
/// Database errors, or a row that is not an integer and a string.
pub async fn gear_assets(gear: &impl ConnectionTrait) -> Result<Vec<(i64, String)>, DbErr> {
    id_json_rows(gear, GEAR_ASSETS).await
}

/// Every `(id, json)` row of the item definitions of the Destiny 1 world
/// database `world`, a connection to the manifest's `SQLite` file; `id` is
/// an item hash as a signed integer.
///
/// # Errors
/// Database errors, or a row that is not an integer and a string.
pub async fn destiny1_items(world: &impl ConnectionTrait) -> Result<Vec<(i64, String)>, DbErr> {
    id_json_rows(world, DESTINY1_ITEMS).await
}

/// Every `(id, json)` row of the reward sources of the Destiny 1 world
/// database `world`; `id` is a source hash as a signed integer.
///
/// # Errors
/// Database errors, or a row that is not an integer and a string.
pub async fn destiny1_reward_sources(
    world: &impl ConnectionTrait,
) -> Result<Vec<(i64, String)>, DbErr> {
    id_json_rows(world, DESTINY1_REWARD_SOURCES).await
}

/// The `(id, json)` rows `sql` selects from a manifest `SQLite` file.
async fn id_json_rows(db: &impl ConnectionTrait, sql: &str) -> Result<Vec<(i64, String)>, DbErr> {
    db.query_all_raw(Statement::from_string(DbBackend::Sqlite, sql))
        .await?
        .into_iter()
        .map(|row| Ok((row.try_get("", "id")?, row.try_get("", "json")?)))
        .collect()
}
