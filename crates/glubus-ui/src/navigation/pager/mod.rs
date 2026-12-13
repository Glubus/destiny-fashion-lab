//! `Pager`: previous, the pages around this one, next.

use leptos::prelude::*;

/// Previous, the pages around this one with the first and last, Next. `href` gives the address of a page; with `on_page` a click goes to the page without leaving this one.
#[component]
pub fn Pager(page: u32, pages: u32, href: Callback<u32, String>, #[prop(optional)] on_page: Option<Callback<u32>>) -> impl IntoView {
    let go = move |at: u32| {
        move |event: leptos::ev::MouseEvent| {
            if let Some(on_page) = on_page {
                event.prevent_default();
                on_page.run(at);
            }
        }
    };
    if pages <= 1 {
        return ().into_any();
    }
    let marks = (1..=pages).filter_map(|at| {
        if at == 1 || at == pages || at.abs_diff(page) <= 1 {
            Some(view! { <a class="page-mark" href=href.run(at) aria-current=(at == page).then_some("page") on:click=go(at)>{at}</a> }.into_any())
        } else if at.abs_diff(page) == 2 {
            Some(view! { <span class="page-gap" aria-hidden="true">"…"</span> }.into_any())
        } else {
            None
        }
    });
    view! {
        <nav class="board-pages" aria-label="Pages">
            {(page > 1).then(|| view! { <a class="page-step" href=href.run(page - 1) on:click=go(page - 1)>"Previous"</a> })}
            {marks.collect_view()}
            {(page < pages).then(|| view! { <a class="page-step" href=href.run(page + 1) on:click=go(page + 1)>"Next"</a> })}
        </nav>
    }
    .into_any()
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "pager", css: include_str!("pager.css"), min: include_str!(concat!(env!("OUT_DIR"), "/pager.min.css")) };
