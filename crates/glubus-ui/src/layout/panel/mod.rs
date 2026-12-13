//! `Panel`: a bordered surface with a title (`h2`) and its words (`p`).

use leptos::prelude::*;

#[component]
pub fn Panel(children: Children) -> impl IntoView {
    view! { <section class="gu-panel">{children()}</section> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "panel", css: include_str!("panel.css"), min: include_str!(concat!(env!("OUT_DIR"), "/panel.min.css")) };
