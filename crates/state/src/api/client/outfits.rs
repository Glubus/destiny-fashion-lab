use super::{get_json, post, url};
use crate::api::{SaveError, query};
use crate::{
    api::encode_component,
    outfit::{Payload, SharedOutfit},
};
use dfl_types::{
    gallery::{GalleryPage, GalleryQuery},
    my_outfits::MyOutfitsPage,
};

pub async fn outfit(code: &str) -> Option<SharedOutfit> {
    get_json(&format!("/api/outfits/{code}")).await.ok()
}

pub async fn gallery(query: &GalleryQuery) -> Option<GalleryPage> {
    get_json(&format!("/api/outfits?{}", query::gallery(query)))
        .await
        .ok()
}

/// The share codes of every outfit the signed-in account saved.
///
/// # Errors
/// Network or HTTP failure (401 signed out), unexpected body.
pub async fn saved_codes() -> Result<Vec<String>, String> {
    get_json("/api/me/saved-codes").await
}

/// One page of the outfits the signed-in account saved, newest first.
///
/// # Errors
/// A message for the user: signed out, network failure.
pub async fn saved_page(page: u64) -> Result<GalleryPage, String> {
    let path = format!(
        "/api/me/saved?page={page}&page_size={}",
        GalleryQuery::PAGE_SIZE
    );
    let response = reqwest::get(url(&path)).await.map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
    }
    Err(match status.as_u16() {
        401 => "Sign in to see your saved outfits.".to_owned(),
        code => format!("Reading your saved outfits failed (error {code})."),
    })
}

/// One page of the outfits the signed-in account made, listed or not,
/// newest first.
///
/// # Errors
/// A message for the user: signed out, network failure.
pub async fn my_outfits_page(page: u64) -> Result<MyOutfitsPage, String> {
    let path = format!(
        "/api/me/outfits?page={page}&page_size={}",
        GalleryQuery::PAGE_SIZE
    );
    let response = reqwest::get(url(&path)).await.map_err(|e| e.to_string())?;
    let status = response.status();
    if status.is_success() {
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        return serde_json::from_slice(&bytes).map_err(|e| e.to_string());
    }
    Err(match status.as_u16() {
        401 => "Sign in to see your outfits.".to_owned(),
        code => format!("Reading your outfits failed (error {code})."),
    })
}

/// The share codes of every outfit the signed-in account made.
///
/// # Errors
/// Network or HTTP failure (401 signed out), unexpected body.
pub async fn my_outfit_codes() -> Result<Vec<String>, String> {
    get_json("/api/me/outfit-codes").await
}

/// Deletes the outfit `code`, which the signed-in account made.
///
/// # Errors
/// A message for the user.
pub async fn delete_outfit(code: &str) -> Result<(), String> {
    let status = reqwest::Client::new()
        .delete(url(&format!("/api/outfits/{}", encode_component(code))))
        .send()
        .await
        .map_err(|_| "The server did not answer, try again.".to_owned())?
        .status();
    match status.as_u16() {
        200..=299 => Ok(()),
        401 => Err("Your Bungie session has ended: sign in again.".to_owned()),
        403 => Err("Only the author can delete this outfit.".to_owned()),
        404 => Err("This outfit does not exist any more.".to_owned()),
        code => Err(format!("Deleting the outfit failed (error {code}).")),
    }
}

/// Saves (`saved`) or unsaves the outfit `code` for the signed-in account.
///
/// # Errors
/// A message for the user.
pub async fn set_saved(code: &str, saved: bool) -> Result<(), String> {
    let target = url(&format!("/api/me/saved/{}", encode_component(code)));
    let client = reqwest::Client::new();
    let request = if saved {
        client.put(target)
    } else {
        client.delete(target)
    };
    let status = request
        .send()
        .await
        .map_err(|_| "The server did not answer, try again.".to_owned())?
        .status();
    match status.as_u16() {
        200..=299 => Ok(()),
        401 => Err("Your Bungie session has ended: sign in again.".to_owned()),
        404 => Err("This outfit does not exist any more.".to_owned()),
        code => Err(format!("Saving the outfit failed (error {code}).")),
    }
}

/// Saves the outfit and returns its share code. `image` is the base64
/// WebP preview; if the server refuses it the outfit is saved without.
///
/// # Errors
/// [`SaveError::Invalid`] on a validation refusal, else
/// [`SaveError::Other`].
pub async fn save(
    name: &str,
    payload: &Payload,
    listed: bool,
    image: Option<&str>,
) -> Result<String, SaveError> {
    match post(name, payload, listed, image).await {
        Err(SaveError::Invalid(errors))
            if image.is_some() && errors.iter().any(|(field, _)| field == "image") =>
        {
            post(name, payload, listed, None).await
        }
        result => result,
    }
}
