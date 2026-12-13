//! `PlayerCell`: a player in a row.

use crate::Avatar;
use leptos::prelude::*;

/// Picture, what comes before the name (flag, clan tag), the name as a link, and a line under it (the title).
#[component]
pub fn PlayerCell(
    avatar: Option<String>,
    #[prop(into)] name: String,
    #[prop(into)] href: String,
    #[prop(default = 36)] size: u32,
    #[prop(optional_no_strip)] lead: Option<ViewFn>,
    #[prop(optional_no_strip)] sub: Option<ViewFn>,
) -> impl IntoView {
    view! {
        <div class="player-cell">
            <Avatar src=avatar name=name.clone() size=size/>
            <div class="player-text">
                <div class="player-line">{lead.map(|lead| lead.run())}<a class="player-name" href=href>{name}</a></div>
                {sub.map(|sub| view! { <div class="player-sub">{sub.run()}</div> })}
            </div>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "player_cell", css: include_str!("player_cell.css"), min: include_str!(concat!(env!("OUT_DIR"), "/player_cell.min.css")) };
