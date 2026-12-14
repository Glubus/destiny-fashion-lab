//! `ItemResults`: a scrolling grid of item tiles with the count of what was found and the pager under it.

use crate::Pager;
use leptos::prelude::*;

/// The children are the tiles. `count` is the words under the grid at the left ("48 items"); the pager is at the right, and a click on a page calls `on_page` without leaving the page.
#[component]
pub fn ItemResults(#[prop(into)] count: String, page: u32, pages: u32, on_page: Callback<u32>, children: Children) -> impl IntoView {
    view! {
        <div class="gu-item-results">{children()}</div>
        <div class="gu-item-results-foot">
            <span class="gu-item-results-count">{count}</span>
            <Pager page pages compact=true href=Callback::new(|_| "#".to_owned()) on_page/>
        </div>
    }
}

crate::css::sheet!("item_results");
