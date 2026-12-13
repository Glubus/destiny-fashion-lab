//! Small DOM helpers the components share.

use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

/// Calls a method of a DOM object by name (the Popover API's `showPopover` / `hidePopover`, which web-sys only offers behind its unstable flag).
pub fn call(target: &JsValue, method: &str) {
    if let Ok(function) = js_sys::Reflect::get(target, &JsValue::from_str(method))
        && let Some(function) = function.dyn_ref::<js_sys::Function>()
    {
        let _ = function.call0(target);
    }
}

pub fn popover_open(element: &web_sys::Element) -> bool {
    element.matches(":popover-open").unwrap_or(false)
}

pub fn window() -> web_sys::Window {
    web_sys::window().expect("the page runs in a window")
}

/// Runs `then` after `ms` milliseconds; the timer's handle, for `clear_timer`.
pub fn after(ms: i32, then: impl FnOnce() + 'static) -> i32 {
    let callback = wasm_bindgen::closure::Closure::once_into_js(then);
    window().set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), ms).unwrap_or(0)
}

pub fn clear_timer(handle: i32) {
    window().clear_timeout_with_handle(handle);
}

/// A window listener that lives as long as the component that set it (a closed bubble must stop hearing presses).
pub(crate) fn while_mounted(handle: WindowListenerHandle) {
    on_cleanup(move || handle.remove());
}

/// Attaches `handler` to `target` for `event`, kept for the page's life (the score page is the whole document: nothing to detach).
pub fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, event: &str, capture: bool, passive: bool, handler: impl FnMut(E) + 'static) {
    let closure = wasm_bindgen::closure::Closure::<dyn FnMut(E)>::new(handler);
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(capture);
    options.set_passive(passive);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(event, closure.as_ref().unchecked_ref(), &options);
    closure.forget();
}
