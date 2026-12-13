//! `SortHead`: a column title that sorts.

use leptos::prelude::*;

/// A link, marked when it is the sort in use.
#[component]
pub fn SortHead(
    #[prop(into)] label: String,
    #[prop(into)] href: String,
    #[prop(optional)] sorted: bool,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] title: Option<String>,
    #[prop(optional, into)] style: Option<String>,
) -> impl IntoView {
    view! {
        <th scope="col" class=format!("num {class}") class:sorted=sorted aria-sort=sorted.then_some("descending")>
            <a href=href title=title style=style>{label}</a>
        </th>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "sort_head", css: include_str!("sort_head.css"), min: include_str!(concat!(env!("OUT_DIR"), "/sort_head.min.css")) };
