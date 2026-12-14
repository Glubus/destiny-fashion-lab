//! `StatChips`: figures of a card ("185 BPM", "3:07") in small dark capsules.

use leptos::prelude::*;

/// One figure; `title` says what it is.
#[derive(Clone, Debug)]
pub struct Stat {
    pub text: String,
    pub title: Option<String>,
}

#[component]
pub fn StatChips(stats: Vec<Stat>) -> impl IntoView {
    view! { <ul class="gu-stats">{stats.into_iter().map(|stat| view! { <li title=stat.title>{stat.text}</li> }).collect_view()}</ul> }
}

crate::css::sheet!("stat_chips");
