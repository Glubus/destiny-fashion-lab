//! Bungie.net accounts that signed in to the site.

use loco_rs::prelude::*;
use sea_orm::sea_query::OnConflict;

pub use super::_entities::accounts::{ActiveModel, Column, Entity, Model};
use crate::bungie::{DestinyMembership, Memberships};
pub type Accounts = Entity;

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = sea_orm::ActiveValue::Set(chrono::Utc::now().into());
            Ok(this)
        } else {
            Ok(self)
        }
    }
}

impl Model {
    /// The account of Bungie.net user `bungie_id`, created at the first
    /// sign-in. The name and the Destiny membership are refreshed at every
    /// one: they change on the Bungie side.
    ///
    /// # Errors
    /// Database errors.
    pub async fn sign_in(
        db: &DatabaseConnection,
        bungie_id: &str,
        memberships: &Memberships,
    ) -> ModelResult<Self> {
        let destiny = memberships.destiny.as_ref();
        let row = ActiveModel {
            bungie_id: ActiveValue::Set(bungie_id.to_owned()),
            display_name: ActiveValue::Set(memberships.display_name.clone()),
            destiny_membership_type: ActiveValue::Set(
                destiny.map(|m: &DestinyMembership| i64::from(m.membership_type)),
            ),
            destiny_membership_id: ActiveValue::Set(destiny.map(|m| m.membership_id.clone())),
            updated_at: ActiveValue::Set(chrono::Utc::now().into()),
            ..Default::default()
        };
        let upsert = OnConflict::column(Column::BungieId)
            .update_columns([
                Column::DisplayName,
                Column::DestinyMembershipType,
                Column::DestinyMembershipId,
                Column::UpdatedAt,
            ])
            .to_owned();
        Ok(Entity::insert(row)
            .on_conflict(upsert)
            .exec_with_returning(db)
            .await?)
    }

    /// # Errors
    /// `ModelError::EntityNotFound` when there is no such account.
    pub async fn find_by_id(db: &DatabaseConnection, id: i64) -> ModelResult<Self> {
        Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    /// The Destiny 2 membership to read the profile of: platform type and id.
    #[must_use]
    pub fn destiny_membership(&self) -> Option<(i32, &str)> {
        let kind = i32::try_from(self.destiny_membership_type?).ok()?;
        Some((kind, self.destiny_membership_id.as_deref()?))
    }
}
