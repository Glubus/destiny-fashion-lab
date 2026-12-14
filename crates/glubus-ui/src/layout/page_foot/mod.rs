//! `PageFoot`: a small line at the end of a page.

use leptos::prelude::*;

#[component]
pub fn PageFoot(children: Children) -> impl IntoView {
    view! { <p class="page-foot">{children()}</p> }
}

crate::css::sheet!("page_foot");
