//! `RankTable`: the frame of a ranking table.

use leptos::prelude::*;

/// Rounded, scrolling sideways when it must. `view` and `sort` are what a page's script reads to animate it.
#[component]
pub fn RankTable(
    #[prop(optional, into)] view: Option<String>,
    #[prop(optional, into)] sort: Option<String>,
    /// The table's own class.
    #[prop(optional, into)]
    class: String,
    children: Children,
) -> impl IntoView {
    view! { <div class="rank-table" data-view=view data-sort=sort><table class=class>{children()}</table></div> }
}

crate::css::sheet!("rank_table");
