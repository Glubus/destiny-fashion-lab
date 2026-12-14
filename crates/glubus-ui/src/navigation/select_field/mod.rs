//! `SelectField`: a drop-down list of a few choices, one chosen; the page keeps the choice (`FacetField` gives it a visible label).

use leptos::prelude::*;

/// One choice: what the page reads back (`value`) and what the person reads (`label`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

/// `label` names the list to assistive technology; `selected` is the `value` of the chosen option.
#[component]
pub fn SelectField(#[prop(into)] label: String, options: Vec<SelectOption>, #[prop(into)] selected: Signal<String>, on_select: Callback<String>) -> impl IntoView {
    view! {
        <select class="gu-select" aria-label=label on:change=move |ev| on_select.run(event_target_value(&ev))>
            {options
                .into_iter()
                .map(|SelectOption { value, label }| {
                    let chosen = value.clone();
                    view! {
                        <option value=value selected=move || selected.get() == chosen>
                            {label}
                        </option>
                    }
                })
                .collect_view()}
        </select>
    }
}

crate::css::sheet!("select_field");
