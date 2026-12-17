//! The `outfit_tags` table: the tags an outfit's creator gave it.

use entities::outfit_tags::{ActiveModel, Column, Entity};
use sea_orm::{
    ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect,
};

/// The tags of outfit `outfit_id`, in the order the creator gave them.
///
/// # Errors
/// Database errors.
pub async fn list(db: &impl ConnectionTrait, outfit_id: i64) -> Result<Vec<String>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Tag)
        .filter(Column::OutfitId.eq(outfit_id))
        .order_by_asc(Column::Position)
        .order_by_asc(Column::Id)
        .into_tuple::<String>()
        .all(db)
        .await
}

/// Replaces the tags of outfit `outfit_id` with `tags`, in order. Two tags
/// with the same text cannot both be stored.
///
/// # Errors
/// Database errors, including a duplicate tag.
pub async fn replace(
    db: &impl ConnectionTrait,
    outfit_id: i64,
    tags: &[String],
) -> Result<(), DbErr> {
    delete_of_outfit(db, outfit_id).await?;
    if tags.is_empty() {
        return Ok(());
    }
    let rows = tags
        .iter()
        .enumerate()
        .map(|(position, tag)| ActiveModel {
            outfit_id: Set(outfit_id),
            tag: Set(tag.clone()),
            position: Set(i32::try_from(position).unwrap_or(i32::MAX)),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    Entity::insert_many(rows)
        .exec_without_returning(db)
        .await
        .map(drop)
}

/// Deletes every tag of outfit `outfit_id`.
///
/// # Errors
/// Database errors.
pub async fn delete_of_outfit(db: &impl ConnectionTrait, outfit_id: i64) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::OutfitId.eq(outfit_id))
        .exec(db)
        .await?;
    Ok(())
}
