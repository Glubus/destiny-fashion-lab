//! The `manifest_imports` table: which manifest versions were imported.

use entities::manifest_imports::{ActiveModel, Column, Entity, Model};
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter,
    QueryOrder,
};

/// The most recent import of the manifest of `game`, if any.
///
/// # Errors
/// Database errors.
pub async fn latest(db: &impl ConnectionTrait, game: &str) -> Result<Option<Model>, DbErr> {
    Entity::find()
        .filter(Column::Game.eq(game))
        .order_by_desc(Column::Id)
        .one(db)
        .await
}

/// Records the import of `version` of the manifest of `game` with the
/// counts of what it brought, replacing the record of the same version, and
/// returns it.
///
/// # Errors
/// Database errors; run it in a transaction to change nothing then.
pub async fn record(
    db: &impl ConnectionTrait,
    game: &str,
    version: &str,
    armor: i64,
    ornaments: i64,
    shaders: i64,
) -> Result<Model, DbErr> {
    Entity::delete_many()
        .filter(Column::Version.eq(version))
        .exec(db)
        .await?;
    ActiveModel {
        game: ActiveValue::Set(game.to_owned()),
        version: ActiveValue::Set(version.to_owned()),
        armor: ActiveValue::Set(armor),
        ornaments: ActiveValue::Set(ornaments),
        shaders: ActiveValue::Set(shaders),
        ..Default::default()
    }
    .insert(db)
    .await
}
