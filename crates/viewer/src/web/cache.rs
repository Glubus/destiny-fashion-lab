//! Persistent copy of CDN files in the browser's Cache API, so items seen
//! once load without the network on later visits. Every failure (private
//! browsing, insecure origin, quota) leaves the network as the source.

use js_sys::Uint8Array;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Cache, Response};

/// Bump to drop every cached file.
const CACHE_NAME: &str = "dfl-cdn-v1";

async fn open() -> Option<Cache> {
    let caches = web_sys::window()?.caches().ok()?;
    JsFuture::from(caches.open(CACHE_NAME))
        .await
        .ok()?
        .dyn_into()
        .ok()
}

/// The cached body of `url`, if any.
pub async fn get(url: &str) -> Option<Vec<u8>> {
    let cache = open().await?;
    let found = JsFuture::from(cache.match_with_str(url)).await.ok()?;
    let response: Response = found.dyn_into().ok()?;
    let buffer = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
    Some(Uint8Array::new(&buffer).to_vec())
}

/// Stores `bytes` as the body of `url`, in the background: the caller does
/// not wait for the write.
pub fn put(url: &str, bytes: &[u8]) {
    let body = Uint8Array::from(bytes);
    let url = url.to_owned();
    wasm_bindgen_futures::spawn_local(async move {
        let Some(cache) = open().await else {
            return;
        };
        let Ok(response) = Response::new_with_opt_buffer_source(Some(&body)) else {
            return;
        };
        // A full quota only costs the next visit a download.
        let _ = JsFuture::from(cache.put_with_str(&url, &response)).await;
    });
}
