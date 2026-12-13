//! `TypeSwitch`: what a page lists (maps, marathons, skins, mods), one choice at a time, each a link; one with nothing in it yet is shown but cannot be picked.

use leptos::prelude::*;

#[derive(Clone)]
pub struct TypeOption {
    pub label: String,
    pub href: String,
    pub current: bool,
    /// Nothing is published yet: the option is not a link and says so.
    pub soon: Option<String>,
}

#[component]
pub fn TypeSwitch(#[prop(into)] label: String, options: Vec<TypeOption>) -> impl IntoView {
    view! {
        <nav class="gu-types" aria-label=label>
            {options.into_iter().map(|option| match option.soon {
                Some(soon) => view! { <span class="gu-type gu-type-soon" aria-disabled="true">{option.label}<small>{soon}</small></span> }.into_any(),
                None => view! { <a class="gu-type" href=option.href aria-current=option.current.then_some("page")>{option.label}</a> }.into_any(),
            }).collect_view()}
        </nav>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "type_switch", css: include_str!("type_switch.css"), min: include_str!(concat!(env!("OUT_DIR"), "/type_switch.min.css")) };
