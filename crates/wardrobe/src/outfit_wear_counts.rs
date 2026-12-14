//! Which accounts wore which shared outfit in game. An account wears an
//! outfit once as far as the outfit's `wears` counter goes, however often
//! it runs it.

use loco_rs::prelude::*;
use sea_orm::{
    TransactionTrait,
    sea_query::{Expr, ExprTrait, OnConflict},
};

use super::outfits;
use crate::Error;
pub use entities::outfit_wear_counts::{ActiveModel, Column, Entity, Model, Relation};

/// What the outfit wear counts table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Records that `account_id` wore the outfit with share code `code`,
    /// and counts it in the outfit's `wears` when the account never wore it
    /// before. `true` when it counted; `false` for a repeat and for an
    /// unknown code. Concurrent runs of one account count once.
    ///
    /// # Errors
    /// Database errors.
    async fn record(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<bool, Error>;
}

impl ModelExt for Model {
    async fn record(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<bool, Error> {
        let Some(outfit) = outfits::Entity::find()
            .filter(outfits::Column::Code.eq(code))
            .one(db)
            .await?
        else {
            return Ok(false);
        };
        // The row and the counter move together.
        let transaction = db.begin().await?;
        let row = ActiveModel {
            account_id: ActiveValue::Set(account_id),
            outfit_id: ActiveValue::Set(outfit.id),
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
        outfits::Entity::update_many()
            .col_expr(
                outfits::Column::Wears,
                Expr::col(outfits::Column::Wears).add(1),
            )
            .filter(outfits::Column::Id.eq(outfit.id))
            .exec(&transaction)
            .await?;
        transaction.commit().await?;
        Ok(true)
    }
}
