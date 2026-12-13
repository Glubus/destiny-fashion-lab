//! `SlotCard`: a slot of the outfit, its item's tile and name, and under it the small tiles that dress it.

use leptos::prelude::*;

/// `main` is the big tile, `minis` the small tiles under it and `lines` their names (`SlotLine`s), which a collapsed column hides with the item's name.
#[component]
pub fn SlotCard(
    #[prop(into)] label: String,
    #[prop(into)] name: Signal<String>,
    #[prop(optional, into)] active: Signal<bool>,
    #[prop(into)] main: ViewFn,
    #[prop(into)] minis: ViewFn,
    #[prop(into)] lines: ViewFn,
) -> impl IntoView {
    view! {
        <div class="gu-slot" class:active=move || active.get()>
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

/// One line under a slot card: what the small tile holds, or "None".
#[component]
pub fn SlotLine(#[prop(into)] label: String, #[prop(into)] value: Signal<Option<String>>) -> impl IntoView {
    view! {
        <span>
            <i>{label}</i>
            {move || match value.get() {
                Some(value) => value.into_any(),
                None => view! { <em>"None"</em> }.into_any(),
            }}
        </span>
    }
}

/// A muted line under a slot card's lines, cut with an ellipsis when it is too long; `title` has the full text.
#[component]
pub fn SlotNote(#[prop(into)] text: String, #[prop(into)] title: String) -> impl IntoView {
    view! { <span class="gu-slot-note" title=title>{text}</span> }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "slot_card", css: include_str!("slot_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/slot_card.min.css")) };
