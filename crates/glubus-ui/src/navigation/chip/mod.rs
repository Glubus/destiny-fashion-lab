//! `Chip` and `ChipRow`: one choice as a link, and choices side by side.

use leptos::prelude::*;

/// Chips side by side. With a `label` it is a navigation.
#[component]
pub fn ChipRow(#[prop(optional, into)] label: Option<String>, #[prop(optional)] centered: bool, children: Children) -> impl IntoView {
    let class = if centered { "pill-row pill-row-center" } else { "pill-row" };
    match label {
        Some(label) => view! { <nav class=class aria-label=label>{children()}</nav> }.into_any(),
        None => view! { <div class=class>{children()}</div> }.into_any(),
    }
}

/// One choice, a link: the address holds the choice. `tint` is a CSS colour the choice is drawn in (its words, then its plate when chosen).
#[component]
pub fn Chip(#[prop(into)] href: String, #[prop(optional)] on: bool, #[prop(optional_no_strip)] tint: Option<String>, #[prop(optional)] external: bool, children: Children) -> impl IntoView {
    let class = if tint.is_some() { "chip chip-tinted" } else { "chip" };
    let style = tint.map(|tint| format!("--tint: {tint}"));
    view! {
        <a class=class style=style href=href aria-current=on.then_some("true") target=external.then_some("_blank") rel=external.then_some("noopener noreferrer")>
            {children()}
        </a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "chip", css: include_str!("chip.css"), min: include_str!(concat!(env!("OUT_DIR"), "/chip.min.css")) };
