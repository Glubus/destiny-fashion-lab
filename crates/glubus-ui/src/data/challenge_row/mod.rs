//! `ChallengeRow`: a map of the week, as a row of a `BoardCard` with `class="challenge-card"`: its section, its title and what it is, its rating.

use leptos::prelude::*;

/// `section` is `easy`, `medium` or `hard` (it colours the label, which says `label`).
#[component]
pub fn ChallengeRow(
    #[prop(into)] section: String,
    #[prop(into)] label: String,
    #[prop(into)] title: String,
    #[prop(into)] detail: String,
    #[prop(optional_no_strip)] rating: Option<String>,
) -> impl IntoView {
    view! {
        <li>
            <span class="challenge-section" data-section=section>{label}</span>
            <span class="challenge-map"><b>{title}</b><small>{detail}</small></span>
            {rating.map(|rating| view! { <b class="challenge-msd">{rating}</b> })}
        </li>
    }
}

crate::css::sheet!("challenge_row");
