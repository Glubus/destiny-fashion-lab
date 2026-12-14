//! The `accounts` table: Bungie.net accounts that signed in.

use entities::accounts::{ActiveModel, Column, Entity, Model};
use sea_orm::{
    ActiveValue::Set, ColumnTrait as _, ConnectionTrait, DbErr, EntityTrait as _, QueryFilter as _,
    QuerySelect as _, prelude::DateTimeWithTimeZone, sea_query::OnConflict,
};

/// The account of Bungie.net user `bungie_id`, created if there is none;
/// otherwise its name, Destiny membership and `updated_at` are overwritten.
///
/// # Errors
/// Database errors.
pub async fn upsert(
    db: &impl ConnectionTrait,
    bungie_id: &str,
    display_name: &str,
    destiny_membership_type: Option<i64>,
    destiny_membership_id: Option<&str>,
    now: DateTimeWithTimeZone,
) -> Result<Model, DbErr> {
    let row = ActiveModel {
        bungie_id: Set(bungie_id.to_owned()),
        display_name: Set(display_name.to_owned()),
        destiny_membership_type: Set(destiny_membership_type),
        destiny_membership_id: Set(destiny_membership_id.map(str::to_owned)),
        updated_at: Set(now),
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
    Entity::insert(row)
        .on_conflict(upsert)
        .exec_with_returning(db)
        .await
}

/// The account with this id, if there is one.
///
/// # Errors
/// Database errors.
pub async fn find(db: &impl ConnectionTrait, id: i64) -> Result<Option<Model>, DbErr> {
    Entity::find_by_id(id).one(db).await
}

/// The `(account id, display name)` of the accounts with these ids, for
/// the outfits' author lines; unknown ids are absent.
///
/// # Errors
/// Database errors.
pub async fn authors(db: &impl ConnectionTrait, ids: &[i64]) -> Result<Vec<(i64, String)>, DbErr> {
    Entity::find()
        .select_only()
        .column(Column::Id)
        .column(Column::DisplayName)
        .filter(Column::Id.is_in(ids.iter().copied()))
        .into_tuple()
        .all(db)
        .await
}
