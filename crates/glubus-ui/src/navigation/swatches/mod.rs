//! `Swatches`: a labeled grid of small color dots, several chosen at once, for a filter by color.

use crate::feedback::tooltip::name_tip;
use leptos::prelude::*;

/// One color of a [`Swatches`] grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swatch {
    /// What the dot is called: its accessible name, shown in the page's bubble on hover.
    pub label: String,
    /// The CSS color the dot is filled with.
    pub color: String,
}

/// The dots as toggle buttons under `label` (and `hint`, muted beside it); `selected` are the indexes chosen, and the others dim while one is chosen.
/// `on_toggle` gets the index pressed: the page decides what pressing does (how many can be chosen). A dot is at least 44 px square to touch on a phone.
#[component]
pub fn Swatches(
    #[prop(into)] label: String,
    #[prop(optional, into)] hint: String,
    #[prop(into)] options: Vec<Swatch>,
    #[prop(into)] selected: Signal<Vec<usize>>,
    on_toggle: Callback<usize>,
) -> impl IntoView {
    let name = label.clone();
    view! {
        <div class="gu-swatches" role="group" aria-label=name>
            <span class="gu-swatches-label" aria-hidden="true">
                {label}
                {(!hint.is_empty()).then(|| view! { <small>{hint}</small> })}
            </span>
            <div class="gu-swatches-dots">
                {options
                    .into_iter()
                    .enumerate()
                    .map(|(index, Swatch { label, color })| {
                        view! {
                            <button
                                type="button"
                                class="gu-swatch"
                                aria-label=label.clone()
                                aria-pressed=move || selected.with(|selected| selected.contains(&index)).to_string()
                                on:click=move |_| on_toggle.run(index)
                                use:name_tip=label
                            >
                                <span class="gu-swatch-dot" style=format!("--dot: {color}") aria-hidden="true"></span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

crate::css::sheet!("swatches");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn each_dot_is_a_named_button_and_only_the_chosen_ones_are_pressed() {
        let options =
            vec![Swatch { label: "Red".into(), color: "#e04848".into() }, Swatch { label: "Green".into(), color: "#48b060".into() }, Swatch { label: "Blue".into(), color: "#4078e0".into() }];
        let page = html(|| view! { <Swatches label="Colors" options selected=vec![0, 2] on_toggle=Callback::new(|_| ())/> });
        assert!(page.contains(r#"aria-label="Red" aria-pressed="true""#), "{page}");
        assert!(page.contains(r#"aria-label="Green" aria-pressed="false""#), "{page}");
        assert!(page.contains(r#"aria-label="Blue" aria-pressed="true""#), "{page}");
        assert!(!page.contains("title="), "{page}");
    }
}
