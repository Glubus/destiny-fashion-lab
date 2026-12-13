//! `Tabs`: the sections of a page, as links.

use leptos::prelude::*;

#[component]
pub fn Tabs(
    #[prop(into)] label: String,
    #[prop(optional)] centered: bool,
    /// The tabs as one switch: a pill with the current one filled.
    #[prop(optional)]
    segmented: bool,
    children: Children,
) -> impl IntoView {
    view! { <nav class="gu-tabs" class:centered=centered class:segmented=segmented aria-label=label>{children()}</nav> }
}

/// One tab. `away` is a plain link to somewhere else, set at the far end.
#[component]
pub fn Tab(#[prop(into)] href: String, #[prop(optional)] current: bool, #[prop(optional)] away: bool, children: Children) -> impl IntoView {
    view! { <a class:away=away href=href aria-current=current.then_some("page")>{children()}</a> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "tabs", css: include_str!("tabs.css"), min: include_str!(concat!(env!("OUT_DIR"), "/tabs.min.css")) };
