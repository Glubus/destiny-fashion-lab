//! `ActionMenu`: one button that opens a short list of what a page can do, each a menu item. An entry can open a list of its own to its right.

use crate::ActionButton;
use crate::dom::while_mounted;
use crate::navigation::segmented::index_after_key;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// A small picture an entry shows in place of its words (which stay as its tooltip and accessible name): `image` over the optional `backdrop`, both full URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGlyph {
    pub image: String,
    pub backdrop: Option<String>,
    /// The words are shown beside the picture instead of only as its tooltip.
    pub named: bool,
}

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
    /// Shown instead of the label.
    pub glyph: Option<MenuGlyph>,
}

impl MenuAction {
    /// An entry that is always there.
    #[must_use]
    pub fn new(label: impl Into<String>, on_press: Callback<()>) -> Self {
        Self { label: label.into(), on_press, shown: Signal::stored(true), submenu: None, disabled: false, on_reveal: None, glyph: None }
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

    /// The entry shows `glyph` instead of its label.
    #[must_use]
    pub fn glyph(self, glyph: MenuGlyph) -> Self {
        Self { glyph: Some(glyph), ..self }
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
            let MenuAction { label, on_press, shown, submenu, disabled, on_reveal, glyph } = item;
            let title = glyph.is_some().then(|| label.clone());
            let face = match glyph {
                Some(MenuGlyph { image, backdrop, named }) => {
                    let picture = view! {
                        <span class="gu-amenu-glyph" style:background-image=backdrop.map(|url| format!("url({url})"))>
                            <img src=image alt="" decoding="async"/>
                        </span>
                    };
                    if named {
                        view! { <span class="gu-amenu-named">{picture}<span>{label}</span></span> }.into_any()
                    } else {
                        picture.into_any()
                    }
                }
                None => label.into_any(),
            };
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
                        title=title.clone()
                        aria-label=title
                        on:click=move |_| {
                            close.run(());
                            on_press.run(());
                        }
                    >
                        {face}
                    </button>
                }
                .into_any(),
                Some(items) => {
                    let open = RwSignal::new(false);
                    // Where the list sits on the window, once measured: it is fixed, so that the stage around the menu cannot cut it.
                    let at = RwSignal::new(None::<(f64, f64)>);
                    let fly = NodeRef::<leptos::html::Div>::new();
                    let sub = NodeRef::<leptos::html::Div>::new();
                    let parent = NodeRef::<leptos::html::Button>::new();
                    // Opened, the list goes to the right of its entry, or to its left when there is no room.
                    Effect::new(move |_| {
                        at.set(None);
                        if open.get() {
                            request_animation_frame(move || {
                                let Some(window) = web_sys::window() else { return };
                                let (Some(sub), Some(fly)) = (sub.get_untracked(), fly.get_untracked()) else { return };
                                let size = |value: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| value.ok().and_then(|value| value.as_f64());
                                let (Some(width), Some(height)) = (size(window.inner_width()), size(window.inner_height())) else { return };
                                let (entry, list) = (sub.get_bounding_client_rect(), fly.get_bounding_client_rect());
                                let right = entry.right() + 4.0;
                                let left = if right + list.width() > width - 8.0 { (entry.left() - 4.0 - list.width()).max(8.0) } else { right };
                                let top = (entry.top() - 7.0).min(height - 8.0 - list.height()).max(8.0);
                                at.set(Some((left, top)));
                            });
                        }
                    });
                    view! {
                        <div
                            class="gu-amenu-sub"
                            node_ref=sub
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
                                title=title.clone()
                                aria-label=title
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
                                <span class="gu-amenu-label">{face}</span>
                                <span class="gu-amenu-caret" aria-hidden="true">
                                    "\u{25B8}"
                                </span>
                            </button>
                            <div
                                class="gu-amenu-fly"
                                style:visibility=move || if at.get().is_some() { "visible" } else { "hidden" }
                                style:left=move || at.get().map(|(left, _)| format!("{left}px"))
                                style:top=move || at.get().map(|(_, top)| format!("{top}px"))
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
