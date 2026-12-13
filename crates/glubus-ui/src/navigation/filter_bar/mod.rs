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

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "filter_bar", css: include_str!("filter_bar.css"), min: include_str!(concat!(env!("OUT_DIR"), "/filter_bar.min.css")) };
