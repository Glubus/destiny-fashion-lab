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

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "rank_table", css: include_str!("rank_table.css"), min: include_str!(concat!(env!("OUT_DIR"), "/rank_table.min.css")) };
