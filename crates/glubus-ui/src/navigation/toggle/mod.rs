//! `Toggle`: an on/off choice as a pill with a check, for a filter that narrows a list.

use crate::identity::icon::Icon;
use leptos::prelude::*;

/// A button that is on or off (`on`); the page flips its signal in `on_toggle`.
#[component]
pub fn Toggle(#[prop(into)] label: String, #[prop(into)] on: Signal<bool>, on_toggle: Callback<()>) -> impl IntoView {
    view! {
        <button type="button" class="gu-toggle" aria-pressed=move || on.get().to_string() on:click=move |_| on_toggle.run(())>
            <span class="gu-toggle-box" aria-hidden="true">{move || on.get().then(|| crate::icon(Icon::Check, 12))}</span>
            {label}
        </button>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "toggle", css: include_str!("toggle.css"), min: include_str!(concat!(env!("OUT_DIR"), "/toggle.min.css")) };
