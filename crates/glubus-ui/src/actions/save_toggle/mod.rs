//! `SaveToggle`: a bookmark button that keeps or drops something for later, filled while it is kept.

use crate::{Icon, icon};
use leptos::prelude::*;

/// `saved` says whether it is kept now; `on_toggle` is called on a click and flips it (the page owns the state, the button only draws it). `what` completes its
/// name for a screen reader and a tooltip: "Save outfit" / "Remove outfit from saved".
#[component]
pub fn SaveToggle(#[prop(into)] saved: Signal<bool>, on_toggle: Callback<()>, #[prop(into)] what: String) -> impl IntoView {
    let label = Signal::derive(move || if saved.get() { format!("Remove {what} from saved") } else { format!("Save {what}") });
    view! {
        <button type="button" class="gu-save-toggle" aria-pressed=move || saved.get().to_string() aria-label=move || label.get() title=move || label.get() on:click=move |_| on_toggle.run(())>
            {icon(Icon::Bookmark, 18)}
        </button>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "save_toggle", css: include_str!("save_toggle.css"), min: include_str!(concat!(env!("OUT_DIR"), "/save_toggle.min.css")) };
