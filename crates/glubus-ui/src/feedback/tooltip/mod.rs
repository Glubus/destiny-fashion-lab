//! `use:tooltip`: names an icon-only control in the one shared bubble.

use crate::dom::{after, call, clear_timer, listen, popover_open, window};
use leptos::html::ElementType;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

mod bubble {
    //! The one tooltip element of `tooltip.ts`, in the top layer.
    use super::*;
    use std::cell::{Cell, RefCell};

    thread_local! {
        static TIP: RefCell<Option<web_sys::HtmlElement>> = const { RefCell::new(None) };
        static OWNER: RefCell<Option<web_sys::Element>> = const { RefCell::new(None) };
        static TIMER: Cell<i32> = const { Cell::new(0) };
    }

    fn element() -> web_sys::HtmlElement {
        TIP.with_borrow_mut(|tip| {
            tip.get_or_insert_with(|| {
                let document = window().document().expect("a window has a document");
                let tip: web_sys::HtmlElement = document.create_element("div").expect("a div can be created").unchecked_into();
                tip.set_class_name("pv-tooltip");
                let _ = tip.set_attribute("popover", "manual");
                let _ = tip.set_attribute("aria-hidden", "true");
                if let Some(body) = document.body() {
                    let _ = body.append_child(&tip);
                }
                listen::<web_sys::Event>(&window(), "scroll", true, true, |_| hide());
                listen::<web_sys::Event>(&window(), "resize", false, true, |_| hide());
                tip
            })
            .clone()
        })
    }

    pub fn owned_by(node: &web_sys::Element) -> bool {
        OWNER.with_borrow(|owner| owner.as_ref().is_none_or(|owner| owner == node))
    }

    pub fn hide() {
        clear_timer(TIMER.get());
        OWNER.set(None);
        TIP.with_borrow(|tip| {
            if let Some(tip) = tip
                && popover_open(tip)
            {
                call(tip, "hidePopover");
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
        let view_width = window().inner_width().ok().and_then(|width| width.as_f64()).unwrap_or(0.0);
        let view_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(0.0);
        let mut top = anchor.bottom() + 8.0;
        if top + size.height() > view_height - 4.0 {
            top = (anchor.top() - 8.0 - size.height()).max(4.0);
        }
        let left = (anchor.left() + anchor.width() / 2.0 - size.width() / 2.0).max(4.0).min((view_width - size.width() - 4.0).max(4.0));
        let style = web_sys::HtmlElement::style(&tip);
        let _ = style.set_property("left", &format!("{left}px"));
        let _ = style.set_property("top", &format!("{top}px"));
    }

    pub fn later(ms: i32, then: impl FnOnce() + 'static) {
        clear_timer(TIMER.get());
        TIMER.set(after(ms, then));
    }
}

/// `use:tooltip`: names an icon-only control in the shared bubble, after a short delay on hover and at once on keyboard focus.
pub fn tooltip<E>(node: NodeRef<E>, text: Signal<String>)
where
    E: ElementType,
    E::Output: JsCast + Clone + 'static,
{
    Effect::new(move |attached: Option<bool>| {
        if attached == Some(true) {
            return true;
        }
        let Some(element) = node.get() else { return false };
        let element: web_sys::HtmlElement = element.unchecked_into();
        let shown = element.clone();
        listen::<web_sys::Event>(&element, "pointerenter", false, true, move |_| {
            let shown = shown.clone();
            bubble::later(350, move || {
                let text = text.try_get_untracked().unwrap_or_default();
                if shown.is_connected() && !text.is_empty() {
                    bubble::show(&shown, &text);
                }
            });
        });
        let focused = element.clone();
        listen::<web_sys::Event>(&element, "focus", false, true, move |_| {
            let text = text.try_get_untracked().unwrap_or_default();
            if !text.is_empty() && focused.matches(":focus-visible").unwrap_or(false) {
                bubble::show(&focused, &text);
            }
        });
        for event in ["pointerleave", "pointerdown", "blur", "keydown"] {
            let left = element.clone();
            listen::<web_sys::Event>(&element, event, false, true, move |_| {
                if bubble::owned_by(&left) {
                    bubble::hide();
                }
            });
        }
        true
    });
}
