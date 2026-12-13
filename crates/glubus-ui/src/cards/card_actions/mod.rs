//! `CardActions` and `CardAction`: what the card offers on hover, in a column that slides in from its right edge (not on a touch screen).

use crate::{Icon, icon};
use leptos::prelude::*;

#[component]
pub fn CardActions(children: Children) -> impl IntoView {
    view! { <div class="gu-card-actions">{children()}</div> }
}

/// One action, a link: an icon with its name for a screen reader and a tooltip. `primary` is the accent one (the download), `download` saves the file.
#[component]
pub fn CardAction(#[prop(into)] href: String, #[prop(into)] label: String, which: Icon, #[prop(optional)] primary: bool, #[prop(optional)] download: bool) -> impl IntoView {
    view! {
        <a class="gu-card-action" class:primary=primary href=href aria-label=label.clone() title=label download=download.then_some("")>
            {icon(which, 20)}
        </a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "card_actions", css: include_str!("card_actions.css"), min: include_str!(concat!(env!("OUT_DIR"), "/card_actions.min.css")) };
