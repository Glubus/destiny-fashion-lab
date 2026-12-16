//! `Brand`: the mark and the name, a link to the home page.

use crate::PrismMark;
use leptos::prelude::*;

/// `name` is the site's name beside the mark.
#[component]
pub fn Brand(#[prop(into, default = "Prism".into())] name: String) -> impl IntoView {
    view! { <a class="brand" href="/"><PrismMark class="brand-mark"/>{name}</a> }
}

crate::css::sheet!("brand");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
