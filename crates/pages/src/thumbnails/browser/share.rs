use super::pixels::{Frame, QUALITY, describe, paint, pixels};
use super::session::{SESSION, release_if_idle};
use crate::thumbnails::cache::cache_key;
use dfl_types::outfit::Payload;
use glubus_ui::ShareState;
use leptos::{prelude::*, task::spawn_local, wasm_bindgen::JsValue};
use state::text::{Action, explain, field_errors};
use wasm_bindgen_futures::JsFuture;

/// Size of the preview saved with a shared outfit, as the server wants it.
pub(super) const PREVIEW_SIZE: (u32, u32) = (1200, 630);

/// How long "Link copied" stays on the button, in milliseconds.
const COPIED_MS: u64 = 2_000;

/// How long a failure stays on the card, in milliseconds.
const FAILED_MS: u64 = 7_000;

/// How a press on a share button ended.
enum Outcome {
    /// The link is on the clipboard.
    Copied,
    /// The share sheet took it (or was dismissed).
    Shared,
    /// The page was left meanwhile: nothing more to do or to show.
    Left,
    Failed(String),
}

/// Shares `payload`'s loadout: saves it as an unlisted outfit unless this
/// browser did already, then hands its link to the share sheet or the
/// clipboard. `state` follows; a card that is gone is left alone.
pub fn share(name: String, payload: Payload, state: RwSignal<ShareState>) {
    if state.get_untracked() == ShareState::Working {
        return;
    }
    state.set(ShareState::Working);
    let epoch = SESSION.with_borrow(|session| session.epoch);
    spawn_local(async move {
        let (next, reset_after) = match run_share(&name, &payload, epoch).await {
            Outcome::Copied => (ShareState::Copied, COPIED_MS),
            Outcome::Shared => (ShareState::Idle, 0),
            Outcome::Left => return,
            Outcome::Failed(message) => (ShareState::Failed(message), FAILED_MS),
        };
        state.try_set(next.clone());
        if reset_after > 0 {
            set_timeout(
                move || {
                    state.try_update(|now| {
                        if *now == next {
                            *now = ShareState::Idle;
                        }
                    });
                },
                std::time::Duration::from_millis(reset_after),
            );
        }
    });
}

fn page_left(epoch: u64) -> bool {
    !SESSION.with_borrow(|session| session.current(epoch))
}

async fn run_share(name: &str, payload: &Payload, epoch: u64) -> Outcome {
    let key = cache_key(payload);
    let code = match shared_code(&key) {
        Some(code) => code,
        None => {
            // The preview is a nicety: an outfit whose models do not
            // load can still be shared.
            let image = preview(payload, epoch).await.ok().flatten();
            if page_left(epoch) {
                return Outcome::Left;
            }
            let name = if name.trim().is_empty() {
                "Loadout"
            } else {
                name
            };
            match state::api::save(name, payload, false, image.as_deref()).await {
                Ok(code) => {
                    remember_code(&key, &code);
                    code
                }
                Err(error) => {
                    let fields = field_errors(&error);
                    return Outcome::Failed(if fields.is_empty() {
                        explain(&error, Action::Save)
                    } else {
                        fields
                            .into_iter()
                            .map(|(field, message)| format!("{field}: {message}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    });
                }
            }
        }
    };
    if page_left(epoch) {
        return Outcome::Left;
    }
    deliver(&format!("{}/o/{code}", state::api::origin()), name).await
}

/// The share sheet when the browser has one, else the clipboard.
async fn deliver(link: &str, title: &str) -> Outcome {
    let navigator = window().navigator();
    if js_sys::Reflect::has(&navigator, &JsValue::from_str("share")).unwrap_or(false) {
        let data = web_sys::ShareData::new();
        data.set_title(title);
        data.set_url(link);
        match JsFuture::from(navigator.share_with_data(&data)).await {
            Ok(_) => return Outcome::Shared,
            // Dismissing the sheet rejects the promise: nothing to report.
            Err(error) if is_abort(&error) => return Outcome::Shared,
            // Else (a browser that wants a fresher press, say) copy.
            Err(_) => {}
        }
    }
    match JsFuture::from(navigator.clipboard().write_text(link)).await {
        Ok(_) => Outcome::Copied,
        Err(_) => Outcome::Failed(format!("Could not copy the link: {link}")),
    }
}

fn is_abort(error: &JsValue) -> bool {
    js_sys::Reflect::get(error, &JsValue::from_str("name"))
        .ok()
        .and_then(|name| name.as_string())
        .is_some_and(|name| name == "AbortError")
}

/// The preview of the loadout as the gallery frames it, a base64 WebP
/// as the save request wants it; `None` when the browser cannot encode
/// WebP. The scene goes back if no portrait is waiting for it.
async fn preview(payload: &Payload, epoch: u64) -> Result<Option<String>, String> {
    let drawn = pixels(payload, Frame::Gallery, epoch).await;
    release_if_idle();
    let canvas = paint(&drawn?, PREVIEW_SIZE)?;
    let url = canvas
        .to_data_url_with_type_and_encoder_options("image/webp", &JsValue::from_f64(QUALITY))
        .map_err(describe)?;
    // A browser that cannot encode WebP answers with a PNG.
    Ok(url
        .strip_prefix("data:image/webp;base64,")
        .map(str::to_owned))
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

fn storage_key(key: &str) -> String {
    format!("share:{key}")
}

/// The code this browser saved the loadout under before.
fn shared_code(key: &str) -> Option<String> {
    storage()?.get_item(&storage_key(key)).ok().flatten()
}

fn remember_code(key: &str, code: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(&storage_key(key), code);
    }
}
