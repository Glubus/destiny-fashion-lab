//! `SlotCard`: a slot of the outfit, its item's tile and name, and under it the small tiles that dress it.

use crate::{Icon, icon};
use leptos::prelude::*;

/// `main` is the big tile, `minis` the small tiles under it and `lines` their names (`SlotLine`s), which a collapsed column hides with the item's name.
#[component]
pub fn SlotCard(
    #[prop(into)] label: String,
    #[prop(into)] name: Signal<String>,
    #[prop(optional, into)] active: Signal<bool>,
    /// In a column, the card takes its share of the height, at most 150 px (on a phone it keeps its own).
    #[prop(optional)]
    fill: bool,
    #[prop(into)] main: ViewFn,
    #[prop(into)] minis: ViewFn,
    #[prop(into)] lines: ViewFn,
    /// In the top right corner, as a `SlotLock` for the whole slot.
    #[prop(optional, into)]
    corner: Option<ViewFn>,
) -> impl IntoView {
    let has_corner = corner.is_some();
    view! {
        <div class="gu-slot" class:active=move || active.get() class:fill=fill class:has-corner=has_corner>
            {corner.map(|corner| view! { <div class="gu-slot-corner">{corner.run()}</div> })}
            <div class="gu-slot-main">{main.run()}</div>
            <div class="gu-slot-meta">
                <span class="gu-slot-k">{label}</span>
                <b>{move || name.get()}</b>
            </div>
            <div class="gu-slot-mini">{minis.run()}</div>
            <div class="gu-slot-lines">{lines.run()}</div>
        </div>
    }
}

/// One line under a slot card: what the small tile holds, or "None". `lock` leads it.
#[component]
pub fn SlotLine(#[prop(into)] label: String, #[prop(into)] value: Signal<Option<String>>, #[prop(optional, into)] lock: Option<ViewFn>) -> impl IntoView {
    view! {
        <span>
            {lock.map(|lock| lock.run())}
            <i>{label}</i>
            {move || match value.get() {
                Some(value) => value.into_any(),
                None => view! { <em>"None"</em> }.into_any(),
            }}
        </span>
    }
}

/// A padlock that keeps something as it is; `label` says what, for a screen reader and a tooltip.
#[component]
pub fn SlotLock(#[prop(into)] label: String, #[prop(into)] on: Signal<bool>, on_toggle: Callback<()>) -> impl IntoView {
    view! {
        <button
            type="button"
            class="gu-slot-lock"
            aria-label=label.clone()
            title=label
            aria-pressed=move || on.get().to_string()
            on:click=move |_| on_toggle.run(())
        >
            {move || icon(if on.get() { Icon::Lock } else { Icon::LockOpen }, 13)}
        </button>
    }
}

crate::css::sheet!("slot_card");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;
