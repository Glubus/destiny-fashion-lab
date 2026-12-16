//! `ActionButton`: a compact button that does something on this page (`LinkButton` goes to another one).

use leptos::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionKind {
    /// The accent: the action the page is for.
    Primary,
    /// A quiet plate: the others.
    #[default]
    Ghost,
}

impl ActionKind {
    /// `Primary` while `on` (a menu open, a filter set), `Ghost` otherwise.
    #[must_use]
    pub const fn primary_if(on: bool) -> Self {
        if on { Self::Primary } else { Self::Ghost }
    }
}

/// How big the button is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionSize {
    #[default]
    Regular,
    /// For a button that sits in a heading's line.
    Compact,
}

/// `expanded` is set on a button that opens a menu or a panel: it tells whether that is open now.
#[component]
pub fn ActionButton(
    #[prop(optional)] kind: ActionKind,
    #[prop(optional)] size: ActionSize,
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
            class:gu-action-compact=size == ActionSize::Compact
            disabled=move || disabled.get()
            aria-haspopup=expanded.map(|_| "true")
            aria-expanded=move || expanded.map(|open| open.get().to_string())
            on:click=move |_| on_press.run(())
        >
            {children()}
        </button>
    }
}

crate::css::sheet!("action_button");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
