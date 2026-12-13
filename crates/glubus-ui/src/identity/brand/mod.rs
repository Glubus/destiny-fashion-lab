//! `Brand`: the mark and the name, a link to the home page.

use crate::PrismMark;
use leptos::prelude::*;

/// `name` is the site's name beside the mark.
#[component]
pub fn Brand(#[prop(into, default = "Prism".into())] name: String) -> impl IntoView {
    view! { <a class="brand" href="/"><PrismMark class="brand-mark"/>{name}</a> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "brand", css: include_str!("brand.css"), min: include_str!(concat!(env!("OUT_DIR"), "/brand.min.css")) };
