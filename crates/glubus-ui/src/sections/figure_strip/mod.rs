//! `FigureStrip`: big figures with what they count.

use leptos::prelude::*;

/// Big figures with what they count, side by side.
#[component]
pub fn FigureStrip(#[prop(into)] label: String, figures: Vec<(String, String)>) -> impl IntoView {
    view! {
        <section class="home-figures" aria-label=label>
            {figures.into_iter().map(|(value, label)| view! { <div><b>{value}</b><span>{label}</span></div> }).collect_view()}
        </section>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "figure_strip", css: include_str!("figure_strip.css"), min: include_str!(concat!(env!("OUT_DIR"), "/figure_strip.min.css")) };
