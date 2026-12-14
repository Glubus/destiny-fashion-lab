//! `ActionMenu`: one button that opens a short list of what a page can do, each a menu item.

use crate::dom::while_mounted;
use crate::navigation::segmented::index_after_key;
use crate::{ActionButton, ActionKind};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// One entry of an [`ActionMenu`]: its words, what it does, and whether it is there now.
#[derive(Clone, Debug)]
pub struct MenuAction {
    pub label: String,
    pub on_press: Callback<()>,
    pub shown: Signal<bool>,
}

impl MenuAction {
    /// An entry that is always there.
    #[must_use]
    pub fn new(label: impl Into<String>, on_press: Callback<()>) -> Self {
        Self { label: label.into(), on_press, shown: Signal::stored(true) }
    }

    /// The entry is there only while `shown` is set.
    #[must_use]
    pub fn when(self, shown: impl Into<Signal<bool>>) -> Self {
        Self { shown: shown.into(), ..self }
    }
}

/// The menu items on show, in order.
fn items_of(root: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(items) = root.query_selector_all(".gu-amenu-item:not([hidden])") else { return Vec::new() };
    (0..items.length()).filter_map(|index| items.item(index)?.dyn_into().ok()).collect()
}

/// The button holds the focus again.
fn focus_button(root: &web_sys::Element) {
    let button = root.query_selector("button[aria-haspopup]").ok().flatten().and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}

/// `label` is on the button, `items` the entries. Choosing one closes the menu and does it. Arrows, Home and End move between the entries, Escape closes the menu
/// and gives the focus back to the button, and so does a press outside it.
#[component]
pub fn ActionMenu(#[prop(into)] label: String, items: Vec<MenuAction>) -> impl IntoView {
    let open = RwSignal::new(false);
    let root = NodeRef::<leptos::html::Div>::new();
    let close = move || {
        open.set(false);
        if let Some(root) = root.get_untracked() {
            focus_button(&root);
        }
    };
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
        if open.get_untracked() && event.key() == "Escape" {
            close();
        }
    }));
    // Opened, the menu holds the focus: its first entry.
    Effect::new(move |_| {
        if open.get() {
            request_animation_frame(move || {
                if let Some(first) = root.get_untracked().and_then(|root| items_of(&root).into_iter().next()) {
                    let _ = first.focus();
                }
            });
        }
    });
    let on_keydown = move |event: leptos::ev::KeyboardEvent| {
        let Some(root) = root.get_untracked() else { return };
        let items = items_of(&root);
        let at = items.iter().position(|item| item.matches(":focus").unwrap_or(false));
        let Some(to) = at.and_then(|at| index_after_key(&event.key(), at, items.len())) else { return };
        event.prevent_default();
        if let Some(item) = items.get(to) {
            let _ = item.focus();
        }
    };
    let menu_label = label.clone();
    view! {
        <div class="gu-amenu" node_ref=root>
            <ActionButton
                kind=ActionKind::Primary
                expanded=open
                on_press=Callback::new(move |()| open.update(|open| *open = !*open))
            >
                {label}
            </ActionButton>
            <div class="gu-amenu-panel" role="menu" aria-label=menu_label hidden=move || !open.get() on:keydown=on_keydown>
                {items
                    .into_iter()
                    .map(|item| {
                        let MenuAction { label, on_press, shown } = item;
                        view! {
                            <button
                                type="button"
                                class="gu-amenu-item"
                                role="menuitem"
                                tabindex="-1"
                                hidden=move || !shown.get()
                                on:click=move |_| {
                                    close();
                                    on_press.run(());
                                }
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

crate::css::sheet!("action_menu");
