//! `more`: a link with its arrow, at the end of a feature's words.

use crate::{Icon, icon};
use leptos::prelude::*;

pub fn more(href: String, label: &'static str) -> impl IntoView {
    view! { <a class="feature-more" href=href>{label}{icon(Icon::ArrowRight, 15)}</a> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "more_link", css: include_str!("more_link.css"), min: include_str!(concat!(env!("OUT_DIR"), "/more_link.min.css")) };
