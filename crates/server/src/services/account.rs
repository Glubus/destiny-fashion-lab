//! The signed-in user: who they are, what their characters wear and what
//! the account owns.

use ::cookie::Cookie;
use dfl_types::{
    account::{Imported, Me},
    loadouts::Overview as LoadoutsOverview,
    owned::Inventory,
};
use futures_util::future::try_join;
use loco_rs::app::AppContext;

use super::{Caller, session};
use crate::{
    api_error::ApiError,
    cookies::expired_session_cookie,
    dtos::me::{character, imported, inventory, overview, unavailable},
    limiter,
    settings::Settings,
};
use accounts::ModelExt as _;
use accounts::sessions::{self, ModelExt as _};
use wardrobe::{character_outfit::CharacterOutfit, loadouts_overview::Overview, owned::Owned};

/// Who is asking. Signed out and not configured are states, not errors. A
/// session that is not valid any more comes with the cookie that clears it.
pub async fn me(
    ctx: &AppContext,
    caller: &Caller,
) -> Result<(Me, Option<Cookie<'static>>), ApiError> {
    let settings: Settings = ctx.config.settings()?;
    let Some(client) = bungie::Client::new(&settings.bungie) else {
        return Ok((unavailable(), None));
    };
    let Some(token) = caller.session() else {
        return Ok((Me::signed_out(), None));
    };
    let Some(signed) = sessions::Model::authenticate(&ctx.db, &client, token).await? else {
        return Ok((
            Me::signed_out(),
            Some(expired_session_cookie(settings.secure_cookies)),
        ));
    };
    limiter::of(ctx)
        .hit(signed.account.id)
        .map_err(session::refused)?;
    let characters = match signed.account.destiny_membership() {
        None => Some(Vec::new()),
        Some(membership) => match client
            .profile(&signed.access_token, membership, "200")
            .await
        {
            Ok(profile) => Some(
                profile
                    .characters()
                    .into_iter()
                    .filter_map(character)
                    .collect(),
            ),
            Err(err) => {
                tracing::warn!(%err, "reading the characters of a signed-in account");
                None
            }
        },
    };
    Ok((
        Me {
            available: true,
            signed_in: true,
            display_name: Some(signed.account.display_name),
            characters,
        },
        None,
    ))
}

/// The gear a character wears now, as an outfit of this site.
pub async fn character_outfit(
    ctx: &AppContext,
    caller: &Caller,
    character_id: &str,
) -> Result<Imported, ApiError> {
    let (client, signed) = session::limited(ctx, caller).await?;
    let membership = signed
        .account
        .destiny_membership()
        .ok_or_else(ApiError::not_found)?;
    let profile = client
        .profile(&signed.access_token, membership, "200,205,305")
        .await?;
    let character = profile
        .character(character_id)
        .ok_or_else(ApiError::not_found)?;
    let class = character.class().ok_or_else(ApiError::not_found)?;
    let outfit = CharacterOutfit::build(&ctx.db, &profile, character, class).await?;
    imported(outfit)
}

/// Every character with what it wears now and its in-game loadouts, each
/// as an outfit of this site. When Bungie withholds what the loadouts are
/// made of, the status says so and the characters still come with what they
/// wear.
pub async fn loadouts(ctx: &AppContext, caller: &Caller) -> Result<LoadoutsOverview, ApiError> {
    let (client, signed) = session::limited(ctx, caller).await?;
    let Some(membership) = signed.account.destiny_membership() else {
        return overview(Overview {
            withheld: None,
            characters: Vec::new(),
        });
    };
    // Apart: the sockets (305) next to the vault and the inventories make
    // a huge answer.
    let token = &signed.access_token;
    let (worn, stored) = try_join(
        client.profile(token, membership, "200,205,305"),
        client.profile(token, membership, "102,200,201,205,206"),
    )
    .await?;
    overview(Overview::build(&ctx.db, &worn, &stored).await?)
}

/// The catalog items the account can use, widened to every item with the
/// same look. The status says when Bungie withholds the inventories or does
/// not answer. `refresh` skips the five-minute cache.
pub async fn owned(
    ctx: &AppContext,
    caller: &Caller,
    refresh: bool,
) -> Result<Inventory, ApiError> {
    let (client, signed) = session::limited(ctx, caller).await?;
    let owned = Owned::of_account(
        ctx,
        &client,
        &signed.access_token,
        signed.account.id,
        signed.account.destiny_membership(),
        refresh,
    )
    .await?;
    Ok(inventory(owned.as_ref()))
}
