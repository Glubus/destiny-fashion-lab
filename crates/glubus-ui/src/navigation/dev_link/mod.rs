//! `DevLink`: the small "dev" link for developers, after a separator.

use leptos::prelude::*;

#[component]
pub fn DevLink(#[prop(into)] href: String) -> impl IntoView {
    view! {
        <span class="dev-sep" aria-hidden="true"></span>
        <a class="dev-label" href=href aria-label="Developers">"dev"</a>
    }
}

crate::css::sheet!("dev_link");
