//! `PageSection`: a part of a page with its title (`h2`); `split` lays it out as a bar, its words on one side and what goes with them on the other.

use leptos::prelude::*;

/// `labelled_by` is the id of the section's `h2`, for a screen reader.
#[component]
pub fn PageSection(#[prop(optional)] split: bool, #[prop(optional, into)] labelled_by: Option<String>, children: Children) -> impl IntoView {
    view! { <section class="page-section" class:page-split=split aria-labelledby=labelled_by>{children()}</section> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page_section", css: include_str!("page_section.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page_section.min.css")) };
