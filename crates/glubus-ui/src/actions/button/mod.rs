//! `LinkButton`: a link drawn as a button.

use leptos::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The accent, big: the main action of a section.
    #[default]
    Primary,
    /// An outline, big: the other action beside it.
    Secondary,
    /// The accent, compact: an action in a banner.
    Pill,
    /// The pill, smaller, on one line: an action in a bar (the header).
    PillCompact,
}

#[component]
pub fn LinkButton(
    #[prop(into)] href: String,
    #[prop(optional)] kind: ButtonKind,
    #[prop(optional, into)] class: String,
    /// A page the router does not own (a sign-in): a full page load.
    #[prop(optional)]
    external: bool,
    children: Children,
) -> impl IntoView {
    let base = match kind {
        ButtonKind::Primary => "cta-primary",
        ButtonKind::Secondary => "cta-secondary",
        ButtonKind::Pill => "gu-pill",
        ButtonKind::PillCompact => "gu-pill gu-pill-compact",
    };
    let class = if class.is_empty() { base.to_owned() } else { format!("{base} {class}") };
    view! { <a class=class href=href rel=external.then_some("external")>{children()}</a> }
}

crate::css::sheet!("button");
