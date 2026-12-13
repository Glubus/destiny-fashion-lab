//! Browser entry point, called by the script cargo-leptos generates.

// The editor's view types nest deeply, and the browser build keeps them
// whole (`disable-erase-components`).
#![recursion_limit = "256"]

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::App);
}
