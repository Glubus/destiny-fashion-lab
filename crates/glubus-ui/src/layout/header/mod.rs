//! `SiteHeader`: the bar at the top of every page, made of the atoms of the library.

use crate::dom::window;
use crate::{AccountLink, Brand, DevLink, DownloadButton, MenuToggle, NavItem, NavMenu};
use leptos::prelude::*;

/// The skip link, the brand, the navigation (a menu on a phone), then the tools: the site's own (`tools`), and the download button, the account link and the
/// developers' link when it has them. On a phone the bar keeps the brand and the menu button, and `tools` moves to the foot of the menu. Once the page moves under it, its hairline and shadow show; at the top it melts into the page.
#[component]
pub fn SiteHeader(
    links: Vec<NavItem>,
    /// The site's name beside the mark.
    #[prop(into, default = "Prism".into())]
    brand: String,
    #[prop(optional, into)] download_href: Option<String>,
    #[prop(optional, into)] account_href: Option<String>,
    #[prop(optional, into)] dev_href: Option<String>,
    /// What the site puts at the right end of the bar (its sign-in button, its account menu).
    #[prop(optional, into)]
    tools: ViewFn,
    /// The page's address.
    current: Signal<String>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let scrolled = RwSignal::new(false);
    let measure = move || scrolled.set(window().scroll_y().unwrap_or(0.0) > 2.0);
    Effect::new(move |_| measure());
    let _ = window_event_listener(leptos::ev::scroll, move |_| measure());
    view! {
        <a class="skip" href="#content">"Skip to content"</a>
        <header class="site" class:scrolled=move || scrolled.get()>
            <div class="wrap bar chrome">
                <Brand name=brand/>
                <MenuToggle open/>
                <NavMenu links download_href=download_href.clone() dev_href=dev_href.clone() current open tools=tools.clone()/>
                <div class="tools">
                    <div class="site-tools">{tools.run()}</div>
                    {download_href.map(|href| view! { <DownloadButton href class="dl-desktop"/> })}
                    {account_href.map(|href| view! { <AccountLink href/> })}
                    {dev_href.map(|href| view! { <DevLink href/> })}
                </div>
            </div>
        </header>
    }
}

crate::css::sheet!("header");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
