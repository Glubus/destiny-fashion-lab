//! `RankRow`: a place in a ranking, as a row of a `BoardCard`: its number, the player's picture, flag and name, and the figure.

use crate::Avatar;
use leptos::prelude::*;

#[component]
pub fn RankRow(
    rank: u64,
    avatar: Option<String>,
    #[prop(into)] name: String,
    #[prop(into)] href: String,
    /// What comes before the name (the flag).
    #[prop(optional_no_strip)]
    lead: Option<ViewFn>,
    /// The figure ("12,345") and its unit ("pp").
    #[prop(into)]
    value: String,
    #[prop(into)] unit: String,
) -> impl IntoView {
    view! {
        <li>
            <span class="board-rank">{rank}</span>
            <Avatar src=avatar name=name.clone() size=28/>
            <a class="board-name" href=href>{lead.map(|lead| lead.run())}{name}</a>
            <b>{value}<small>{unit}</small></b>
        </li>
    }
}

crate::css::sheet!("rank_row");
