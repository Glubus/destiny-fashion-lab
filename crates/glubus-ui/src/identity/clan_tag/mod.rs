//! `ClanTag`. Their rules come from the main site's base sheet.

use leptos::prelude::*;

/// A clan's tag in brackets, a link to the clan's page.
#[component]
pub fn ClanTag(#[prop(into)] tag: String, #[prop(into)] name: String, #[prop(into)] href: String) -> impl IntoView {
    view! {
        <a class="clan-tag" href=href aria-label=format!("Clan {name}") title=name>
            <span aria-hidden="true">{format!("[{tag}]")}</span>
        </a>
    }
}
