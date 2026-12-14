//! `Flag`. Its rules are not in this library's sheets.

use leptos::prelude::*;

/// A country's flag (an image, never an emoji: Windows has none), named by the country.
#[component]
pub fn Flag(#[prop(into)] src: String, #[prop(into)] name: String) -> impl IntoView {
    view! { <img class="flag" src=src alt=name.clone() title=name width="20" height="15" decoding="async"/> }
}
