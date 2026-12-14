//! Browser sessions of signed-in Bungie accounts. The cookie holds a random
//! token; only its SHA-256 is stored, next to the account's Bungie tokens,
//! which never reach the browser. The Bungie tokens are encrypted at rest
//! (see [`seal`]) with the key of the `token_key` setting, installed once at
//! startup by [`install_key`].

mod seal;

use std::sync::OnceLock;

use bungie::{self, Tokens};
use chrono::{Duration, Utc};
use loco_rs::prelude::*;
use rand::Rng;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use self::seal::Sealer;
use super::accounts;
use crate::models::accounts::ModelExt as _;
use crate::settings::TokenKey;
pub use entities::sessions::{ActiveModel, Column, Entity, Model};
pub type Sessions = Entity;

/// Why a session could not be authenticated.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Bungie failed to renew the access token.
    #[error(transparent)]
    Bungie(#[from] bungie::Error),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

/// Entropy of the session cookie, in bytes.
const TOKEN_BYTES: usize = 32;
/// An access token this close to its end is renewed before use.
const ACCESS_MARGIN: Duration = Duration::seconds(30);
/// Names of the sealed columns, authenticated with their values.
const ACCESS_COLUMN: &str = "access_token";
const REFRESH_COLUMN: &str = "refresh_token";

/// Serializes token refreshes: Bungie may invalidate a refresh token once
/// it is used, so two requests must not spend the same one.
static REFRESH: Mutex<()> = Mutex::const_new(());

/// The cipher of the tokens at rest. One key per process: the first one
/// installed stays.
static SEALER: OnceLock<Sealer> = OnceLock::new();

/// Makes `key` the one the session tokens are sealed with. Called at
/// startup, before the first request.
pub fn install_key(key: &TokenKey) {
    SEALER.get_or_init(|| Sealer::new(key));
}

fn sealer() -> ModelResult<&'static Sealer> {
    SEALER
        .get()
        .ok_or_else(|| ModelError::Message("the session token key is not installed".to_owned()))
}

/// What is authenticated along with a sealed token: its column and the
/// session, so a value copied to another column or session does not open.
fn context(column: &str, token_hash: &str) -> String {
    format!("{column}|{token_hash}")
}

fn seal(column: &str, token_hash: &str, token: &str) -> ModelResult<String> {
    sealer()?
        .seal(&context(column, token_hash), token)
        .map_err(|_| ModelError::Message("sealing a session token failed".to_owned()))
}

/// `bytes` random bytes as lowercase hex.
#[must_use]
pub fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0_u8; bytes];
    rand::rng().fill(buffer.as_mut_slice());
    hex::encode(buffer)
}

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A valid session: whose it is, and a usable access token.
#[derive(Clone)]
pub struct SignedIn {
    pub account: accounts::Model,
    pub access_token: String,
}

/// Keeps the access token out of logs.
impl std::fmt::Debug for SignedIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignedIn")
            .field("account", &self.account)
            .field("access_token", &"<redacted>")
            .finish()
    }
}

/// What the sessions table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// Starts a session for `account_id` holding `tokens`; returns it with
    /// the token for the cookie. Sessions past their refresh expiry are
    /// dropped on the way.
    ///
    /// # Errors
    /// Database errors.
    async fn open(
        db: &DatabaseConnection,
        account_id: i64,
        tokens: &Tokens,
    ) -> ModelResult<(Self, String)>;

    /// Ends the session of cookie `token`, if there is one.
    ///
    /// # Errors
    /// Database errors.
    async fn close(db: &DatabaseConnection, token: &str) -> ModelResult<()>;

    /// The account of cookie `token`, with an access token good for at
    /// least a few seconds: an expired one is renewed first. `None` for an
    /// unknown or expired session; a refresh Bungie refuses ends it.
    ///
    /// # Errors
    /// Database errors, or [`Error::Bungie`] when Bungie cannot be reached
    /// to renew the token (the session stays).
    async fn authenticate(
        db: &DatabaseConnection,
        client: &bungie::Client,
        token: &str,
    ) -> Result<Option<SignedIn>, Error>;

    /// The Bungie access token of the session. `None` when the stored value
    /// does not decrypt (another key, or modified).
    #[must_use]
    fn access_token(&self) -> Option<String>;

    /// The Bungie refresh token of the session. `None` when the stored
    /// value does not decrypt (another key, or modified).
    #[must_use]
    fn refresh_token(&self) -> Option<String>;

    /// The account of cookie `token`, without talking to Bungie: enough to
    /// know who saves an outfit. `None` for an unknown or expired session.
    ///
    /// # Errors
    /// Database errors.
    async fn account_id(db: &DatabaseConnection, token: &str) -> ModelResult<Option<i64>>;
}

impl ModelExt for Model {
    async fn open(
        db: &DatabaseConnection,
        account_id: i64,
        tokens: &Tokens,
    ) -> ModelResult<(Self, String)> {
        let now = Utc::now();
        Entity::delete_many()
            .filter(Column::RefreshExpiresAt.lt(now))
            .exec(db)
            .await?;
        let token = random_token(TOKEN_BYTES);
        let token_hash = hash(&token);
        let session = ActiveModel {
            access_token: ActiveValue::Set(seal(ACCESS_COLUMN, &token_hash, &tokens.access_token)?),
            refresh_token: ActiveValue::Set(seal(
                REFRESH_COLUMN,
                &token_hash,
                &tokens.refresh_token,
            )?),
            token_hash: ActiveValue::Set(token_hash),
            account_id: ActiveValue::Set(account_id),
            access_expires_at: ActiveValue::Set(
                (now + Duration::seconds(tokens.expires_in)).into(),
            ),
            refresh_expires_at: ActiveValue::Set(
                (now + Duration::seconds(tokens.refresh_expires_in)).into(),
            ),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok((session, token))
    }

    async fn close(db: &DatabaseConnection, token: &str) -> ModelResult<()> {
        Entity::delete_many()
            .filter(Column::TokenHash.eq(hash(token)))
            .exec(db)
            .await?;
        Ok(())
    }

    async fn authenticate(
        db: &DatabaseConnection,
        client: &bungie::Client,
        token: &str,
    ) -> Result<Option<SignedIn>, Error> {
        let found = Entity::find()
            .filter(Column::TokenHash.eq(hash(token)))
            .one(db)
            .await?;
        let Some(mut session) = found else {
            return Ok(None);
        };
        if session.refresh_expires_at.to_utc() <= Utc::now() {
            end(&session, db).await?;
            return Ok(None);
        }
        if session.access_expires_at.to_utc() - ACCESS_MARGIN <= Utc::now() {
            match renewed(&session, db, client).await? {
                Some(renewed) => session = renewed,
                None => return Ok(None),
            }
        }
        let Some(access_token) = session.access_token() else {
            tracing::warn!("a session token does not decrypt, ending the session");
            end(&session, db).await?;
            return Ok(None);
        };
        let account = accounts::Model::find_by_id(db, session.account_id).await?;
        Ok(Some(SignedIn {
            account,
            access_token,
        }))
    }

    fn access_token(&self) -> Option<String> {
        sealer().ok()?.open(
            &context(ACCESS_COLUMN, &self.token_hash),
            &self.access_token,
        )
    }

    fn refresh_token(&self) -> Option<String> {
        sealer().ok()?.open(
            &context(REFRESH_COLUMN, &self.token_hash),
            &self.refresh_token,
        )
    }

    async fn account_id(db: &DatabaseConnection, token: &str) -> ModelResult<Option<i64>> {
        let found = Entity::find()
            .filter(Column::TokenHash.eq(hash(token)))
            .one(db)
            .await?;
        Ok(found
            .filter(|session| session.refresh_expires_at.to_utc() > Utc::now())
            .map(|session| session.account_id))
    }
}

async fn end(session: &Model, db: &DatabaseConnection) -> ModelResult<()> {
    Entity::delete_by_id(session.id).exec(db).await?;
    Ok(())
}

/// Trades the refresh token for new tokens, unless a concurrent request
/// just did. `None` when Bungie refuses: the session is over.
async fn renewed(
    session: &Model,
    db: &DatabaseConnection,
    client: &bungie::Client,
) -> Result<Option<Model>, Error> {
    let _turn = REFRESH.lock().await;
    let Some(current) = Entity::find_by_id(session.id).one(db).await? else {
        return Ok(None);
    };
    if current.access_expires_at.to_utc() - ACCESS_MARGIN > Utc::now() {
        return Ok(Some(current));
    }
    let Some(refresh_token) = current.refresh_token() else {
        tracing::warn!("a session token does not decrypt, ending the session");
        end(&current, db).await?;
        return Ok(None);
    };
    match client.refresh(&refresh_token).await {
        Ok(tokens) => {
            let now = Utc::now();
            let access = seal(ACCESS_COLUMN, &current.token_hash, &tokens.access_token)?;
            let refresh = seal(REFRESH_COLUMN, &current.token_hash, &tokens.refresh_token)?;
            let mut renewed: ActiveModel = current.into();
            renewed.access_token = ActiveValue::Set(access);
            renewed.access_expires_at =
                ActiveValue::Set((now + Duration::seconds(tokens.expires_in)).into());
            renewed.refresh_token = ActiveValue::Set(refresh);
            renewed.refresh_expires_at =
                ActiveValue::Set((now + Duration::seconds(tokens.refresh_expires_in)).into());
            Ok(Some(renewed.update(db).await?))
        }
        Err(err) if err.is_rejection() => {
            tracing::info!(%err, "Bungie refused a refresh token, ending the session");
            end(&current, db).await?;
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}
