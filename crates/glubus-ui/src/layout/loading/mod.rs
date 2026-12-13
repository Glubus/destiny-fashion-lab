//! `Loading`: "Loading…", while a page waits for what it shows. The rules come from the main site's base sheet.

use leptos::prelude::*;

#[component]
pub fn Loading() -> impl IntoView {
    view! { <p class="page-status" role="status">"Loading…"</p> }
}
