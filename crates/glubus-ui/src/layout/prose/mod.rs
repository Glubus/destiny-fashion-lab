//! `Prose`: a text page's body: headings, paragraphs, lists and tables set in a reading width.

use leptos::prelude::*;

/// A table of words: a stacked list of cards on a phone. Give each `td` a `data-label` and it names itself there.
#[component]
pub fn Prose(children: Children) -> impl IntoView {
    view! { <div class="gu-prose">{children()}</div> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "prose", css: include_str!("prose.css"), min: include_str!(concat!(env!("OUT_DIR"), "/prose.min.css")) };
