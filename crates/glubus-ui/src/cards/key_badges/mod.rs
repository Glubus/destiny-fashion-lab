//! `KeyBadges`: the key counts of a set, "4K 7K".

use leptos::prelude::*;

#[component]
pub fn KeyBadges(keys: Vec<String>) -> impl IntoView {
    view! { <ul class="gu-keys" aria-hidden="true">{keys.into_iter().map(|keys| view! { <li>{keys}</li> }).collect_view()}</ul> }
}

crate::css::sheet!("key_badges");
