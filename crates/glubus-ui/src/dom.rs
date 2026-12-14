//! Small DOM helpers the components share.

use leptos::prelude::*;
use std::fmt;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::{JsCast, JsValue};

/// Calls a method of a DOM object by name (the Popover API's `showPopover` / `hidePopover`, which web-sys only offers behind its unstable flag).
pub fn call(target: &JsValue, method: &str) {
    if let Ok(function) = js_sys::Reflect::get(target, &JsValue::from_str(method))
        && let Some(function) = function.dyn_ref::<js_sys::Function>()
    {
        let _ = function.call0(target);
    }
}

/// Whether the Popover API shows `element` in the top layer.
pub fn popover_open(element: &web_sys::Element) -> bool {
    element.matches(":popover-open").unwrap_or(false)
}

/// The page's window.
///
/// # Panics
/// Outside a browser window (components only run there: on the server their effects and handlers never fire).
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

/// The viewport's `(width, height)` in CSS pixels.
pub(crate) fn viewport() -> (f64, f64) {
    let window = window();
    let size = |measure: Result<JsValue, JsValue>| measure.ok().and_then(|value| value.as_f64()).unwrap_or(0.0);
    (size(window.inner_width()), size(window.inner_height()))
}

/// Where a box `width` wide starts on the x axis: as near `wanted` as the viewport `view` allows, `margin` from each edge. A box wider than the viewport
/// keeps its left edge at `margin`.
pub(crate) fn clamp_x(wanted: f64, width: f64, view: f64, margin: f64) -> f64 {
    wanted.min(view - width - margin).max(margin)
}

/// Where a box `height` tall starts on the y axis, beside an anchor spanning `anchor_top..anchor_bottom`: under it, or over it when it does not fit under;
/// `gap` from the anchor, `margin` from the viewport's edges.
pub(crate) fn place_y(anchor_top: f64, anchor_bottom: f64, height: f64, view: f64, gap: f64, margin: f64) -> f64 {
    let below = anchor_bottom + gap;
    let top = if below + height > view - margin { anchor_top - gap - height } else { below };
    top.max(margin)
}

/// A listener on a DOM event target; dropping it removes the listener.
#[must_use = "the listener is removed when this is dropped"]
pub struct Listener<E: 'static> {
    target: web_sys::EventTarget,
    event: String,
    capture: bool,
    closure: Closure<dyn FnMut(E)>,
}

impl<E: 'static> fmt::Debug for Listener<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Listener").field("event", &self.event).field("capture", &self.capture).finish_non_exhaustive()
    }
}

impl<E: 'static> Drop for Listener<E> {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(&self.event, self.closure.as_ref().unchecked_ref(), self.capture);
    }
}

/// Attaches `handler` to `target` for `event`, until the returned [`Listener`] is dropped.
pub fn listen<E: FromWasmAbi + 'static>(target: &web_sys::EventTarget, event: &str, capture: bool, passive: bool, handler: impl FnMut(E) + 'static) -> Listener<E> {
    let closure = Closure::<dyn FnMut(E)>::new(handler);
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(capture);
    options.set_passive(passive);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(event, closure.as_ref().unchecked_ref(), &options);
    Listener { target: target.clone(), event: event.to_owned(), capture, closure }
}

#[cfg(test)]
mod tests {
    use super::{clamp_x, place_y};

    #[test]
    fn a_box_inside_the_viewport_stays_where_it_is_wanted() {
        assert_eq!(clamp_x(100.0, 50.0, 400.0, 8.0), 100.0);
    }

    #[test]
    fn a_box_is_pulled_in_from_either_edge() {
        assert_eq!(clamp_x(-30.0, 50.0, 400.0, 8.0), 8.0);
        assert_eq!(clamp_x(390.0, 50.0, 400.0, 8.0), 342.0);
    }

    #[test]
    fn a_box_wider_than_the_viewport_keeps_its_left_edge_visible() {
        assert_eq!(clamp_x(120.0, 500.0, 400.0, 8.0), 8.0);
    }

    #[test]
    fn a_box_goes_under_its_anchor_when_it_fits() {
        assert_eq!(place_y(100.0, 120.0, 40.0, 600.0, 6.0, 8.0), 126.0);
    }

    #[test]
    fn a_box_flips_over_its_anchor_when_it_does_not_fit_under() {
        assert_eq!(place_y(500.0, 520.0, 80.0, 600.0, 6.0, 8.0), 414.0);
    }

    #[test]
    fn a_flipped_box_does_not_leave_the_top_of_the_viewport() {
        assert_eq!(place_y(30.0, 50.0, 580.0, 600.0, 6.0, 8.0), 8.0);
    }
}
