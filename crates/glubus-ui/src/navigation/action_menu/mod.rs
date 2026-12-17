//! `ActionMenu`: one button that opens a short list of what a page can do, each a menu item. An entry can open a list of its own to its right.

use crate::ActionButton;
use crate::dom::while_mounted;
use crate::navigation::segmented::index_after_key;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// One entry of an [`ActionMenu`]: its words, what it does, and whether it is there now. An entry made with [`MenuAction::submenu`] does nothing itself: it opens
/// the list it holds.
#[derive(Clone, Debug)]
pub struct MenuAction {
    pub label: String,
    pub on_press: Callback<()>,
    pub shown: Signal<bool>,
    /// The entries opened to the right of this one.
    pub submenu: Option<Signal<Vec<MenuAction>>>,
    /// Shown but not pressable.
    pub disabled: bool,
    /// Called when the entry is pointed at, for what it has to fetch before its list is read.
    pub on_reveal: Option<Callback<()>>,
}

impl MenuAction {
    /// An entry that is always there.
    #[must_use]
    pub fn new(label: impl Into<String>, on_press: Callback<()>) -> Self {
        Self { label: label.into(), on_press, shown: Signal::stored(true), submenu: None, disabled: false, on_reveal: None }
    }

    /// An entry that opens `items` (which may change while the menu is on screen) to its right.
    #[must_use]
    pub fn submenu(label: impl Into<String>, items: impl Into<Signal<Vec<MenuAction>>>) -> Self {
        Self { submenu: Some(items.into()), ..Self::new(label, Callback::new(|()| {})) }
    }

    /// The entry is there only while `shown` is set.
    #[must_use]
    pub fn when(self, shown: impl Into<Signal<bool>>) -> Self {
        Self { shown: shown.into(), ..self }
    }

    /// The entry is shown greyed out and does nothing.
    #[must_use]
    pub fn disabled(self) -> Self {
        Self { disabled: true, ..self }
    }

    /// `on_reveal` runs when the entry is pointed at or its list opens.
    #[must_use]
    pub fn on_reveal(self, on_reveal: Callback<()>) -> Self {
        Self { on_reveal: Some(on_reveal), ..self }
    }
}

/// The entries of the menu `menu` itself holds (not those of the lists opened from it) that are on show, in order.
fn items_of(menu: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let selector = ":scope > .gu-amenu-item:not([hidden]), :scope > .gu-amenu-sub:not([hidden]) > .gu-amenu-item";
    let Ok(items) = menu.query_selector_all(selector) else { return Vec::new() };
    (0..items.length()).filter_map(|index| items.item(index)?.dyn_into().ok()).collect()
}

/// The button holds the focus again.
fn focus_button(root: &web_sys::Element) {
    let button = root.query_selector("button[aria-haspopup]").ok().flatten().and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}

/// Arrows, Home and End move between the entries of the menu the key was pressed in.
fn move_between(event: &leptos::ev::KeyboardEvent) {
    let Some(menu) = event.current_target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) else { return };
    let items = items_of(&menu);
    let at = items.iter().position(|item| item.matches(":focus").unwrap_or(false));
    let Some(to) = at.and_then(|at| index_after_key(&event.key(), at, items.len())) else { return };
    event.prevent_default();
    event.stop_propagation();
    if let Some(item) = items.get(to) {
        let _ = item.focus();
    }
}

/// The entries of one menu: each a button, or a button with a list that opens to its right. `close` shuts the whole menu once an entry has been chosen.
#[component]
fn MenuList(items: Vec<MenuAction>, close: Callback<()>) -> impl IntoView {
    items
        .into_iter()
        .map(|item| {
            let MenuAction { label, on_press, shown, submenu, disabled, on_reveal } = item;
            let reveal = move || {
                if let Some(on_reveal) = on_reveal {
                    on_reveal.run(());
                }
            };
            match submenu {
                None => view! {
                    <button
                        type="button"
                        class="gu-amenu-item"
                        role="menuitem"
                        tabindex="-1"
                        disabled=disabled
                        hidden=move || !shown.get()
                        on:click=move |_| {
                            close.run(());
                            on_press.run(());
                        }
                    >
                        {label}
                    </button>
                }
                .into_any(),
                Some(items) => {
                    let open = RwSignal::new(false);
                    let flip = RwSignal::new(false);
                    let fly = NodeRef::<leptos::html::Div>::new();
                    let parent = NodeRef::<leptos::html::Button>::new();
                    // Opened, the list goes to the other side when there is no room to the right.
                    Effect::new(move |_| {
                        if open.get() {
                            flip.set(false);
                            request_animation_frame(move || {
                                let width = web_sys::window().and_then(|window| window.inner_width().ok()).and_then(|width| width.as_f64());
                                if let (Some(fly), Some(width)) = (fly.get_untracked(), width) {
                                    flip.set(fly.get_bounding_client_rect().right() > width - 8.0);
                                }
                            });
                        }
                    });
                    view! {
                        <div
                            class="gu-amenu-sub"
                            hidden=move || !shown.get()
                            on:mouseenter=move |_| {
                                reveal();
                                open.set(true);
                            }
                            on:mouseleave=move |_| open.set(false)
                        >
                            <button
                                type="button"
                                class="gu-amenu-item gu-amenu-parent"
                                role="menuitem"
                                tabindex="-1"
                                aria-haspopup="menu"
                                aria-expanded=move || open.get().to_string()
                                node_ref=parent
                                on:click=move |_| {
                                    reveal();
                                    open.update(|open| *open = !*open);
                                }
                                on:keydown=move |event| {
                                    if event.key() == "ArrowRight" {
                                        event.prevent_default();
                                        event.stop_propagation();
                                        reveal();
                                        open.set(true);
                                        request_animation_frame(move || {
                                            if let Some(first) = fly.get_untracked().and_then(|fly| items_of(&fly).into_iter().next()) {
                                                let _ = first.focus();
                                            }
                                        });
                                    }
                                }
                            >
                                <span class="gu-amenu-label">{label}</span>
                                <span class="gu-amenu-caret" aria-hidden="true">
                                    "\u{25B8}"
                                </span>
                            </button>
                            <div
                                class="gu-amenu-fly"
                                class:gu-amenu-flip=move || flip.get()
                                role="menu"
                                hidden=move || !open.get()
                                node_ref=fly
                                on:keydown=move |event| {
                                    if event.key() == "ArrowLeft" {
                                        event.prevent_default();
                                        event.stop_propagation();
                                        open.set(false);
                                        if let Some(parent) = parent.get_untracked() {
                                            let _ = parent.focus();
                                        }
                                    } else {
                                        move_between(&event);
                                    }
                                }
                            >
                                {move || view! { <MenuList items=items.get() close/> }}
                            </div>
                        </div>
                    }
                    .into_any()
                }
            }
        })
        .collect_view()
}

/// `label` is on the button, `items` the entries. Choosing one closes the menu and does it. Arrows, Home and End move between the entries, Right opens the list of an
/// entry that has one and Left comes back, Escape closes the menu and gives the focus back to the button, and so does a press outside it.
#[component]
pub fn ActionMenu(#[prop(into)] label: String, items: Vec<MenuAction>) -> impl IntoView {
    let open = RwSignal::new(false);
    let root = NodeRef::<leptos::html::Div>::new();
    let panel = NodeRef::<leptos::html::Div>::new();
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
                if let Some(first) = panel.get_untracked().and_then(|panel| items_of(&panel).into_iter().next()) {
                    let _ = first.focus();
                }
            });
        }
    });
    let menu_label = label.clone();
    let toggle = Callback::new(move |()| open.update(|open| *open = !*open));
    let close_menu = Callback::new(move |()| close());
    view! {
        <div class="gu-amenu" node_ref=root>
            <ActionButton expanded=open on_press=toggle>{label}</ActionButton>
            <div class="gu-amenu-panel" role="menu" aria-label=menu_label hidden=move || !open.get() node_ref=panel on:keydown=move |event| move_between(&event)>
                <MenuList items close=close_menu/>
            </div>
        </div>
    }
}

crate::css::sheet!("action_menu");
