//! The `outfit_comments` table: what people said under a shared outfit.

use entities::{
    accounts,
    outfit_comments::{ActiveModel, Column, Entity, Model},
};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
};

/// Writes `body` under outfit `outfit_id` as `account_id`, and answers the
/// row as stored.
///
/// # Errors
/// Database errors.
pub async fn add(
    db: &impl ConnectionTrait,
    account_id: i64,
    outfit_id: i64,
    body: &str,
) -> Result<Model, DbErr> {
    ActiveModel {
        account_id: Set(account_id),
        outfit_id: Set(outfit_id),
        body: Set(body.to_owned()),
        ..Default::default()
    }
    .insert(db)
    .await
}

/// The comment with this id, if there is one.
///
/// # Errors
/// Database errors.
pub async fn find(db: &impl ConnectionTrait, id: i64) -> Result<Option<Model>, DbErr> {
    Entity::find_by_id(id).one(db).await
}

/// Deletes the comment with this id; one already gone is fine.
///
/// # Errors
/// Database errors.
pub async fn delete(db: &impl ConnectionTrait, id: i64) -> Result<(), DbErr> {
    Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

/// Deletes every comment under outfit `outfit_id`.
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

/// How many comments outfit `outfit_id` has.
///
/// # Errors
/// Database errors.
pub async fn count(db: &impl ConnectionTrait, outfit_id: i64) -> Result<u64, DbErr> {
    Entity::find()
        .filter(Column::OutfitId.eq(outfit_id))
        .count(db)
        .await
}

/// The newest `limit` comments under outfit `outfit_id`, each with the
/// display name of its author; an account is always there, the empty name
/// is for a row the foreign key let in before its account went.
///
/// # Errors
/// Database errors.
pub async fn newest(
    db: &impl ConnectionTrait,
    outfit_id: i64,
    limit: u64,
) -> Result<Vec<(Model, String)>, DbErr> {
    Ok(Entity::find()
        .filter(Column::OutfitId.eq(outfit_id))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .find_also_related(accounts::Entity)
        .all(db)
        .await?
        .into_iter()
        .map(|(comment, author)| (comment, author.map_or_else(String::new, |a| a.display_name)))
        .collect())
}
