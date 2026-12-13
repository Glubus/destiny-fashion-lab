//! `Page`: the column a page of the site is drawn in: its width, the space between its parts, and how its headings and words look.

use leptos::prelude::*;

/// `class` names the page (`page-map`): the page's own rules are written after the library's, in the site's sheet.
#[component]
pub fn Page(#[prop(optional, into)] class: String, children: Children) -> impl IntoView {
    view! { <div class=format!("page {class}")>{children()}</div> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page", css: include_str!("page.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page.min.css")) };
