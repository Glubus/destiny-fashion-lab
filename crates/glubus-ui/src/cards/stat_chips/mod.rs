//! `StatChips`: figures of a card ("185 BPM", "3:07") in small dark capsules.

use leptos::prelude::*;

/// One figure; `title` says what it is.
#[derive(Clone)]
pub struct Stat {
    pub text: String,
    pub title: Option<String>,
}

#[component]
pub fn StatChips(stats: Vec<Stat>) -> impl IntoView {
    view! { <ul class="gu-stats">{stats.into_iter().map(|stat| view! { <li title=stat.title>{stat.text}</li> }).collect_view()}</ul> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "stat_chips", css: include_str!("stat_chips.css"), min: include_str!(concat!(env!("OUT_DIR"), "/stat_chips.min.css")) };
