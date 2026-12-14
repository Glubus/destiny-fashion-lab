//! `PagePill`: a short status in a capsule.

use leptos::prelude::*;

/// `live` for one that is still going.
#[component]
pub fn PagePill(#[prop(optional)] live: bool, children: Children) -> impl IntoView {
    view! { <p class="page-pill" class:page-pill-live=live>{children()}</p> }
}

crate::css::sheet!("page_pill");
