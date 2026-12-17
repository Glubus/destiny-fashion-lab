//! `LikeButton`: the heart of an outfit and how many people like it.

use crate::{Icon, icon};
use leptos::prelude::*;

/// `liked` fills the heart; `count` is what the outfit has. `on_toggle` is
/// called on a press and the page flips the heart: the button only draws what
/// it is told.
#[component]
pub fn LikeButton(#[prop(into)] liked: Signal<bool>, #[prop(into)] count: Signal<u64>, on_toggle: Callback<()>) -> impl IntoView {
    let label = Signal::derive(move || {
        let count = count.get();
        let noun = if count == 1 { "like" } else { "likes" };
        if liked.get() { format!("Take back your like ({count} {noun})") } else { format!("Like this outfit ({count} {noun})") }
    });
    view! {
        <button
            type="button"
            class="gu-like"
            aria-pressed=move || liked.get().to_string()
            aria-label=move || label.get()
            title=move || label.get()
            on:click=move |_| on_toggle.run(())
        >
            {icon(Icon::Heart, 18)}
            <span class="gu-like-count">{move || count.get()}</span>
        </button>
    }
}

crate::css::sheet!("like_button");
