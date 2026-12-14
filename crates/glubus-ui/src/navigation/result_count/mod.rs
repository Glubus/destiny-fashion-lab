//! `ResultCount`: "1,234 players", at the end of the filter bar.

use leptos::prelude::*;

/// Empty while the number is not known.
#[component]
pub fn ResultCount(#[prop(optional, into)] total: Option<String>, #[prop(optional, into)] noun: String) -> impl IntoView {
    view! { <p class="board-count">{total.map(|total| view! { <b>{total}</b>" "{noun} })}</p> }
}

crate::css::sheet!("result_count");
