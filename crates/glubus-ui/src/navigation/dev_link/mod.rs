//! `DevLink`: the small "dev" link for developers, after a separator.

use leptos::prelude::*;

#[component]
pub fn DevLink(#[prop(into)] href: String) -> impl IntoView {
    view! {
        <span class="dev-sep" aria-hidden="true"></span>
        <a class="dev-label" href=href aria-label="Developers">"dev"</a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "dev_link", css: include_str!("dev_link.css"), min: include_str!(concat!(env!("OUT_DIR"), "/dev_link.min.css")) };
