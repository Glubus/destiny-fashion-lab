//! `Badge`: a short label on a card (where a map comes from, its share of long notes, that it is deranked).

use leptos::prelude::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum BadgeKind {
    /// Dark, quiet.
    #[default]
    Plain,
    /// The accent: a source the site draws its maps from.
    Source,
    /// A second source, in its own colour.
    Other,
    /// A warning: the chart earns no pp.
    Warn,
}

#[component]
pub fn Badge(#[prop(optional)] kind: BadgeKind, #[prop(optional, into)] title: String, children: Children) -> impl IntoView {
    let class = match kind {
        BadgeKind::Plain => "gu-badge",
        BadgeKind::Source => "gu-badge gu-badge-source",
        BadgeKind::Other => "gu-badge gu-badge-other",
        BadgeKind::Warn => "gu-badge gu-badge-warn",
    };
    view! { <span class=class title=title>{children()}</span> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "badge", css: include_str!("badge.css"), min: include_str!(concat!(env!("OUT_DIR"), "/badge.min.css")) };
