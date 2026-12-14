//! Calls to our API from the browser.

mod account;
mod catalog;
mod outfits;

pub use self::{
    account::{
        character_outfit, loadouts_overview, me, owned, read_loadout, sign_out, wear_outfit,
    },
    catalog::{OWNED_REFUSED, catalog, item},
    outfits::{
        delete_outfit, gallery, my_outfit_codes, my_outfits_page, outfit, save, saved_codes,
        saved_page, set_saved,
    },
};

use super::SaveError;
use crate::core::outfit::Payload;
use serde::de::DeserializeOwned;
use serde_json::json;

/// The address bar's origin, without a trailing slash.
pub fn origin() -> String {
    web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default()
}

fn url(path: &str) -> String {
    format!("{}{path}", origin())
}

async fn get(path: &str) -> Result<reqwest::Response, String> {
    reqwest::get(url(path))
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())
}

async fn get_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let bytes = get(path).await?.bytes().await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// An `/api/me` path, with the failures as messages.
async fn me_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = reqwest::get(url(path)).await.map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
    }
    Err(match status.as_u16() {
        401 => "Your Bungie session has ended: sign in again.".to_owned(),
        404 => "This character was not found.".to_owned(),
        502 => "Bungie did not answer, try again in a moment.".to_owned(),
        code => format!("Reading it from Bungie failed (error {code})."),
    })
}

async fn post(
    name: &str,
    payload: &Payload,
    listed: bool,
    image: Option<&str>,
) -> Result<String, SaveError> {
    let body =
        json!({ "name": name, "payload": payload, "listed": listed, "image": image }).to_string();
    let response = reqwest::Client::new()
        .post(url("/api/outfits"))
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|e| SaveError::Other(e.to_string()))?;
    let status = response.status();
    let bytes = response
        .bytes()
        .await
        .map_err(|e| SaveError::Other(e.to_string()))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if status.is_success() {
        return value["code"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| SaveError::Other("response without a code".to_owned()));
    }
    match status.as_u16() {
        401 => {
            return Err(SaveError::Other(
                "Sign in with Bungie to save outfits.".to_owned(),
            ));
        }
        429 => {
            return Err(SaveError::Other(
                "Too many saves, try again in a few moments.".to_owned(),
            ));
        }
        _ => {}
    }
    match value["errors"].as_object() {
        Some(errors) => Err(SaveError::Invalid(
            errors
                .iter()
                .map(|(field, message)| {
                    (
                        field.clone(),
                        message.as_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect(),
        )),
        // A refusal that is not about a field, such as the limit of
        // stored outfits, says why itself.
        None => Err(SaveError::Other(
            value["description"]
                .as_str()
                .map_or_else(|| format!("error {status}"), str::to_owned),
        )),
    }
}
