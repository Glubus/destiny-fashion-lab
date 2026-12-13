//! `DownloadButton`: the one filled button of the header, a pill.

use leptos::prelude::*;

/// `class` is for where the page shows it (the header has one in its menu and one beside it).
#[component]
pub fn DownloadButton(#[prop(into)] href: String, #[prop(optional, into)] class: String) -> impl IntoView {
    view! { <a class=format!("nav-download {class}") href=href>"Download"</a> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet =
    crate::css::Sheet { name: "download_button", css: include_str!("download_button.css"), min: include_str!(concat!(env!("OUT_DIR"), "/download_button.min.css")) };
