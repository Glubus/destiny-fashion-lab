//! The outfits an account saved from the gallery, to put them on later.

use loco_rs::prelude::*;
use sea_orm::{JoinType, QuerySelect, RelationTrait, SqlErr};

use super::outfits;
use crate::Error;
use crate::outfits::ModelExt as _;
pub use entities::saved_outfits::{ActiveModel, Column, Entity, Model, Relation};
pub type SavedOutfits = Entity;

/// What the saved outfits table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Saves the outfit with share code `code` for `account_id`, listed or
    /// not: whoever has the code may. Saving it again changes nothing.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database
    /// errors.
    async fn add(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<(), Error>;

    /// Takes the outfit with share code `code` off `account_id`'s saved
    /// ones. Not saved is fine.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database
    /// errors.
    async fn remove(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<(), Error>;

    /// One page of the outfits `account_id` saved, the last saved first.
    ///
    /// # Errors
    /// Database errors.
    async fn list(
        db: &DatabaseConnection,
        account_id: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<outfits::Model>, Error>;

    /// The share codes of everything `account_id` saved, for a page to know
    /// which of its outfits are.
    ///
    /// # Errors
    /// Database errors.
    async fn codes(db: &DatabaseConnection, account_id: i64) -> Result<Vec<String>, Error>;
}

impl ModelExt for Model {
    async fn add(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<(), Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        let already = Entity::find()
            .filter(Column::AccountId.eq(account_id))
            .filter(Column::OutfitId.eq(outfit.id))
            .one(db)
            .await?;
        if already.is_some() {
            return Ok(());
        }
        let row = ActiveModel {
            account_id: ActiveValue::Set(account_id),
            outfit_id: ActiveValue::Set(outfit.id),
            ..Default::default()
        };
        match row.insert(db).await {
            // A concurrent request saved it first: the same outcome.
            Err(err) if matches!(err.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
                Ok(())
            }
            result => result.map(drop).map_err(Into::into),
        }
    }

    async fn remove(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<(), Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Entity::delete_many()
            .filter(Column::AccountId.eq(account_id))
            .filter(Column::OutfitId.eq(outfit.id))
            .exec(db)
            .await?;
        Ok(())
    }

    async fn list(
        db: &DatabaseConnection,
        account_id: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<outfits::Model>, Error> {
        let select = outfits::Entity::find()
            .join(JoinType::InnerJoin, Relation::Outfits.def().rev())
            .filter(Column::AccountId.eq(account_id))
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id);
        crate::page::fetch(db, select, pagination).await
    }

    async fn codes(db: &DatabaseConnection, account_id: i64) -> Result<Vec<String>, Error> {
        Ok(outfits::Entity::find()
            .select_only()
            .column(outfits::Column::Code)
            .join(JoinType::InnerJoin, Relation::Outfits.def().rev())
            .filter(Column::AccountId.eq(account_id))
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id)
            .into_tuple()
            .all(db)
            .await?)
    }
}
