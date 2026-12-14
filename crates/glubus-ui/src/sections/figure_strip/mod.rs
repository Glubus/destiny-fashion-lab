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

crate::css::sheet!("figure_strip");
