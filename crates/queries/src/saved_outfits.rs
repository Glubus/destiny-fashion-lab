//! The `saved_outfits` table: the outfits an account kept from the gallery.

use entities::{
    outfits,
    saved_outfits::{ActiveModel, Column, Entity, Relation},
};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait,
    JoinType, QueryFilter, QueryOrder, QuerySelect, RelationTrait, SqlErr,
};

use crate::{Page, page::paginate};

/// Saves outfit `outfit_id` for `account_id`. Saving it again changes
/// nothing, and neither does losing the race to a concurrent save of it.
///
/// # Errors
/// Database errors.
pub async fn add(db: &impl ConnectionTrait, account_id: i64, outfit_id: i64) -> Result<(), DbErr> {
    let already = Entity::find()
        .filter(Column::AccountId.eq(account_id))
        .filter(Column::OutfitId.eq(outfit_id))
        .one(db)
        .await?;
    if already.is_some() {
        return Ok(());
    }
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

/// Takes outfit `outfit_id` off `account_id`'s saved ones; not saved is
/// fine.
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

/// Takes outfit `outfit_id` off everybody's saved ones.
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

/// Page `page` (from 1) of the outfits `account_id` saved, the last saved
/// first.
///
/// # Errors
/// Database errors.
pub async fn list(
    db: &impl ConnectionTrait,
    account_id: i64,
    page: u64,
    page_size: u64,
) -> Result<Page<outfits::Model>, DbErr> {
    let select = outfits::Entity::find()
        .join(JoinType::InnerJoin, Relation::Outfits.def().rev())
        .filter(Column::AccountId.eq(account_id))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id);
    paginate(db, select, page, page_size).await
}

/// The share codes of everything `account_id` saved, the last saved first.
///
/// # Errors
/// Database errors.
pub async fn codes(db: &impl ConnectionTrait, account_id: i64) -> Result<Vec<String>, DbErr> {
    outfits::Entity::find()
        .select_only()
        .column(outfits::Column::Code)
        .join(JoinType::InnerJoin, Relation::Outfits.def().rev())
        .filter(Column::AccountId.eq(account_id))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .into_tuple()
        .all(db)
        .await
}

/// How many accounts saved each of the outfits with these ids, as
/// `(outfit id, saves)`; an outfit nobody saved is absent.
///
/// # Errors
/// Database errors.
pub async fn counts(
    db: &impl ConnectionTrait,
    outfit_ids: &[i64],
) -> Result<Vec<(i64, i64)>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::OutfitId)
        .column_as(Column::Id.count(), "saves")
        .filter(Column::OutfitId.is_in(outfit_ids.iter().copied()))
        .group_by(Column::OutfitId)
        .into_tuple()
        .all(db)
        .await
}
