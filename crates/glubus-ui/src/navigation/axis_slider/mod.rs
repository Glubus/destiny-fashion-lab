//! `AxisSlider`: one value on a range slider, named at the left and shown at the right; `AxisList` stacks them.

use leptos::prelude::*;

/// `value` is shown with `unit` after it. Moving the slider calls `on_input` with the new value, in whole steps of 1.
#[component]
pub fn AxisSlider(#[prop(into)] name: String, #[prop(into)] value: Signal<f32>, min: i16, max: i16, #[prop(into)] unit: String, on_input: Callback<f32>) -> impl IntoView {
    view! {
        <label class="gu-axis">
            <span class="gu-axis-name">{name}</span>
            <input
                type="range"
                min=min
                max=max
                step="1"
                prop:value=move || value.get().to_string()
                on:input=move |ev| {
                    if let Ok(parsed) = event_target_value(&ev).parse::<f32>() {
                        on_input.run(parsed);
                    }
                }
            />
            <span class="gu-axis-value">{move || format!("{}{unit}", value.get())}</span>
        </label>
    }
}

/// The sliders one under the other.
#[component]
pub fn AxisList(children: Children) -> impl IntoView {
    view! { <div class="gu-axes">{children()}</div> }
}

crate::css::sheet!("axis_slider");
