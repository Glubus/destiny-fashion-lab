//! `Loading`: "Loading…", while a page waits for what it shows. The site styles `.page-status`.

use leptos::prelude::*;

#[component]
pub fn Loading() -> impl IntoView {
    view! { <p class="page-status" role="status">"Loading…"</p> }
}
