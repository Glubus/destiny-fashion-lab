//! `FloatingBar`, `BarActions` and `BarPanel`: a bar of buttons over the top of a positioned box (the stage), that lets the pointer through between them.

use crate::dom::while_mounted;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// The bar: its children at the left, `BarActions` at the right.
#[component]
pub fn FloatingBar(children: Children) -> impl IntoView {
    view! { <div class="gu-floatbar">{children()}</div> }
}

/// The group at the right end of the bar.
#[component]
pub fn BarActions(children: Children) -> impl IntoView {
    view! { <div class="gu-floatbar-actions">{children()}</div> }
}

/// A panel with no button of its own (an `ActionMenu` entry opens it), hanging from the bar's right edge while `open` is set. A press outside it or Escape
/// closes it.
#[component]
pub fn BarPanel(open: RwSignal<bool>, children: ChildrenFn) -> impl IntoView {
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
        if open.get_untracked() && event.key() == "Escape" {
            open.set(false);
        }
    }));
    view! {
        <div class="gu-drop-panel gu-floatbar-panel" node_ref=root hidden=move || !open.get()>
            {children()}
        </div>
    }
}

crate::css::sheet!("floating_bar");
