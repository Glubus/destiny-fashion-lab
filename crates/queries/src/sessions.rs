//! The `sessions` table: browser sessions of signed-in accounts, keyed by
//! the hash of the cookie token.

use entities::sessions::{ActiveModel, Column, Entity, Model};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue::Set, ColumnTrait as _, ConnectionTrait, DbErr,
    EntityTrait as _, QueryFilter as _, prelude::DateTimeWithTimeZone,
};

/// A session to store; the tokens are already sealed.
#[derive(Debug, Clone)]
pub struct New {
    pub token_hash: String,
    pub account_id: i64,
    pub access_token: String,
    pub access_expires_at: DateTimeWithTimeZone,
    pub refresh_token: String,
    pub refresh_expires_at: DateTimeWithTimeZone,
}

/// Deletes the sessions whose refresh token expired before `now`; returns
/// how many.
///
/// # Errors
/// Database errors.
pub async fn delete_expired(
    db: &impl ConnectionTrait,
    now: DateTimeWithTimeZone,
) -> Result<u64, DbErr> {
    let done = Entity::delete_many()
        .filter(Column::RefreshExpiresAt.lt(now))
        .exec(db)
        .await?;
    Ok(done.rows_affected)
}

/// Stores a new session.
///
/// # Errors
/// Database errors, notably a duplicate `token_hash`.
pub async fn insert(db: &impl ConnectionTrait, session: New) -> Result<Model, DbErr> {
    ActiveModel {
        token_hash: Set(session.token_hash),
        account_id: Set(session.account_id),
        access_token: Set(session.access_token),
        access_expires_at: Set(session.access_expires_at),
        refresh_token: Set(session.refresh_token),
        refresh_expires_at: Set(session.refresh_expires_at),
        ..Default::default()
    }
    .insert(db)
    .await
}

/// The session with this token hash, if there is one.
///
/// # Errors
/// Database errors.
pub async fn find_by_token_hash(
    db: &impl ConnectionTrait,
    token_hash: &str,
) -> Result<Option<Model>, DbErr> {
    Entity::find()
        .filter(Column::TokenHash.eq(token_hash))
        .one(db)
        .await
}

/// The session with this id, if there is one.
///
/// # Errors
/// Database errors.
pub async fn find(db: &impl ConnectionTrait, id: i64) -> Result<Option<Model>, DbErr> {
    Entity::find_by_id(id).one(db).await
}

/// Deletes the session with this token hash, if there is one.
///
/// # Errors
/// Database errors.
pub async fn delete_by_token_hash(
    db: &impl ConnectionTrait,
    token_hash: &str,
) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::TokenHash.eq(token_hash))
        .exec(db)
        .await?;
    Ok(())
}

/// Deletes the session with this id, if there is one.
///
/// # Errors
/// Database errors.
pub async fn delete(db: &impl ConnectionTrait, id: i64) -> Result<(), DbErr> {
    Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

/// Replaces the tokens (and their expiries) of session `id`; returns it
/// updated.
///
/// # Errors
/// Database errors, notably [`DbErr::RecordNotUpdated`] when it is gone.
pub async fn update_tokens(
    db: &impl ConnectionTrait,
    id: i64,
    access_token: String,
    access_expires_at: DateTimeWithTimeZone,
    refresh_token: String,
    refresh_expires_at: DateTimeWithTimeZone,
) -> Result<Model, DbErr> {
    ActiveModel {
        id: sea_orm::ActiveValue::Unchanged(id),
        access_token: Set(access_token),
        access_expires_at: Set(access_expires_at),
        refresh_token: Set(refresh_token),
        refresh_expires_at: Set(refresh_expires_at),
        ..Default::default()
    }
    .update(db)
    .await
}
