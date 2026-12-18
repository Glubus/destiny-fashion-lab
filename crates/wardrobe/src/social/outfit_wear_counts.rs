//! Which accounts wore which shared outfit in game. An account wears an
//! outfit once as far as the outfit's `wears` counter goes, however often
//! it runs it.

use crate::Error;
pub use entities::outfit_wear_counts::{ActiveModel, Column, Entity, Model, Relation};
use loco_rs::prelude::*;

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
        Ok(queries::outfit_wear_counts::record(db, account_id, code).await?)
    }
}
