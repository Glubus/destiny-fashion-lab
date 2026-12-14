//! The calls only the browser makes: they come from a click, never from a
//! render.

use super::Lines;
use crate::{
    outfit::{Label, Payload},
    text::{Action, explain},
};
use dfl_types::{error::ErrorCode, outfit::NewOutfit, wear::Event};
use futures_util::StreamExt as _;
use server_fns::FnError;

/// The address bar's origin, without a trailing slash.
pub fn origin() -> String {
    web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default()
}

/// An item's display data and what the viewer needs to load it.
///
/// # Errors
/// What [`server_fns::item`] fails with, or `Decode` for an asset the viewer
/// does not know.
pub async fn item(hash: u32) -> Result<(Label, viewer::CatalogItem), FnError> {
    let found = server_fns::item(hash).await?;
    let asset = serde_json::from_value(found.asset.clone())
        .map_err(|error| FnError::Decode(error.to_string()))?;
    let item = viewer::CatalogItem {
        hash,
        asset,
        dye_slots: found.dye_channels(),
    };
    Ok((found.label(), item))
}

/// Saves the outfit and returns its share code. `image` is the base64 WebP
/// preview; if the server refuses it the outfit is saved without.
///
/// # Errors
/// What [`server_fns::save_outfit`] fails with: [`crate::text::field_errors`]
/// reads the fields a refusal names.
pub async fn save(
    name: &str,
    payload: &Payload,
    listed: bool,
    image: Option<&str>,
) -> Result<String, FnError> {
    let outfit = |image: Option<&str>| NewOutfit {
        name: name.to_owned(),
        payload: payload.clone(),
        listed,
        image: image.map(str::to_owned),
    };
    match server_fns::save_outfit(outfit(image)).await {
        Err(error)
            if image.is_some()
                && error.code() == Some(ErrorCode::InvalidOutfit)
                && crate::text::field_errors(&error)
                    .iter()
                    .any(|(field, _)| field == "image") =>
        {
            server_fns::save_outfit(outfit(None)).await
        }
        result => result,
    }
    .map(|created| created.code)
}

/// Puts the ornaments and shaders of `payload` on the gear a character of
/// the signed-in account wears now, handing each line the server sends to
/// `on_event` as it comes: the plan, each change, the end. `code` is the
/// shared outfit it comes from, which counts the wear.
///
/// # Errors
/// A message for the user: signed out, unknown character, an outfit of
/// another class, Bungie down, the answer cut short. Bungie refusing a
/// change, or the whole run, is in the events, not an error.
pub async fn wear_outfit(
    id: &str,
    payload: &Payload,
    code: Option<&str>,
    mut on_event: impl FnMut(Event),
) -> Result<(), String> {
    let cut = || explain(&FnError::Cut, Action::Wear);
    let answer = server_fns::wear(id.to_owned(), payload.clone(), code.map(str::to_owned))
        .await
        .map_err(|error| explain(&error, Action::Wear))?;
    let mut chunks = std::pin::pin!(answer.into_inner());
    let mut lines = Lines::default();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| cut())?;
        for event in lines.feed(&chunk).map_err(|_| cut())? {
            on_event(event);
        }
    }
    Ok(())
}
