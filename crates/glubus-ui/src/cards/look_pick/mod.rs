//! `LookPick`: a look as one pressable line of a list: a mark (`children`, a class glyph), its pieces as a `LookRow`, and a note.

use super::look_row::{LookIcon, LookRow};
use leptos::prelude::*;

/// `label` names the line for a screen reader; `note` is the small text at its end (when it was made).
#[component]
pub fn LookPick(pieces: Vec<LookIcon>, #[prop(into)] label: String, #[prop(into)] note: String, on_pick: Callback<()>, children: Children) -> impl IntoView {
    view! {
        <button type="button" class="gu-look-pick" aria-label=label on:click=move |_| on_pick.run(())>
            <span class="gu-look-pick-mark">{children()}</span>
            <LookRow pieces/>
            <span class="gu-look-pick-note">{note}</span>
        </button>
    }
}

crate::css::sheet!("look_pick");
