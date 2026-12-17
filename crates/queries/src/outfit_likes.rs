//! The `outfit_likes` table: who likes a shared outfit.

use entities::outfit_likes::{ActiveModel, Column, Entity};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait,
    PaginatorTrait, QueryFilter, SqlErr,
};

/// Likes outfit `outfit_id` for `account_id`. Liking it again changes
/// nothing, and neither does losing the race to a concurrent like.
///
/// # Errors
/// Database errors.
pub async fn add(db: &impl ConnectionTrait, account_id: i64, outfit_id: i64) -> Result<(), DbErr> {
    let row = ActiveModel {
        account_id: Set(account_id),
        outfit_id: Set(outfit_id),
        ..Default::default()
    };
    match row.insert(db).await {
        Err(err) if matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => Ok(()),
        result => result.map(drop),
    }
}

/// Takes back `account_id`'s like of outfit `outfit_id`; no like is fine.
///
/// # Errors
/// Database errors.
pub async fn remove(
    db: &impl ConnectionTrait,
    account_id: i64,
    outfit_id: i64,
) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::AccountId.eq(account_id))
        .filter(Column::OutfitId.eq(outfit_id))
        .exec(db)
        .await?;
    Ok(())
}

/// Takes back everybody's like of outfit `outfit_id`.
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

/// How many accounts like outfit `outfit_id`.
///
/// # Errors
/// Database errors.
pub async fn count(db: &impl ConnectionTrait, outfit_id: i64) -> Result<u64, DbErr> {
    Entity::find()
        .filter(Column::OutfitId.eq(outfit_id))
        .count(db)
        .await
}

/// Whether `account_id` likes outfit `outfit_id`.
///
/// # Errors
/// Database errors.
pub async fn liked(
    db: &impl ConnectionTrait,
    account_id: i64,
    outfit_id: i64,
) -> Result<bool, DbErr> {
    Ok(Entity::find()
        .filter(Column::AccountId.eq(account_id))
        .filter(Column::OutfitId.eq(outfit_id))
        .one(db)
        .await?
        .is_some())
}
