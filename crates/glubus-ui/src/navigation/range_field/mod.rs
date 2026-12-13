//! `RangeField` and `TextField`: a pair of numbers (from, to) and a line of text, as the plain inputs of the filter panel's form.

use leptos::prelude::*;

/// A number from and a number to. The inputs hold what the address says; the panel's form sends them.
#[component]
pub fn RangeField(
    #[prop(into)] min_name: String,
    #[prop(into)] max_name: String,
    #[prop(into)] min: String,
    #[prop(into)] max: String,
    #[prop(into)] min_label: String,
    #[prop(into)] max_label: String,
) -> impl IntoView {
    view! {
        <div class="gu-range-field">
            <input type="text" inputmode="decimal" name=min_name value=min placeholder=min_label.clone() aria-label=min_label autocomplete="off"/>
            <span aria-hidden="true">"–"</span>
            <input type="text" inputmode="decimal" name=max_name value=max placeholder=max_label.clone() aria-label=max_label autocomplete="off"/>
        </div>
    }
}

/// One line of text.
#[component]
pub fn TextField(#[prop(into)] name: String, #[prop(into)] value: String, #[prop(into)] placeholder: String, #[prop(into)] label: String) -> impl IntoView {
    view! { <input class="gu-text-field" type="text" name=name value=value placeholder=placeholder aria-label=label maxlength="200" autocomplete="off" spellcheck="false"/> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "range_field", css: include_str!("range_field.css"), min: include_str!(concat!(env!("OUT_DIR"), "/range_field.min.css")) };
