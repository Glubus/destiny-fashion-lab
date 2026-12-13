use loco_rs::prelude::*;
use sea_orm::QueryOrder;

pub use super::_entities::manifest_imports::{ActiveModel, Column, Entity, Model};
use super::items::{self, Entry, Kind};
pub type ManifestImports = Entity;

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
    /// The most recent import, if any.
    ///
    /// # Errors
    /// Database errors.
    pub async fn latest(db: &DatabaseConnection) -> ModelResult<Option<Self>> {
        Ok(Entity::find().order_by_desc(Column::Id).one(db).await?)
    }

    /// Replaces the catalog with `entries` and records the import of
    /// `version`, in one transaction. Importing a version again replaces its
    /// record.
    ///
    /// # Errors
    /// Database errors; nothing is changed then.
    pub async fn import(
        db: &DatabaseConnection,
        version: &str,
        entries: Vec<Entry>,
    ) -> ModelResult<Self> {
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
