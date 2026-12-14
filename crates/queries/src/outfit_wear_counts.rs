//! The `outfit_wear_counts` table: which accounts wore which outfit.

use entities::outfit_wear_counts::{ActiveModel, Column, Entity};
use sea_orm::{
    ActiveValue::Set, ConnectionTrait, DbErr, EntityTrait, TransactionSession as _,
    TransactionTrait, sea_query::OnConflict,
};

use crate::outfits;

/// Records that `account_id` wore the outfit with share code `code`, and
/// counts it in the outfit's `wears` when the account never wore it before.
/// `true` when it counted; `false` for a repeat and for an unknown code.
/// The row and the counter move in one transaction, and concurrent runs of
/// one account count once (the unique index settles it).
///
/// # Errors
/// Database errors.
pub async fn record(
    db: &(impl ConnectionTrait + TransactionTrait),
    account_id: i64,
    code: &str,
) -> Result<bool, DbErr> {
    let Some(outfit) = outfits::find_by_code(db, code).await? else {
        return Ok(false);
    };
    let transaction = db.begin().await?;
    let row = ActiveModel {
        account_id: Set(account_id),
        outfit_id: Set(outfit.id),
        ..Default::default()
    };
    let inserted = Entity::insert(row)
        .on_conflict(
            OnConflict::columns([Column::AccountId, Column::OutfitId])
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(&transaction)
        .await?;
    if inserted == 0 {
        return Ok(false);
    }
    outfits::add_wear(&transaction, code).await?;
    transaction.commit().await?;
    Ok(true)
}
