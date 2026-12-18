use dfl_types::{account::Imported, loadouts::Overview, outfit::Payload};
use leptos::{
    prelude::server,
    server_fn::codec::{ByteStream, GetUrl, Json, Streaming},
};

use crate::FnError;

/// The outfit a character of the signed-in account wears.
///
/// # Errors
/// `Unauthorized`, `NotFound` for an unknown character, `BungieUnavailable`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn character_outfit(id: String) -> Result<Imported, FnError> {
    forward!(private character_outfit(id))
}

/// Every character of the signed-in account with what it wears and its
/// in-game loadouts. Bungie withholding the loadouts is in the answer.
///
/// # Errors
/// `Unauthorized`, `BungieUnavailable`.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn loadouts_overview() -> Result<Overview, FnError> {
    forward!(private loadouts_overview())
}

/// Puts the ornaments and shaders of `payload` on the gear a character of
/// the signed-in account wears now. The answer is a stream of lines, one
/// JSON [`Event`](dfl_types::wear::Event) each: the plan, each change, the
/// end. `code` is the shared outfit it comes from, which counts the wear.
/// With `loadout` (the slot, from 0) the gear is the one of that in-game
/// loadout, equipped first, and the result is saved back into the slot.
///
/// # Errors
/// Before the stream starts: `Unauthorized`, `NotFound`, `BadRequest` for an
/// outfit of another class or an empty loadout slot, `ApplyInProgress`, `BungieUnavailable`. After:
/// the stream ends with an error, which the browser reads as `Cut`.
#[server(prefix = "/rpc", input = Json, output = Streaming)]
pub async fn wear(
    id: String,
    payload: Payload,
    code: Option<String>,
    loadout: Option<usize>,
) -> Result<ByteStream<FnError>, FnError> {
    use futures_util::StreamExt as _;

    let (backend, who) = crate::backend::backend()?;
    let events = crate::backend::respond(backend.wear(&who, id, payload, code, loadout).await)?;
    crate::backend::no_store();
    Ok(ByteStream::new(events.map(|event| {
        event.and_then(|event| crate::backend::event_line(&event))
    })))
}
