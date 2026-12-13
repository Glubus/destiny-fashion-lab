//! `SectionHead`: a section's title at the left of a row, a link with its arrow at the right end (where the whole list is).

use crate::{Icon, icon};
use leptos::prelude::*;

#[component]
pub fn SectionHead(#[prop(into)] title: String, #[prop(into)] href: String, #[prop(into)] label: String) -> impl IntoView {
    view! {
        <div class="gu-section-head">
            <h2>{title}</h2>
            <a href=href>{label}{icon(Icon::ArrowRight, 15)}</a>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "section_head", css: include_str!("section_head.css"), min: include_str!(concat!(env!("OUT_DIR"), "/section_head.min.css")) };
