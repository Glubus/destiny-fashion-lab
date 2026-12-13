//! `Chips` and `RatingChip`: a chart as a small outlined tag, in the colour of its rating, made of segments (the keys, the rating, the pattern).

use leptos::prelude::*;

/// One part of a chip. `color` paints it (the pattern's own colour).
#[derive(Clone)]
pub struct ChipPart {
    pub text: String,
    pub color: Option<String>,
}

/// The list the chips are in.
#[component]
pub fn Chips(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! { <ul class="gu-chips" aria-label=label>{children()}</ul> }
}

/// `color` is the rating's; `dim` is a chart with no number (not rated, or being rated); `title` is the tooltip and `label` what a screen reader reads.
#[component]
pub fn RatingChip(#[prop(into)] color: String, segments: Vec<ChipPart>, #[prop(optional, into)] title: String, #[prop(optional, into)] label: String, #[prop(optional)] dim: bool) -> impl IntoView {
    view! {
        <li class="gu-chip" class:dim=dim style=format!("--chip:{color}") title=title aria-label=label>
            {segments.into_iter().map(|part| view! { <span class="gu-seg" style=part.color.map(|color| format!("color:{color}"))>{part.text}</span> }).collect_view()}
        </li>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "rating_chip", css: include_str!("rating_chip.css"), min: include_str!(concat!(env!("OUT_DIR"), "/rating_chip.min.css")) };
