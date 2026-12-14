//! `EmptyState`: what a list says when it has nothing to show, and what to do about it.

use leptos::prelude::*;

/// `title` is the short sentence; the children are the way out (a link that drops a filter, a link that clears the search).
#[component]
pub fn EmptyState(#[prop(into)] title: String, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <section class="gu-empty">
            <h2>{title}</h2>
            {children.map(|children| children())}
        </section>
    }
}

crate::css::sheet!("empty_state");
