//! `SegmentBar`: one bar cut in parts as wide as their counts (the judgements of a play, a player's best plays).

use crate::Tip;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Segment {
    pub count: u64,
    /// Any CSS colour.
    pub color: String,
}

/// The bar. With `tip` (`id`, the words) the counts come in a bubble; `label` names the bar for a screen reader. No segments is an empty bar.
#[component]
pub fn SegmentBar(
    segments: Vec<Segment>,
    #[prop(into)] label: String,
    #[prop(optional, into)] class: String,
    /// The bubble's id and its words.
    #[prop(optional_no_strip)]
    tip: Option<(String, String)>,
) -> impl IntoView {
    if segments.is_empty() {
        return view! { <span class="tierbar" aria-hidden="true"></span> }.into_any();
    }
    let parts = segments.into_iter().map(|segment| view! { <i style=format!("flex-grow:{};background:{}", segment.count, segment.color)></i> }).collect_view();
    let class = format!("tierbar {class}");
    match tip {
        Some((id, text)) => view! {
            <Tip text=text id=id align="end" float=true>
                <span class=class role="img" aria-label=label tabindex="0">{parts}</span>
            </Tip>
        }
        .into_any(),
        None => view! { <span class=class role="img" aria-label=label>{parts}</span> }.into_any(),
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "segment_bar", css: include_str!("segment_bar.css"), min: include_str!(concat!(env!("OUT_DIR"), "/segment_bar.min.css")) };
