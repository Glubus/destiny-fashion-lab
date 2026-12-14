use sea_orm::{DatabaseConnection, TransactionTrait};

use crate::Error;

use crate::items::{self, Entry, Kind, ModelExt as _};
pub use entities::manifest_imports::{ActiveModel, Column, Entity, Model};
pub type ManifestImports = Entity;

/// What the manifest imports table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// The most recent import, if any.
    ///
    /// # Errors
    /// Database errors.
    async fn latest(db: &DatabaseConnection) -> Result<Option<Self>, Error>;

    /// Replaces the catalog with `entries` and records the import of
    /// `version`, in one transaction. Importing a version again replaces its
    /// record.
    ///
    /// # Errors
    /// Database errors; nothing is changed then.
    async fn import(
        db: &DatabaseConnection,
        version: &str,
        entries: Vec<Entry>,
    ) -> Result<Self, Error>;
}

impl ModelExt for Model {
    async fn latest(db: &DatabaseConnection) -> Result<Option<Self>, Error> {
        Ok(queries::manifest_imports::latest(db).await?)
    }

    async fn import(
        db: &DatabaseConnection,
        version: &str,
        entries: Vec<Entry>,
    ) -> Result<Self, Error> {
        let count = |kind: Kind| {
            let n = entries.iter().filter(|e| e.placement.kind == kind).count();
            i64::try_from(n).unwrap_or(i64::MAX)
        };
        let (armor, ornaments, shaders) = (
            count(Kind::Armor),
            count(Kind::Ornament),
            count(Kind::Shader),
        );
        let txn = db.begin().await?;
        items::Model::replace_all(&txn, entries).await?;
        let record =
            queries::manifest_imports::record(&txn, version, armor, ornaments, shaders).await?;
        txn.commit().await?;
        Ok(record)
    }
}
