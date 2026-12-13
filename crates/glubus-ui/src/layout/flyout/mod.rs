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
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            on_close.run(());
        }
    }));
    view! {
        <section class="gu-flyout" class:right=right aria-label=move || title.get()>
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

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "flyout", css: include_str!("flyout.css"), min: include_str!(concat!(env!("OUT_DIR"), "/flyout.min.css")) };
