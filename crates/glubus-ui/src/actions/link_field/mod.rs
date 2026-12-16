//! `LinkField`: a pasted link and the button that reads it, with what went wrong.

use crate::{ActionButton, ActionKind};
use leptos::prelude::*;

/// `value` is the person's text. Enter reads it like the button, once there is text and nothing is `busy`; the button is off then too.
/// `error` shows under the field while it is set.
#[component]
pub fn LinkField(
    #[prop(into)] heading: String,
    value: RwSignal<String>,
    #[prop(into)] placeholder: String,
    /// What the field is for, for screen readers.
    #[prop(into)]
    label: String,
    #[prop(into)] action: String,
    #[prop(into)] busy: Signal<bool>,
    #[prop(into)] error: Signal<Option<String>>,
    on_submit: Callback<()>,
) -> impl IntoView {
    let empty = move || value.get().trim().is_empty();
    view! {
        <p class="gu-link-heading">{heading}</p>
        <div class="gu-link-field">
            <input
                class="gu-link-input"
                type="url"
                inputmode="url"
                spellcheck="false"
                placeholder=placeholder
                aria-label=label
                prop:value=move || value.get()
                on:input=move |e| value.set(event_target_value(&e))
                on:keydown=move |e| {
                    if e.key() == "Enter" && !busy.get_untracked() && !value.get_untracked().trim().is_empty() {
                        on_submit.run(());
                    }
                }
            />
            <ActionButton kind=ActionKind::Primary disabled=Signal::derive(move || busy.get() || empty()) on_press=on_submit>
                {action}
            </ActionButton>
        </div>
        {move || error.get().map(|error| view! { <p class="gu-link-error" role="alert">{error}</p> })}
    }
}

crate::css::sheet!("link_field");
