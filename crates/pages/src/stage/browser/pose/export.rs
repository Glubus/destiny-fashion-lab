//! The guardian as a 3D model file, for the user to keep.

use crate::stage::browser::assets::items::cached;
use crate::stage::browser::state::{RIGGING, STATE};
use leptos::prelude::*;
use viewer::SLOTS;

/// Name of the file the browser saves.
const FILE_NAME: &str = "destiny-fashion-lab-outfit.glb";

/// Saves the armor on the stage, in the pose on screen, as a `.glb` file.
/// `false` when the stage has nothing to export (no 3D scene, no item
/// loaded yet) or the browser refuses the download.
pub fn export_model() -> bool {
    let bytes = STATE.with_borrow(|state| {
        let state = state.as_ref()?;
        let loaded = state.wanted.map(|want| want.and_then(cached));
        if loaded.iter().all(Option::is_none) {
            return None;
        }
        let mut slots: [Option<(&viewer::LoadedItem, Option<&viewer::LoadedItem>)>; SLOTS] =
            Default::default();
        for (slot, loaded) in loaded.iter().enumerate() {
            slots[slot] = loaded
                .as_ref()
                .map(|(item, shader)| (&**item, shader.as_deref()));
        }
        RIGGING.with_borrow(|rigging| {
            Some(
                state
                    .scene
                    .export_glb(slots, rigging.as_ref().map(|rigging| &rigging.rig)),
            )
        })
    });
    bytes.is_some_and(|bytes| save(&bytes))
}

/// Hands `bytes` to the browser as a download.
fn save(bytes: &[u8]) -> bool {
    use leptos::wasm_bindgen::JsCast;
    use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = BlobPropertyBag::new();
    options.set_type("model/gltf-binary");
    let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&parts, &options) else {
        return false;
    };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else {
        return false;
    };
    let saved = document()
        .create_element("a")
        .ok()
        .and_then(|link| link.dyn_into::<HtmlAnchorElement>().ok())
        .map(|link| {
            link.set_href(&url);
            link.set_download(FILE_NAME);
            link.click();
        })
        .is_some();
    let _ = Url::revoke_object_url(&url);
    saved
}
