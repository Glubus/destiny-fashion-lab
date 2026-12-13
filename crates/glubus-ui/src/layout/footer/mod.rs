//! `SiteFooter`: the footer, what the site's pages put in it, in the page's width.

use leptos::prelude::*;

#[component]
pub fn SiteFooter(children: Children) -> impl IntoView {
    view! { <footer class="site"><div class="wrap chrome">{children()}</div></footer> }
}
