//! `ActionButton`: a compact button that does something on this page (`LinkButton` goes to another one).

use leptos::prelude::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ActionKind {
    /// The accent: the action the page is for.
    Primary,
    /// A quiet plate: the others.
    #[default]
    Ghost,
}

/// `expanded` is set on a button that opens a menu or a panel: it tells whether that is open now.
#[component]
pub fn ActionButton(
    #[prop(optional)] kind: ActionKind,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] expanded: Option<Signal<bool>>,
    on_press: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="gu-action"
            class:gu-action-primary=kind == ActionKind::Primary
            disabled=move || disabled.get()
            aria-haspopup=expanded.map(|_| "true")
            aria-expanded=move || expanded.map(|open| open.get().to_string())
            on:click=move |_| on_press.run(())
        >
            {children()}
        </button>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "action_button", css: include_str!("action_button.css"), min: include_str!(concat!(env!("OUT_DIR"), "/action_button.min.css")) };
