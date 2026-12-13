//! `PageFoot`: a small line at the end of a page.

use leptos::prelude::*;

#[component]
pub fn PageFoot(children: Children) -> impl IntoView {
    view! { <p class="page-foot">{children()}</p> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "page_foot", css: include_str!("page_foot.css"), min: include_str!(concat!(env!("OUT_DIR"), "/page_foot.min.css")) };
