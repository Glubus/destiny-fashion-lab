//! Putting an outfit on a character in game.

use dfl_types::wear::Event;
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
pub async fn start(
    ctx: &AppContext,
    caller: &Caller,
    character_id: String,
    request: WearRequest,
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
        // Free the account before the visitor can read the end.
        drop(run);
        let _ = events.send(Event::End {
            status: wear_status(status),
        });
    });
    Ok(received)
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
