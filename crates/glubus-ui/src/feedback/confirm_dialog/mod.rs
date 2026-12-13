//! `ConfirmDialog`: a question over the page that must be answered before going on, for what cannot be undone.

use crate::dom::while_mounted;
use leptos::ev;
use leptos::prelude::*;

/// Draw it while the question is open. `message` is the question; `confirm` labels the button that goes ahead (it is the red one), `busy` disables both while
/// that happens. Escape, the backdrop and "Cancel" all call `on_cancel`.
#[component]
pub fn ConfirmDialog(
    #[prop(into)] message: Signal<String>,
    #[prop(into)] confirm: String,
    #[prop(optional, into)] busy: Signal<bool>,
    on_confirm: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            on_cancel.run(());
        }
    }));
    view! {
        <div class="gu-confirm" on:click=move |_| on_cancel.run(())>
            <div class="gu-confirm-box" role="alertdialog" aria-modal="true" aria-label=move || message.get() on:click=move |event| event.stop_propagation()>
                <p>{move || message.get()}</p>
                <div class="gu-confirm-actions">
                    <button type="button" class="gu-confirm-cancel" autofocus disabled=move || busy.get() on:click=move |_| on_cancel.run(())>
                        "Cancel"
                    </button>
                    <button type="button" class="gu-confirm-go" disabled=move || busy.get() on:click=move |_| on_confirm.run(())>
                        {confirm}
                    </button>
                </div>
            </div>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet =
    crate::css::Sheet { name: "confirm_dialog", css: include_str!("confirm_dialog.css"), min: include_str!(concat!(env!("OUT_DIR"), "/confirm_dialog.min.css")) };
