//! `ChartPopover`: a bubble in the top layer beside a point.

use crate::dom::{call, while_mounted, window};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// `ChartPopover`: a bubble in the top layer beside an anchor point, closed by a press outside it, Escape or a resize.
#[component]
pub fn ChartPopover(
    #[prop(into)] id: String,
    anchor: Signal<(f64, f64)>,
    #[prop(default = 280.0)] width: f64,
    #[prop(optional)] passive: bool,
    #[prop(optional, into)] class: String,
    /// The control that opened it: a press on it is not "outside".
    #[prop(optional, into)]
    origin: Option<String>,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    let panel = NodeRef::<leptos::html::Div>::new();
    let origin_element = move || origin.as_deref().and_then(|id| window().document().and_then(|document| document.get_element_by_id(id)));
    let origin_outside = origin_element.clone();
    Effect::new(move |_| {
        if let Some(panel) = panel.get() {
            call(&panel, "showPopover");
        }
    });
    while_mounted(window_event_listener(ev::pointerdown, move |event| {
        let (Some(panel), Some(target)) = (panel.get_untracked(), event.target().and_then(|target| target.dyn_into::<web_sys::Node>().ok())) else { return };
        if !panel.contains(Some(&target)) && !origin_outside().is_some_and(|origin| origin.contains(Some(&target))) {
            on_close.run(());
        }
    }));
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() != "Escape" {
            return;
        }
        event.prevent_default();
        if let (Some(panel), Some(origin)) = (panel.get_untracked(), origin_element())
            && panel.contains(window().document().and_then(|document| document.active_element()).map(web_sys::Node::from).as_ref())
            && let Ok(origin) = origin.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = origin.focus();
        }
        on_close.run(());
    }));
    while_mounted(window_event_listener(ev::resize, move |_| on_close.run(())));
    Effect::new(move |_| {
        let (x, y) = anchor.get();
        let Some(panel) = panel.get() else { return };
        let view_width = window().inner_width().ok().and_then(|width| width.as_f64()).unwrap_or(0.0);
        let view_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(0.0);
        let size = width.min(view_width - 24.0);
        let (min_y, max_y) = (12.0, view_height - 12.0);
        let style = web_sys::HtmlElement::style(&panel);
        let _ = style.set_property("width", &format!("{size}px"));
        let _ = style.set_property("max-height", &format!("{}px", (max_y - min_y).max(0.0)));
        let height = panel.get_bounding_client_rect().height();
        let left = if x + size + 14.0 <= view_width - 12.0 { x + 14.0 } else { x - size - 14.0 };
        let top = if y - height - 14.0 >= min_y { y - height - 14.0 } else { y + 14.0 };
        let _ = style.set_property("left", &format!("{}px", left.min(view_width - size - 12.0).max(12.0)));
        let _ = style.set_property("top", &format!("{}px", top.min(max_y - height).max(min_y)));
    });
    view! {
        <div id=id class=format!("chart-popover {class}") class:passive=passive node_ref=panel popover="manual" role="tooltip">{children()}</div>
    }
}
