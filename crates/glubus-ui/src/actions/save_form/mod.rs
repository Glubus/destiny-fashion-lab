//! `SaveForm`: the name, the "list it" choice and the save button of an outfit, with the problems the server found.

use crate::{ActionButton, ActionKind, NoteKind, PageNote};
use leptos::prelude::*;

/// What goes in `name` is the person's text, and `name_field` is the input, for the page to put the cursor in. Enter saves, like the button, once there is a name and nothing is saving; the button
/// is off then too. `problems` lists what the server refused, one line each; it shows nothing while it is empty.
#[component]
pub fn SaveForm(
    name: RwSignal<String>,
    listed: RwSignal<bool>,
    #[prop(into)] problems: Signal<Vec<String>>,
    #[prop(into)] saving: Signal<bool>,
    #[prop(optional)] name_field: NodeRef<leptos::html::Input>,
    on_save: Callback<()>,
) -> impl IntoView {
    let unnamed = move || name.get().trim().is_empty();
    view! {
        <input
            class="gu-save-name"
            type="text"
            maxlength="64"
            placeholder="Outfit name"
            aria-label="Outfit name"
            node_ref=name_field
            prop:value=move || name.get()
            on:input=move |e| name.set(event_target_value(&e))
            on:keydown=move |e| {
                if e.key() == "Enter" && !saving.get_untracked() && !name.get_untracked().trim().is_empty() {
                    on_save.run(());
                }
            }
        />
        <label class="gu-save-check">
            <input type="checkbox" prop:checked=move || listed.get() on:change=move |e| listed.set(event_target_checked(&e))/>
            "List in the gallery"
        </label>
        <ActionButton kind=ActionKind::Primary disabled=Signal::derive(move || saving.get() || unnamed()) on_press=on_save>
            {move || if saving.get() { "Saving…" } else { "Save outfit" }}
        </ActionButton>
        <Show when=unnamed>
            <PageNote kind=NoteKind::Small>"Name the outfit first."</PageNote>
        </Show>
        <ul class="gu-save-problems">{move || problems.get().into_iter().map(|problem| view! { <li>{problem}</li> }).collect_view()}</ul>
    }
}

crate::css::sheet!("save_form");
