//! Small manifest definitions that sit next to the catalog: the names of
//! the in-game loadouts and the bucket of each weapon. `import_manifest`
//! replaces them as a whole.

use std::collections::HashMap;

use sea_orm::{ActiveValue, DatabaseConnection, TransactionTrait};

use crate::Error;

pub use entities::manifest_definitions::{ActiveModel, Column, Entity, Model};
pub type ManifestDefinitions = Entity;

/// What a row defines; its `value` is read accordingly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `DestinyLoadoutNameDefinition.name`.
    LoadoutName,
    /// `DestinyLoadoutIconDefinition.iconImagePath`.
    LoadoutIcon,
    /// `DestinyLoadoutColorDefinition.colorImagePath`.
    LoadoutColor,
    /// `inventory.bucketTypeHash` of a weapon, as a decimal string.
    WeaponBucket,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoadoutName => "loadout_name",
            Self::LoadoutIcon => "loadout_icon",
            Self::LoadoutColor => "loadout_color",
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

/// What the manifest definitions table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Whether nothing was imported yet.
    ///
    /// # Errors
    /// Database errors.
    async fn is_empty(db: &DatabaseConnection) -> Result<bool, Error>;

    /// Replaces every definition with `rows`, in one transaction.
    ///
    /// # Errors
    /// Database errors; nothing is changed then.
    async fn replace_all(db: &DatabaseConnection, rows: Vec<Row>) -> Result<(), Error>;

    /// The values of the definitions of `kind` with these hashes, keyed by
    /// hash; unknown hashes are absent.
    ///
    /// # Errors
    /// Database errors.
    async fn values(
        db: &DatabaseConnection,
        kind: Kind,
        hashes: &[u32],
    ) -> Result<HashMap<u32, String>, Error>;
}

impl ModelExt for Model {
    async fn is_empty(db: &DatabaseConnection) -> Result<bool, Error> {
        Ok(queries::manifest_definitions::is_empty(db).await?)
    }

    async fn replace_all(db: &DatabaseConnection, rows: Vec<Row>) -> Result<(), Error> {
        let rows = rows
            .into_iter()
            .map(|row| ActiveModel {
                kind: ActiveValue::Set(row.kind.as_str().to_owned()),
                hash: ActiveValue::Set(i64::from(row.hash)),
                value: ActiveValue::Set(row.value),
                ..Default::default()
            })
            .collect();
        let txn = db.begin().await?;
        queries::manifest_definitions::replace_all(&txn, rows).await?;
        txn.commit().await?;
        Ok(())
    }

    async fn values(
        db: &DatabaseConnection,
        kind: Kind,
        hashes: &[u32],
    ) -> Result<HashMap<u32, String>, Error> {
        Ok(queries::manifest_definitions::values(db, kind.as_str(), hashes).await?)
    }
}
