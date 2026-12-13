//! `RatingRange`: the lowest and the highest rating of a set, each in its colour.

use leptos::prelude::*;

#[component]
pub fn RatingRange(
    #[prop(into)] low: String,
    #[prop(into)] low_color: String,
    /// None when the set's charts all round to the same number.
    #[prop(optional_no_strip)]
    high: Option<(String, String)>,
    #[prop(into)] title: String,
) -> impl IntoView {
    let said = format!("{title}: {low}{}", high.as_ref().map_or(String::new(), |(high, _)| format!(" – {high}")));
    view! {
        <span class="gu-range" title=title aria-label=said>
            <span style=format!("color:{low_color}")>{low}</span>
            {high.map(|(high, color)| view! { <span aria-hidden="true" class="gu-range-dash">"–"</span><span style=format!("color:{color}")>{high}</span> })}
        </span>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "rating_range", css: include_str!("rating_range.css"), min: include_str!(concat!(env!("OUT_DIR"), "/rating_range.min.css")) };
