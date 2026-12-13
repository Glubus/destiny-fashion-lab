//! Small manifest definitions that sit next to the catalog: the names of
//! the in-game loadouts and the bucket of each weapon. `import_manifest`
//! replaces them as a whole.

use std::collections::HashMap;

use loco_rs::prelude::*;

pub use super::_entities::manifest_definitions::{ActiveModel, Column, Entity, Model};
pub type ManifestDefinitions = Entity;

/// Rows per insert statement: 5 bound columns each stays far below
/// `SQLite`'s 32 766 variables.
const INSERT_BATCH: usize = 1000;

/// What a row defines; its `value` is read accordingly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `DestinyLoadoutNameDefinition.name`.
    LoadoutName,
    /// `inventory.bucketTypeHash` of a weapon, as a decimal string.
    WeaponBucket,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoadoutName => "loadout_name",
            Self::WeaponBucket => "weapon_bucket",
        }
    }
}

/// A row to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub hash: u32,
    pub value: String,
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = sea_orm::ActiveValue::Set(chrono::Utc::now().into());
            Ok(this)
        } else {
            Ok(self)
        }
    }
}

impl Model {
    /// Whether nothing was imported yet.
    ///
    /// # Errors
    /// Database errors.
    pub async fn is_empty(db: &DatabaseConnection) -> ModelResult<bool> {
        Ok(Entity::find().one(db).await?.is_none())
    }

    /// Replaces every definition with `rows`, in one transaction.
    ///
    /// # Errors
    /// Database errors; nothing is changed then.
    pub async fn replace_all(db: &DatabaseConnection, rows: Vec<Row>) -> ModelResult<()> {
        let txn = db.begin().await?;
        Entity::delete_many().exec(&txn).await?;
        let mut rows = rows
            .into_iter()
            .map(|row| ActiveModel {
                kind: ActiveValue::Set(row.kind.as_str().to_owned()),
                hash: ActiveValue::Set(i64::from(row.hash)),
                value: ActiveValue::Set(row.value),
                ..Default::default()
            })
            .peekable();
        while rows.peek().is_some() {
            let batch: Vec<ActiveModel> = rows.by_ref().take(INSERT_BATCH).collect();
            Entity::insert_many(batch)
                .exec_without_returning(&txn)
                .await?;
        }
        txn.commit().await?;
        Ok(())
    }

    /// The values of the definitions of `kind` with these hashes, keyed by
    /// hash; unknown hashes are absent.
    ///
    /// # Errors
    /// Database errors.
    pub async fn values(
        db: &DatabaseConnection,
        kind: Kind,
        hashes: &[u32],
    ) -> ModelResult<HashMap<u32, String>> {
        let rows = Entity::find()
            .filter(Column::Kind.eq(kind.as_str()))
            .filter(Column::Hash.is_in(hashes.iter().copied().map(i64::from)))
            .all(db)
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| Some((u32::try_from(row.hash).ok()?, row.value)))
            .collect())
    }
}
