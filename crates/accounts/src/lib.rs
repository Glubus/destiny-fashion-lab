//! Bungie.net accounts that signed in to the site, and their browser
//! sessions ([`sessions`]).

mod error;
mod key;
pub mod sessions;

pub use error::Error;
pub use key::{TokenKey, TokenKeyError};

use sea_orm::DatabaseConnection;

use bungie::{DestinyMembership, Memberships};
pub use entities::accounts::{ActiveModel, Column, Entity, Model};
pub type Accounts = Entity;

/// What the accounts table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// The account of Bungie.net user `bungie_id`, created at the first
    /// sign-in. The name and the Destiny membership are refreshed at every
    /// one: they change on the Bungie side.
    ///
    /// # Errors
    /// Database errors.
    async fn sign_in(
        db: &DatabaseConnection,
        bungie_id: &str,
        memberships: &Memberships,
    ) -> Result<Self, Error>;

    /// # Errors
    /// [`Error::NotFound`] when there is no such account.
    async fn find_by_id(db: &DatabaseConnection, id: i64) -> Result<Self, Error>;

    /// The Destiny 2 membership to read the profile of: platform type and id.
    #[must_use]
    fn destiny_membership(&self) -> Option<(i32, &str)>;
}

impl ModelExt for Model {
    async fn sign_in(
        db: &DatabaseConnection,
        bungie_id: &str,
        memberships: &Memberships,
    ) -> Result<Self, Error> {
        let destiny = memberships.destiny.as_ref();
        Ok(queries::accounts::upsert(
            db,
            bungie_id,
            &memberships.display_name,
            destiny.map(|m: &DestinyMembership| i64::from(m.membership_type)),
            destiny.map(|m| m.membership_id.as_str()),
            chrono::Utc::now().into(),
        )
        .await?)
    }

    async fn find_by_id(db: &DatabaseConnection, id: i64) -> Result<Self, Error> {
        queries::accounts::find(db, id)
            .await?
            .ok_or(Error::NotFound)
    }

    fn destiny_membership(&self) -> Option<(i32, &str)> {
        let kind = i32::try_from(self.destiny_membership_type?).ok()?;
        Some((kind, self.destiny_membership_id.as_deref()?))
    }
}
