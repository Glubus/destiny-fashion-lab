//! `FacetGroup` and `FacetField`: a titled group of fields in the filter panel that opens and closes (no script), and one field in it.

use leptos::prelude::*;

/// `active` is how many filters of the group are on (it is said next to the title). `expanded` hands the open state to the page: the group follows the signal,
/// and a press on its title flips it.
#[component]
pub fn FacetGroup(#[prop(into)] title: String, #[prop(optional)] active: usize, #[prop(optional)] open: bool, #[prop(optional)] expanded: Option<RwSignal<bool>>, children: Children) -> impl IntoView {
    view! {
        <details class="gu-group" open=move || expanded.map_or(open, |state| state.get())>
            <summary on:click=move |event| {
                if let Some(state) = expanded {
                    event.prevent_default();
                    state.update(|open| *open = !*open);
                }
            }>
                <span>{title}</span>
                {(active > 0).then(|| view! { <b>{active}</b> })}
            </summary>
            <div class="gu-group-fields">{children()}</div>
        </details>
    }
}

/// A field: its name, a line that explains it when it needs one, and the control.
#[component]
pub fn FacetField(#[prop(into)] label: String, #[prop(optional, into)] hint: String, children: Children) -> impl IntoView {
    view! {
        <div class="gu-field">
            <span class="gu-field-label">{label}</span>
            {children()}
            {(!hint.is_empty()).then(|| view! { <small>{hint}</small> })}
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "facet_group", css: include_str!("facet_group.css"), min: include_str!(concat!(env!("OUT_DIR"), "/facet_group.min.css")) };
