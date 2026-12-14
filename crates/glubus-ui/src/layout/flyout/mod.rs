//! `Flyout`: a panel that opens beside a column, over the edge of what it sits in, to pick something.

use crate::dom::while_mounted;
use crate::feedback::tooltip::name_tip;
use crate::{Icon, icon};
use leptos::ev;
use leptos::prelude::*;

/// A round button in a [`Flyout`]'s header, beside its close button: `label` names it (for a screen reader, and in the page's bubble on hover).
#[derive(Debug, Clone)]
pub struct FlyoutAction {
    pub label: String,
    pub icon: Icon,
    pub on_press: Callback<()>,
    /// While set, the button rests: it cannot be pressed and its icon turns (a draw being made).
    pub busy: Signal<bool>,
}

/// Put it in a positioned parent. `lead` is a tile of what is chosen now, `right` opens it from the right edge instead of the left. Escape closes it too.
#[component]
pub fn Flyout(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] subtitle: MaybeProp<String>,
    #[prop(optional, into)] lead: ViewFn,
    #[prop(optional)] right: bool,
    /// A button in the header, before the close button.
    #[prop(optional_no_strip)]
    action: Option<FlyoutAction>,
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
                {action.map(|FlyoutAction { label, icon: which, on_press, busy }| {
                    view! {
                        <button
                            type="button"
                            class="gu-fly-tool"
                            aria-label=label.clone()
                            aria-busy=move || busy.get().to_string()
                            disabled=move || busy.get()
                            on:click=move |_| on_press.run(())
                            use:name_tip=label
                        >
                            {icon(which, 16)}
                        </button>
                    }
                })}
                <button type="button" class="gu-fly-close" aria-label="Close" on:click=move |_| on_close.run(())>
                    {icon(Icon::X, 16)}
                </button>
            </div>
            {children()}
        </section>
    }
}

crate::css::sheet!("flyout");
