//! `PageHead`: a page's title with what goes with it (the page's main action) at the other end of the line.

use leptos::prelude::*;

#[component]
pub fn PageHead(#[prop(into)] title: String, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <div class="gu-page-head">
            <h1>{title}</h1>
            {children.map(|children| children())}
        </div>
    }
}

crate::css::sheet!("page_head");
