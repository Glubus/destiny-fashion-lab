//! `PageHero`: the top of a page.

use leptos::prelude::*;

/// Its title, a small line before it when it has one, and what comes under it.
#[component]
pub fn PageHero(#[prop(into)] title: String, #[prop(optional, into)] kicker: Option<String>, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <header class="page-hero">
            {kicker.map(|kicker| view! { <p class="page-kicker">{kicker}</p> })}
            <h1>{title}</h1>
            {children.map(|children| children())}
        </header>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page_hero", css: include_str!("page_hero.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page_hero.min.css")) };
