//! The portraits kept in the browser (Cache API) between visits. Every
//! failure (private browsing, quota) only costs the render.

use crate::pages::thumbnails::cache::stale_entries;
use js_sys::Array;
use leptos::{prelude::*, task::spawn_local, wasm_bindgen::JsCast};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, Cache, Request, Response};

const CACHE_NAME: &str = "dfl-loadout-renders";

/// Pictures kept, oldest dropped first (about 30 KB each).
const MAX_ENTRIES: usize = 240;

/// Where a picture lives in the cache: no request is ever made to it.
fn address(key: &str) -> String {
    format!("/loadout-render/{key}")
}

async fn open() -> Option<Cache> {
    let caches = window().caches().ok()?;
    JsFuture::from(caches.open(CACHE_NAME))
        .await
        .ok()?
        .dyn_into()
        .ok()
}

/// A blob address for the picture under `key`, if kept.
pub async fn get(key: &str) -> Option<String> {
    let cache = open().await?;
    let found = JsFuture::from(cache.match_with_str(&address(key)))
        .await
        .ok()?;
    let response: Response = found.dyn_into().ok()?;
    let blob: Blob = JsFuture::from(response.blob().ok()?)
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    web_sys::Url::create_object_url_with_blob(&blob).ok()
}

/// Keeps `blob` under `key`, in the background.
pub fn put(key: &str, blob: &Blob) {
    let (address, blob) = (address(key), blob.clone());
    spawn_local(async move {
        let Some(cache) = open().await else {
            return;
        };
        let Ok(response) = Response::new_with_opt_blob(Some(&blob)) else {
            return;
        };
        if JsFuture::from(cache.put_with_str(&address, &response))
            .await
            .is_ok()
        {
            prune(&cache).await;
        }
    });
}

/// Deletes what an older render version left and what is past the
/// limit.
async fn prune(cache: &Cache) {
    let Ok(keys) = JsFuture::from(cache.keys()).await else {
        return;
    };
    let urls: Vec<String> = Array::from(&keys)
        .iter()
        .filter_map(|request| request.dyn_into::<Request>().ok())
        .map(|request| request.url())
        .collect();
    for url in stale_entries(&urls, MAX_ENTRIES) {
        let _ = JsFuture::from(cache.delete_with_str(url)).await;
    }
}
