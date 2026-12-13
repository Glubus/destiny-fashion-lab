//! `FilterTags` and `FilterTag`: the filters in use, each a link that drops it.

use crate::{Icon, icon};
use leptos::prelude::*;

#[component]
pub fn FilterTags(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! { <nav class="gu-tags" aria-label=label>{children()}</nav> }
}

/// `name` and `value` as the bar reads ("Keys: 4K"); the link goes to the same search without it.
#[component]
pub fn FilterTag(#[prop(into)] name: String, #[prop(into)] value: String, #[prop(into)] href: String, #[prop(into)] remove: String) -> impl IntoView {
    view! {
        <a class="gu-tag" href=href aria-label=remove.clone() title=remove>
            <span class="gu-tag-name">{name}</span>
            <b>{value}</b>
            {icon(Icon::X, 13)}
        </a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "filter_tag", css: include_str!("filter_tag.css"), min: include_str!(concat!(env!("OUT_DIR"), "/filter_tag.min.css")) };
