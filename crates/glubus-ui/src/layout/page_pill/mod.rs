//! `PagePill`: a short status in a capsule.

use leptos::prelude::*;

/// `live` for one that is still going.
#[component]
pub fn PagePill(#[prop(optional)] live: bool, children: Children) -> impl IntoView {
    view! { <p class="page-pill" class:page-pill-live=live>{children()}</p> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page_pill", css: include_str!("page_pill.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page_pill.min.css")) };
