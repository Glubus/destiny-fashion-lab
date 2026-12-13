//! `Segmented`: a few choices side by side, one chosen; the page keeps the choice in a signal.

use leptos::prelude::*;

/// The choices as buttons; `selected` is the index of the chosen one. `underline` draws them as tabs with a line under the chosen one, `disabled` says which
/// cannot be chosen now.
#[component]
pub fn Segmented(
    #[prop(into)] label: String,
    #[prop(into)] options: Vec<String>,
    #[prop(into)] selected: Signal<usize>,
    on_select: Callback<usize>,
    #[prop(optional)] underline: bool,
    #[prop(optional)] disabled: Option<Callback<usize, bool>>,
) -> impl IntoView {
    view! {
        <div class="gu-choice" class:underline=underline role="group" aria-label=label>
            {options
                .into_iter()
                .enumerate()
                .map(|(index, text)| {
                    view! {
                        <button
                            type="button"
                            aria-pressed=move || (selected.get() == index).to_string()
                            disabled=move || disabled.is_some_and(|off| off.run(index))
                            on:click=move |_| on_select.run(index)
                        >
                            {text}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "segmented", css: include_str!("segmented.css"), min: include_str!(concat!(env!("OUT_DIR"), "/segmented.min.css")) };
