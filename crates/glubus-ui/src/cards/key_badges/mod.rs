//! `KeyBadges`: the key counts of a set, "4K 7K".

use leptos::prelude::*;

#[component]
pub fn KeyBadges(keys: Vec<String>) -> impl IntoView {
    view! { <ul class="gu-keys" aria-hidden="true">{keys.into_iter().map(|keys| view! { <li>{keys}</li> }).collect_view()}</ul> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "key_badges", css: include_str!("key_badges.css"), min: include_str!(concat!(env!("OUT_DIR"), "/key_badges.min.css")) };
