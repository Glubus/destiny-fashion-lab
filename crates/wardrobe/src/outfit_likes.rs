//! Who likes an outfit, by its share code.

use crate::Error;
use crate::outfits::{self, ModelExt as _};
pub use entities::outfit_likes::{ActiveModel, Column, Entity, Model, Relation};
use loco_rs::prelude::*;
pub type OutfitLikes = Entity;

/// What the likes table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl`
/// of it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Likes the outfit with share code `code` as `account_id`, or takes
    /// the like back; either is fine when already so.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn set(
        db: &DatabaseConnection,
        account_id: i64,
        code: &str,
        liked: bool,
    ) -> Result<(), Error>;

    /// How many accounts like the outfit with share code `code`.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn count(db: &DatabaseConnection, code: &str) -> Result<u64, Error>;

    /// Whether `account_id` likes the outfit with share code `code`.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code, or database errors.
    async fn liked(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<bool, Error>;
}

impl ModelExt for Model {
    async fn set(
        db: &DatabaseConnection,
        account_id: i64,
        code: &str,
        liked: bool,
    ) -> Result<(), Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        if liked {
            queries::outfit_likes::add(db, account_id, outfit.id).await?;
        } else {
            queries::outfit_likes::remove(db, account_id, outfit.id).await?;
        }
        Ok(())
    }

    async fn count(db: &DatabaseConnection, code: &str) -> Result<u64, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_likes::count(db, outfit.id).await?)
    }

    async fn liked(db: &DatabaseConnection, account_id: i64, code: &str) -> Result<bool, Error> {
        let outfit = outfits::Model::find_by_code(db, code).await?;
        Ok(queries::outfit_likes::liked(db, account_id, outfit.id).await?)
    }
}
