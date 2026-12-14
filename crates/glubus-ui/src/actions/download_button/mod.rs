//! `DownloadButton`: the one filled button of the header, a pill.

use leptos::prelude::*;

/// `class` is for where the page shows it (the header has one in its menu and one beside it).
#[component]
pub fn DownloadButton(#[prop(into)] href: String, #[prop(optional, into)] class: String) -> impl IntoView {
    view! { <a class=format!("nav-download {class}") href=href>"Download"</a> }
}

crate::css::sheet!("download_button");
