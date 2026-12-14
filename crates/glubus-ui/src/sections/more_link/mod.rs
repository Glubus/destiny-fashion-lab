//! `more`: a link with its arrow, at the end of a feature's words.

use crate::{Icon, icon};
use leptos::prelude::*;

pub fn more(href: String, label: &'static str) -> impl IntoView {
    view! { <a class="feature-more" href=href>{label}{icon(Icon::ArrowRight, 15)}</a> }
}

crate::css::sheet!("more_link");
