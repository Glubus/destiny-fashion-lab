//! `PageNote`: a line that says what is not there (no result, an answer that did not come).

use leptos::prelude::*;

#[component]
pub fn PageNote(children: Children) -> impl IntoView {
    view! { <p class="page-note">{children()}</p> }
}

crate::css::sheet!("page_note");
