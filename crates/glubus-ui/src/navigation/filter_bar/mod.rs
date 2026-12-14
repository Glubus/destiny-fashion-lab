//! `FilterBar` and `FilterRow`: the bar above a list, and a group of choices in it.

use leptos::prelude::*;

/// The bar itself.
#[component]
pub fn FilterBar(children: Children) -> impl IntoView {
    view! { <div class="board-filters">{children()}</div> }
}

/// One group of choices in the bar.
#[component]
pub fn FilterRow(children: Children) -> impl IntoView {
    view! { <div class="filter-row">{children()}</div> }
}

crate::css::sheet!("filter_bar");
