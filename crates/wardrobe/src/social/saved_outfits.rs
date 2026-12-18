//! The outfits an account saved from the gallery, to put them on later.

use crate::Error;
use crate::outfits;
use crate::outfits::ModelExt as _;
pub use entities::saved_outfits::{ActiveModel, Column, Entity, Model, Relation};
use loco_rs::prelude::*;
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
        Ok(queries::saved_outfits::add(db, account_id, outfit.id).await?)
    }

    async fn remove(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<(), Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::saved_outfits::remove(db, account_id, outfit.id).await?)
    }

    async fn list(
        db: &DatabaseConnection,
        account_id: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<outfits::Model>, Error> {
        let page =
            queries::saved_outfits::list(db, account_id, pagination.page, pagination.page_size)
                .await?;
        Ok(outfits::queries::page::response(page, pagination))
    }

    async fn codes(db: &DatabaseConnection, account_id: i64) -> Result<Vec<String>, Error> {
        Ok(queries::saved_outfits::codes(db, account_id).await?)
    }
}
