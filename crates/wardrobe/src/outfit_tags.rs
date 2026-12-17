//! The tags an outfit's creator gave it, by its share code.

use crate::Error;
use crate::outfits::{self, ModelExt as _};
pub use entities::outfit_tags::{ActiveModel, Column, Entity, Model, Relation};
use loco_rs::prelude::*;
pub type OutfitTags = Entity;

/// What the tags table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl`
/// of it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// The tags of the outfit with share code `code`, in the order its
    /// creator gave them.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn list(db: &DatabaseConnection, code: &str) -> Result<Vec<String>, Error>;

    /// Replaces the tags of the outfit with share code `code` with `tags`,
    /// in order. They are taken as given: normalizing them, and the rules
    /// they must keep, are the caller's.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn replace(db: &DatabaseConnection, code: &str, tags: &[String]) -> Result<(), Error>;
}

impl ModelExt for Model {
    async fn list(db: &DatabaseConnection, code: &str) -> Result<Vec<String>, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_tags::list(db, outfit.id).await?)
    }

    async fn replace(db: &DatabaseConnection, code: &str, tags: &[String]) -> Result<(), Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        let transaction = db.begin().await?;
        queries::outfit_tags::replace(&transaction, outfit.id, tags).await?;
        transaction.commit().await?;
        Ok(())
    }
}
