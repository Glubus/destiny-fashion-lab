//! Putting an outfit on a character in game.

use std::time::Duration;

use axum::http::StatusCode;
use bungie::LoadoutIdentifiers;
use dfl_types::{
    error::ErrorCode,
    wear::{Event, Status as WearStatus},
};
use futures_util::stream::BoxStream;
use loco_rs::app::AppContext;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use wear::{Outcome, Wear};

use super::{Caller, session};
use crate::{
    api_error::ApiError,
    dtos::me::{WearRequest, part_event, plan_slot, wear_status},
    limiter,
    settings::Settings,
};
use accounts::ModelExt as _;
use wardrobe::outfit_wear_counts::{self, ModelExt as _};

/// Starts putting the ornaments and shaders of `request` on the gear
/// `character_id` wears now. Once Bungie could be read, the run is told as
/// it goes: the plan (what goes in each slot, what is already settled and
/// why), each change as Bungie answers it, and the end, whose status says
/// when Bungie refused wholesale. What is known before is an error.
///
/// With `loadout` (the slot, from 0), the run is on that in-game loadout:
/// the slot is equipped first, so that the gear it holds is the gear that
/// changes, and what the character wears at the end is saved back into the
/// slot under its own name, icon and color.
pub async fn start(
    ctx: &AppContext,
    caller: &Caller,
    character_id: String,
    request: WearRequest,
    loadout: Option<usize>,
) -> Result<UnboundedReceiver<Event>, ApiError> {
    let settings: Settings = ctx.config.settings()?;
    let (client, signed) = session::limited(ctx, caller).await?;
    let account_id = signed.account.id;
    let (membership_type, membership_id) = signed
        .account
        .destiny_membership()
        .ok_or_else(ApiError::not_found)?;
    let membership_id = membership_id.to_owned();
    // One run per account: held until the spawned run ends, whatever the
    // visitor does meanwhile.
    let run = limiter::of(ctx)
        .begin_apply(account_id)
        .map_err(session::refused)?;
    let mut saving = None;
    if let Some(index) = loadout {
        let equipped = equip(
            &client,
            &signed.access_token,
            (membership_type, &membership_id),
            &character_id,
            index,
            Duration::from_millis(settings.wear_pacing.pause_ms),
        )
        .await?;
        match equipped {
            Equipped::Done(identifiers) => saving = Some((index, identifiers)),
            Equipped::Refused(status) => {
                // The run is over before it began: the end says why.
                let (events, received) = unbounded_channel();
                let _ = events.send(Event::End { status });
                return Ok(received);
            }
        }
    }
    let wear = Wear::plan(
        &ctx.db,
        &client,
        &signed.access_token,
        (membership_type, &membership_id),
        &character_id,
        &request.payload,
    )
    .await?;
    let (events, received) = unbounded_channel();
    let _ = events.send(Event::Plan {
        slots: wear.preview().into_iter().map(plan_slot).collect(),
    });
    // The changes go on if the visitor leaves: they are the visitor's.
    let access_token = signed.access_token;
    let db = ctx.db.clone();
    tokio::spawn(async move {
        let mut applied = false;
        let status = wear
            .carry_out(
                &client,
                &access_token,
                (membership_type, &membership_id),
                &character_id,
                settings.wear_pacing,
                |target, part, outcome| {
                    applied |= outcome == Outcome::Applied;
                    let _ = events.send(part_event(target, part, outcome));
                },
            )
            .await;
        // A wear of the shared outfit, once per account, and only when the
        // run changed something.
        if applied
            && let Some(code) = &request.code
            && let Err(error) = outfit_wear_counts::Model::record(&db, account_id, code).await
        {
            tracing::warn!(%error, code, "counting a wear");
        }
        let mut status = wear_status(status);
        // What was dressed goes back into the slot. A run that changed
        // nothing leaves the slot as it is.
        if let Some((index, identifiers)) = saving
            && status == WearStatus::Done
            && applied
        {
            tokio::time::sleep(Duration::from_millis(settings.wear_pacing.pause_ms)).await;
            if let Err(error) = client
                .snapshot_loadout(
                    &access_token,
                    (membership_type, &membership_id),
                    &character_id,
                    index,
                    identifiers,
                )
                .await
            {
                tracing::warn!(%error, index, "saving a loadout slot");
                status = WearStatus::LoadoutNotSaved;
            }
        }
        // Free the account before the visitor can read the end.
        drop(run);
        let _ = events.send(Event::End { status });
    });
    Ok(received)
}

/// How equipping an in-game loadout went.
enum Equipped {
    /// The slot is on the character; its name, icon and color.
    Done(LoadoutIdentifiers),
    /// Bungie does not let the site do it now.
    Refused(WearStatus),
}

/// Puts the in-game loadout slot `index` on the character, so that the gear
/// the run changes is the gear of the loadout.
async fn equip(
    client: &bungie::Client,
    access_token: &str,
    membership: (i32, &str),
    character_id: &str,
    index: usize,
    pause: Duration,
) -> Result<Equipped, ApiError> {
    let profile = client.profile(access_token, membership, "200,206").await?;
    profile
        .character(character_id)
        .ok_or_else(ApiError::not_found)?;
    let loadout = profile
        .loadout(character_id, index)
        .map_err(|_| {
            ApiError::custom(
                StatusCode::BAD_GATEWAY,
                ErrorCode::BungieUnavailable,
                "Bungie does not say what your in-game loadouts are",
            )
        })?
        .filter(|loadout| loadout.is_saved())
        .ok_or_else(|| ApiError::bad_request("that in-game loadout slot is empty"))?;
    let identifiers = LoadoutIdentifiers::from(loadout);
    let mut waited = false;
    loop {
        match client
            .equip_loadout(access_token, membership, character_id, index)
            .await
        {
            Ok(()) => break,
            Err(err) if err.is_missing_scope() => {
                return Ok(Equipped::Refused(WearStatus::NeedsMoveEquipScope));
            }
            // DestinyCharacterNotInTower, DestinyCannotPerformActionAtThisLocation,
            // DestinyAccountMustBeOffline, DestinyCharacterLoggedInNotAllowed
            Err(err) if matches!(err.code(), Some(1634 | 1671 | 1654 | 1681)) => {
                return Ok(Equipped::Refused(WearStatus::CharacterBusy));
            }
            Err(err) if !waited && err.throttled().is_some() => {
                waited = true;
                tokio::time::sleep(err.throttled().unwrap_or_default().max(pause)).await;
            }
            Err(err) => return Err(err.into()),
        }
    }
    // Bungie reads the gear back a moment later.
    tokio::time::sleep(pause).await;
    Ok(Equipped::Done(identifiers))
}

/// The events of a run, as they come, until its end. Past its end it stays
/// ended: a body may be polled once more.
pub fn events(received: UnboundedReceiver<Event>) -> BoxStream<'static, Event> {
    use futures_util::StreamExt as _;

    futures_util::stream::unfold(received, |mut received| async move {
        let event = received.recv().await?;
        Some((event, received))
    })
    .fuse()
    .boxed()
}
