//! `UserMenu`: who is signed in, as a button that opens a panel under it.

use crate::dom::while_mounted;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// The button shows the first letter of `name`, then the name, and flips `open`; the children are the panel. A press outside the menu, or Escape, closes it.
/// The caller holds `open`, so what is in the panel can close it too. `links` (label, address) are full-width rows at the foot of the panel, above the action.
#[component]
pub fn UserMenu(
    #[prop(into)] name: String,
    open: RwSignal<bool>,
    /// The one action at the foot of the panel (sign out): its words and what it does.
    #[prop(optional, into)]
    action_label: Option<String>,
    #[prop(optional, into)] on_action: Option<Callback<()>>,
    #[prop(optional)] links: Vec<(String, String)>,
    /// A line above the children, in the panel's own type.
    #[prop(optional, into)]
    heading: Option<String>,
    children: Children,
) -> impl IntoView {
    let root = NodeRef::<leptos::html::Div>::new();
    while_mounted(window_event_listener(leptos::ev::pointerdown, move |event| {
        if !open.get_untracked() {
            return;
        }
        let (Some(root), Some(target)) = (root.get_untracked(), event.target().and_then(|target| target.dyn_into::<web_sys::Node>().ok())) else { return };
        if !root.contains(Some(&target)) {
            open.set(false);
        }
    }));
    while_mounted(window_event_listener(leptos::ev::keydown, move |event| {
        if event.key() == "Escape" {
            open.set(false);
        }
    }));
    let initial = name.chars().next().map_or_else(|| "?".to_owned(), |first| first.to_uppercase().collect());
    view! {
        <div class="gu-user" node_ref=root>
            <button type="button" class="gu-user-button" aria-haspopup="true" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|open| *open = !*open)>
                <span class="gu-user-initial" aria-hidden="true">{initial}</span>
                <span class="gu-user-name">{name}</span>
                <svg class="gu-user-chevron" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m6 9 6 6 6-6"/></svg>
            </button>
            <div class="gu-user-panel" hidden=move || !open.get()>
                {heading.map(|heading| view! { <h2 class="gu-user-heading">{heading}</h2> })}
                {children()}
                {(!links.is_empty()).then(|| view! {
                    <nav class="gu-user-links">
                        {links.into_iter().map(|(label, href)| view! {
                            <a class="gu-user-link" href=href>
                                <span>{label}</span>
                                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m9 6 6 6-6 6"/></svg>
                            </a>
                        }).collect_view()}
                    </nav>
                })}
                {action_label.zip(on_action).map(|(label, run)| view! { <button type="button" class="gu-user-action" on:click=move |_| run.run(())>{label}</button> })}
            </div>
        </div>
    }
}

crate::css::sheet!("user_menu");
