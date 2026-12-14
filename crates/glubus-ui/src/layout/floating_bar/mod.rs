//! `FloatingBar` and `BarActions`: a bar of buttons over the top of a positioned box (the stage), that lets the pointer through between them.

use leptos::prelude::*;

/// The bar: its children at the left, `BarActions` at the right.
#[component]
pub fn FloatingBar(children: Children) -> impl IntoView {
    view! { <div class="gu-floatbar">{children()}</div> }
}

/// The group at the right end of the bar. On a phone the group's own buttons are in `phone` instead (an `ActionMenu`): the `Dropdown`s among them with `entry` set keep only their panels.
#[component]
pub fn BarActions(#[prop(into)] phone: ViewFn, children: Children) -> impl IntoView {
    view! {
        <div class="gu-floatbar-actions">
            {children()} <div class="gu-floatbar-phone">{phone.run()}</div>
        </div>
    }
}

crate::css::sheet!("floating_bar");
