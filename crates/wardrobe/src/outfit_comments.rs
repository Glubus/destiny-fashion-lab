//! What people said under an outfit, by its share code.

use crate::Error;
use crate::outfits::{self, ModelExt as _};
pub use entities::outfit_comments::{ActiveModel, Column, Entity, Model, Relation};
use loco_rs::prelude::*;
pub type OutfitComments = Entity;

/// What the comments table can do beyond what sea-orm gives [`Model`]. A
/// trait, because the entity lives in the `entities` crate and an inherent
/// `impl` of it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Writes `body` under the outfit with share code `code` as
    /// `account_id`, and answers the row as stored. The text is written as
    /// given: trimming and the rules it must keep are the caller's.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn add(
        db: &DatabaseConnection,
        account_id: i64,
        code: &str,
        body: &str,
    ) -> Result<Model, Error>;

    /// The newest `limit` comments under the outfit with share code `code`,
    /// each with its author's display name, newest first.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn newest(
        db: &DatabaseConnection,
        code: &str,
        limit: u64,
    ) -> Result<Vec<(Model, String)>, Error>;

    /// How many comments the outfit with share code `code` has.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn count(db: &DatabaseConnection, code: &str) -> Result<u64, Error>;

    /// The comment with this id and the outfit it is under, if both are
    /// still there: its author or that outfit's creator may delete it.
    ///
    /// # Errors
    /// Database errors.
    async fn find(
        db: &DatabaseConnection,
        id: i64,
    ) -> Result<Option<(Model, outfits::Model)>, Error>;

    /// Deletes the comment with this id; one already gone is fine.
    ///
    /// # Errors
    /// Database errors.
    async fn remove(db: &DatabaseConnection, id: i64) -> Result<(), Error>;
}

impl ModelExt for Model {
    async fn add(
        db: &DatabaseConnection,
        account_id: i64,
        code: &str,
        body: &str,
    ) -> Result<Model, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_comments::add(db, account_id, outfit.id, body).await?)
    }

    async fn newest(
        db: &DatabaseConnection,
        code: &str,
        limit: u64,
    ) -> Result<Vec<(Model, String)>, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_comments::newest(db, outfit.id, limit).await?)
    }

    async fn count(db: &DatabaseConnection, code: &str) -> Result<u64, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_comments::count(db, outfit.id).await?)
    }

    async fn find(
        db: &DatabaseConnection,
        id: i64,
    ) -> Result<Option<(Model, outfits::Model)>, Error> {
        let Some(comment) = queries::outfit_comments::find(db, id).await? else {
            return Ok(None);
        };
        let Some(outfit) = outfits::Entity::find_by_id(comment.outfit_id)
            .one(db)
            .await?
        else {
            return Ok(None);
        };
        Ok(Some((comment, outfit)))
    }

    async fn remove(db: &DatabaseConnection, id: i64) -> Result<(), Error> {
        Ok(queries::outfit_comments::delete(db, id).await?)
    }
}
