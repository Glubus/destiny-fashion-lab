//! `CardGrid`: result cards side by side, two in a row (what the page's width gives each is a card's room for its chips), one on a phone. `three` is the
//! wide page's grid: three in a row, two on a tablet, one on a phone.

use leptos::prelude::*;

#[component]
pub fn CardGrid(#[prop(optional)] three: bool, children: Children) -> impl IntoView {
    view! { <div class="gu-grid" class:three=three>{children()}</div> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "card_grid", css: include_str!("card_grid.css"), min: include_str!(concat!(env!("OUT_DIR"), "/card_grid.min.css")) };
