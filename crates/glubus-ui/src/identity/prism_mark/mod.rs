//! `PrismMark`: the Prism mark.

use leptos::prelude::*;

/// The official mark (`public/favicon.svg`): the shape and its hole, in the colour of the text around it.
const MARK: &str = r#"<path d="M6 6h14l6 6v14H12l-6-6zM12 12h8v8h-8z" fill="currentColor" fill-rule="evenodd"/>"#;

#[component]
pub fn PrismMark(#[prop(optional, into)] class: String) -> impl IntoView {
    view! { <svg class=class viewBox="6 6 20 20" aria-hidden="true" focusable="false" inner_html=MARK></svg> }
}
