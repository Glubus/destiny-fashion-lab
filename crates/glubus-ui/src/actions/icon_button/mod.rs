//! `IconButton`: a link that is an icon alone, with its name for a screen reader and a tooltip.

use crate::{Icon, icon};
use leptos::prelude::*;

/// `on` marks it as switched on (the order of a list that is reversed).
#[component]
pub fn IconButton(#[prop(into)] href: String, #[prop(into)] label: String, which: Icon, #[prop(optional)] on: bool) -> impl IntoView {
    view! { <a class="gu-icon-button" href=href aria-label=label.clone() title=label aria-pressed=on.then_some("true")>{icon(which, 18)}</a> }
}

crate::css::sheet!("icon_button");
