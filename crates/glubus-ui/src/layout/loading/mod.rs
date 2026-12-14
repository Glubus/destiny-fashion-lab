//! `Loading`: "Loading…", while a page waits for what it shows.

use leptos::prelude::*;

#[component]
pub fn Loading() -> impl IntoView {
    view! { <p class="gu-loading" role="status">"Loading…"</p> }
}

crate::css::sheet!("loading");
