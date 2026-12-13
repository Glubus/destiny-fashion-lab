//! `DifficultyMarker`: one difficulty of a map, drawn as the Prism mark (two cut corners) with its rating inside; the mark stretches sideways to hold the name.

use leptos::prelude::*;

/// A link to a difficulty. `colour` is any CSS colour (the rating's), `label` the short text inside, `name` the difficulty's name. With `open` the mark is
/// stretched to hold the name; without it the mark stays a square and stretches, pushing its neighbours aside, when the pointer or the keyboard is on it, so a map
/// with forty difficulties stays as narrow as forty squares.
#[component]
pub fn DifficultyMarker(
    #[prop(into)] href: String,
    #[prop(into)] label: String,
    #[prop(into)] colour: String,
    #[prop(into)] name: String,
    #[prop(optional)] open: bool,
    #[prop(optional)] selected: bool,
    /// A difficulty without rank: the outline is dashed.
    #[prop(optional)]
    dashed: bool,
) -> impl IntoView {
    let described = format!("{name}, {label}");
    view! {
        <a class="gu-diff" href=href aria-current=selected.then_some("true") data-open=open.then_some("") data-dashed=dashed.then_some("") style=format!("--c:{colour}") aria-label=described>
            <span class="gu-diff-shape">
                <b>{label}</b>
                <span class="gu-diff-name" aria-hidden="true">{name}</span>
            </span>
        </a>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "difficulty", css: include_str!("difficulty.css"), min: include_str!(concat!(env!("OUT_DIR"), "/difficulty.min.css")) };
