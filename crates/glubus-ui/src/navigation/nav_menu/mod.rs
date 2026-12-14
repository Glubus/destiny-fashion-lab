//! `NavMenu`: the main navigation, its links with the page you are on marked, then (in the phone's menu only) Download and Developers when the site has them.

use crate::DownloadButton;
use leptos::prelude::*;

/// One link of the main navigation. `path` is what the page's address is compared with to mark the current one, `href` where it goes.
#[derive(Clone, Debug)]
pub struct NavItem {
    pub path: String,
    pub href: String,
    pub label: String,
    /// A page the server renders on its own: the router leaves the click to the browser.
    pub external: bool,
    /// A page for a desk: the phone's menu leaves it out.
    pub wide_only: bool,
}

#[component]
pub fn NavMenu(
    links: Vec<NavItem>,
    #[prop(optional_no_strip)] download_href: Option<String>,
    #[prop(optional_no_strip)] dev_href: Option<String>,
    /// The page's address.
    current: Signal<String>,
    /// Whether the phone's menu is open.
    open: RwSignal<bool>,
    /// The site's tools (account, sign-in), as the last row of the phone's menu: the header's own bar has no room for them there.
    #[prop(optional, into)]
    tools: Option<ViewFn>,
) -> impl IntoView {
    view! {
        <nav id="site-menu" class="site-nav" class:open=move || open.get() aria-label="Main navigation">
            <ul>
                {links.into_iter().map(|item| {
                    let path = item.path;
                    let rel = item.external.then_some("external");
                    view! { <li class:wide-only=item.wide_only><a href=item.href rel=rel aria-current=move || (current.get() == path).then_some("page")>{item.label}</a></li> }
                }).collect_view()}
                {download_href.map(|href| view! { <li class="menu-only"><DownloadButton href=href/></li> })}
                {dev_href.map(|href| view! { <li class="menu-only"><a href=href>"Developers"</a></li> })}
                {tools.map(|tools| view! { <li class="menu-only nav-tools">{tools.run()}</li> })}
            </ul>
        </nav>
    }
}

crate::css::sheet!("nav_menu");
