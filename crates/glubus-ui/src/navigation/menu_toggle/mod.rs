//! `MenuToggle`: the button that opens the navigation on a phone.

use leptos::prelude::*;

/// Flips `open`, which the navigation reads.
#[component]
pub fn MenuToggle(open: RwSignal<bool>) -> impl IntoView {
    view! {
        <button type="button" class="menu-toggle" aria-expanded=move || open.get().to_string() aria-controls="site-menu"
            aria-label=move || if open.get() { "Close" } else { "Menu" } on:click=move |_| open.update(|open| *open = !*open)>
            <span class="menu-icon" aria-hidden="true"></span>
            <span class="menu-label" aria-hidden="true">{move || if open.get() { "Close" } else { "Menu" }}</span>
        </button>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "menu_toggle", css: include_str!("menu_toggle.css"), min: include_str!(concat!(env!("OUT_DIR"), "/menu_toggle.min.css")) };
