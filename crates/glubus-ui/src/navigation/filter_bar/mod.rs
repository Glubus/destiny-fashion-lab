//! `FilterBar` and `FilterRow`: the bar above a list, and a group of choices in it; `FilterStrip`, the same without the box.

use leptos::prelude::*;

/// The bar itself.
#[component]
pub fn FilterBar(children: Children) -> impl IntoView {
    view! { <div class="board-filters">{children()}</div> }
}

/// The bare version of the bar: its choices on a line of their own, a rule under them, for a page that shows its filters without a box.
#[component]
pub fn FilterStrip(children: Children) -> impl IntoView {
    view! { <div class="filter-strip">{children()}</div> }
}

/// One group of choices in the bar.
#[component]
pub fn FilterRow(children: Children) -> impl IntoView {
    view! { <div class="filter-row">{children()}</div> }
}

crate::css::sheet!("filter_bar");
