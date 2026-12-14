use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    TransactionTrait,
};

use crate::Error;
use sea_orm::QueryOrder;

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
        Ok(Entity::find().order_by_desc(Column::Id).one(db).await?)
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
        let record = ActiveModel {
            version: ActiveValue::Set(version.to_owned()),
            armor: ActiveValue::Set(count(Kind::Armor)),
            ornaments: ActiveValue::Set(count(Kind::Ornament)),
            shaders: ActiveValue::Set(count(Kind::Shader)),
            ..Default::default()
        };
        let txn = db.begin().await?;
        items::Model::replace_all(&txn, entries).await?;
        Entity::delete_many()
            .filter(Column::Version.eq(version))
            .exec(&txn)
            .await?;
        let record = record.insert(&txn).await?;
        txn.commit().await?;
        Ok(record)
    }
}
