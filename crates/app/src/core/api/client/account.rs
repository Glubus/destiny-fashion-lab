use super::{get_json, me_json, url};
use crate::core::outfit::Payload;
use serde_json::json;

/// Who is signed in, and whether signing in is offered.
///
/// # Errors
/// Network or HTTP failure, unexpected body.
pub async fn me() -> Result<crate::core::account::Me, String> {
    get_json("/api/me").await
}

/// The outfit a character of the signed-in account wears.
///
/// # Errors
/// A message for the user: signed out, unknown character, Bungie down.
pub async fn character_outfit(id: &str) -> Result<crate::core::account::Imported, String> {
    me_json(&format!("/api/me/characters/{id}/outfit")).await
}

/// Every character of the signed-in account with what it wears and its
/// in-game loadouts.
///
/// # Errors
/// A message for the user: signed out, Bungie down. Bungie withholding
/// the loadouts is not an error: the answer says so.
pub async fn loadouts_overview() -> Result<crate::core::loadouts::Overview, String> {
    me_json("/api/me/loadouts").await
}

/// Loadout number `index` of a character, as an import.
///
/// # Errors
/// A message for the user: signed out, Bungie down, the loadout gone.
pub async fn read_loadout(
    id: &str,
    index: usize,
) -> Result<crate::core::account::Imported, String> {
    let found = loadouts_overview().await?;
    if found.status != crate::core::loadouts::LoadoutsStatus::Ready {
        return Err(found.status.explanation().to_owned());
    }
    found
        .characters
        .into_iter()
        .find(|owner| owner.character.id == id)
        .and_then(|owner| {
            owner
                .loadouts
                .into_iter()
                .find(|loadout| loadout.index == index)
        })
        .map(|loadout| crate::core::account::Imported {
            payload: loadout.payload,
            skipped: loadout.skipped,
        })
        .ok_or_else(|| "This loadout is not saved in the game any more.".to_owned())
}

/// Ends the session.
///
/// # Errors
/// Network or HTTP failure.
pub async fn sign_out() -> Result<(), String> {
    reqwest::Client::new()
        .post(url("/auth/logout"))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// What the signed-in account owns. An old server without the route
/// answers 404, which reads like a signed-out visitor: no marks.
///
/// # Errors
/// Network or HTTP failure (401 signed out, 404 no such route),
/// unexpected body.
pub async fn owned() -> Result<crate::core::owned::Inventory, String> {
    get_json("/api/me/owned").await
}

/// Puts the ornaments and shaders of `payload` on the gear a character
/// of the signed-in account wears now, handing each line the server
/// sends to `on_event` as it comes: the plan, each change, the end.
/// `code` is the shared outfit it comes from, which counts the wear.
///
/// # Errors
/// A message for the user: signed out, unknown character, an outfit of
/// another class, Bungie down, the answer cut short. Bungie refusing a
/// change, or the whole run, is in the events, not an error.
pub async fn wear_outfit(
    id: &str,
    payload: &Payload,
    code: Option<&str>,
    mut on_event: impl FnMut(crate::core::wear::Event),
) -> Result<(), String> {
    use futures_util::StreamExt;

    const CUT: &str = "The answer was cut short: look in game for what changed.";
    let body = json!({ "payload": payload, "code": code }).to_string();
    let response = reqwest::Client::new()
        .post(url(&format!("/api/me/characters/{id}/apply")))
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|_| "The server did not answer, try again.".to_owned())?;
    let status = response.status();
    if status.is_success() {
        let mut chunks = response.bytes_stream();
        let mut buffer = Vec::new();
        while let Some(chunk) = chunks.next().await {
            buffer.extend_from_slice(&chunk.map_err(|_| CUT.to_owned())?);
            while let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = buffer.drain(..=end).collect();
                on_event(serde_json::from_slice(&line).map_err(|_| CUT.to_owned())?);
            }
        }
        return Ok(());
    }
    Err(match status.as_u16() {
        400 => "This outfit is for another class than this character.".to_owned(),
        401 => "Your Bungie session has ended: sign in again.".to_owned(),
        404 => "This character was not found.".to_owned(),
        502 => "Bungie did not answer, try again in a moment.".to_owned(),
        code => format!("Wearing the outfit failed (error {code})."),
    })
}
