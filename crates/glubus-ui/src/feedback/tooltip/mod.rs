//! `tooltip`: names an icon-only control in the one shared bubble.

use crate::dom::{Listener, after, call, clamp_x, clear_timer, listen, place_y, popover_open, viewport, window};
use leptos::html::ElementType;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::JsCast;

mod bubble {
    //! The one tooltip element every `tooltip` shares, in the top layer.
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The shared element and the page-wide listeners that hide it; made on the first tooltip and kept for the page's life.
    struct Bubble {
        element: web_sys::HtmlElement,
        _hide_on: [Listener<web_sys::Event>; 2],
    }

    thread_local! {
        static TIP: RefCell<Option<Bubble>> = const { RefCell::new(None) };
        static OWNER: RefCell<Option<web_sys::Element>> = const { RefCell::new(None) };
        static TIMER: Cell<i32> = const { Cell::new(0) };
    }

    fn create() -> Bubble {
        let document = window().document().expect("a window has a document");
        let element: web_sys::HtmlElement = document.create_element("div").expect("a div can be created").unchecked_into();
        element.set_class_name("pv-tooltip");
        let _ = element.set_attribute("popover", "manual");
        let _ = element.set_attribute("aria-hidden", "true");
        if let Some(body) = document.body() {
            let _ = body.append_child(&element);
        }
        let hide_on = [listen(&window(), "scroll", true, true, |_| hide()), listen(&window(), "resize", false, true, |_| hide())];
        Bubble { element, _hide_on: hide_on }
    }

    fn element() -> web_sys::HtmlElement {
        TIP.with_borrow_mut(|tip| tip.get_or_insert_with(create).element.clone())
    }

    pub fn owned_by(node: &web_sys::Element) -> bool {
        OWNER.with_borrow(|owner| owner.as_ref().is_none_or(|owner| owner == node))
    }

    /// Hides the bubble if it is showing for `node`, which is going away.
    pub fn release(node: &web_sys::Element) {
        if OWNER.with_borrow(|owner| owner.as_ref() == Some(node)) {
            hide();
        }
    }

    pub fn hide() {
        clear_timer(TIMER.get());
        OWNER.set(None);
        TIP.with_borrow(|tip| {
            if let Some(Bubble { element, .. }) = tip
                && popover_open(element)
            {
                call(element, "hidePopover");
            }
        });
    }

    pub fn show(node: &web_sys::HtmlElement, text: &str) {
        let tip = element();
        tip.set_text_content(Some(text));
        OWNER.set(Some(node.clone().into()));
        if !popover_open(&tip) {
            call(&tip, "showPopover");
        }
        let (anchor, size) = (node.get_bounding_client_rect(), tip.get_bounding_client_rect());
        let (view_width, view_height) = viewport();
        let top = place_y(anchor.top(), anchor.bottom(), size.height(), view_height, 8.0, 4.0);
        let left = clamp_x(anchor.left() + anchor.width() / 2.0 - size.width() / 2.0, size.width(), view_width, 4.0);
        let style = web_sys::HtmlElement::style(&tip);
        let _ = style.set_property("left", &format!("{left}px"));
        let _ = style.set_property("top", &format!("{top}px"));
    }

    pub fn later(ms: i32, then: impl FnOnce() + 'static) {
        clear_timer(TIMER.get());
        TIMER.set(after(ms, then));
    }
}

/// `tooltip(node, text)`: names an icon-only control in the shared bubble, after a short delay on hover and at once on keyboard focus. The control's listeners go
/// with the component that called it.
pub fn tooltip<E>(node: NodeRef<E>, text: Signal<String>)
where
    E: ElementType,
    E::Output: JsCast + Clone + 'static,
{
    Effect::new(move |_| {
        let Some(element) = node.get() else { return };
        let element: web_sys::HtmlElement = element.unchecked_into();
        let mounted = SendWrapper::new((element.clone(), listeners(element, text)));
        on_cleanup(move || {
            let (element, listeners) = mounted.take();
            drop(listeners);
            bubble::release(&element);
        });
    });
}

/// What the control hears: the pointer or the keyboard focus arriving, then whatever should hide the bubble again.
fn listeners(element: web_sys::HtmlElement, text: Signal<String>) -> Vec<Listener<web_sys::Event>> {
    let shown = element.clone();
    let mut heard = vec![listen(&element, "pointerenter", false, true, move |_| {
        let shown = shown.clone();
        bubble::later(350, move || {
            let text = text.try_get_untracked().unwrap_or_default();
            if shown.is_connected() && !text.is_empty() {
                bubble::show(&shown, &text);
            }
        });
    })];
    let focused = element.clone();
    heard.push(listen(&element, "focus", false, true, move |_| {
        let text = text.try_get_untracked().unwrap_or_default();
        if !text.is_empty() && focused.matches(":focus-visible").unwrap_or(false) {
            bubble::show(&focused, &text);
        }
    }));
    for event in ["pointerleave", "pointerdown", "blur", "keydown"] {
        let left = element.clone();
        heard.push(listen(&element, event, false, true, move |_| {
            if bubble::owned_by(&left) {
                bubble::hide();
            }
        }));
    }
    heard
}
