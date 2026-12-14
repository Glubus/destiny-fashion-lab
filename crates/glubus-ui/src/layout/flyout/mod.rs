//! `Flyout`: a panel that opens beside a column, over the edge of what it sits in, to pick something.

use crate::dom::while_mounted;
use crate::{Icon, icon};
use leptos::ev;
use leptos::prelude::*;

/// Put it in a positioned parent. `lead` is a tile of what is chosen now, `right` opens it from the right edge instead of the left. Escape closes it too.
#[component]
pub fn Flyout(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] subtitle: MaybeProp<String>,
    #[prop(optional, into)] lead: ViewFn,
    #[prop(optional)] right: bool,
    /// Its distance from the top of the parent in pixels, 12 without it.
    #[prop(optional)]
    inset_top: Option<u16>,
    /// On a phone (`(max-width: 760px)`) it is a sheet over the bottom of the screen, under the top of the page.
    #[prop(optional)]
    sheet: bool,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            on_close.run(());
        }
    }));
    view! {
        <section
            class="gu-flyout"
            class:right=right
            class:sheet=sheet
            style=inset_top.map(|px| format!("--gu-fly-top:{px}px"))
            aria-label=move || title.get()
        >
            <div class="gu-fly-h">
                {lead.run()}
                <div class="gu-fly-title">
                    <b>{move || title.get()}</b>
                    {move || subtitle.get().map(|text| view! { <span>{text}</span> })}
                </div>
                <button type="button" class="gu-fly-close" aria-label="Close" on:click=move |_| on_close.run(())>
                    {icon(Icon::X, 16)}
                </button>
            </div>
            {children()}
        </section>
    }
}

crate::css::sheet!("flyout");
