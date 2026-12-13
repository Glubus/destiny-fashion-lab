//! `PageNote`: a line that says what is not there (no result, an answer that did not come).

use leptos::prelude::*;

#[component]
pub fn PageNote(children: Children) -> impl IntoView {
    view! { <p class="page-note">{children()}</p> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page_note", css: include_str!("page_note.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page_note.min.css")) };
