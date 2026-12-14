//! `PageSection`: a part of a page with its title (`h2`); `split` lays it out as a bar, its words on one side and what goes with them on the other.

use leptos::prelude::*;

/// `labelled_by` is the id of the section's `h2`, for a screen reader.
#[component]
pub fn PageSection(#[prop(optional)] split: bool, #[prop(optional, into)] labelled_by: Option<String>, children: Children) -> impl IntoView {
    view! { <section class="page-section" class:page-split=split aria-labelledby=labelled_by>{children()}</section> }
}

crate::css::sheet!("page_section");
