//! `FilterMenu`: a round button that opens a small panel of a list's filters beside it, the count of the filters on in a badge.

use crate::dom::{call, clamp_x, popover_open, viewport, while_mounted};
use crate::{Icon, icon};
use leptos::ev;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

/// Space between the button and the panel, and between the panel and the window's edges.
const GAP: f64 = 8.0;
const EDGE: f64 = 12.0;

/// Where the panel (`width` × `height`) goes, as its left and top: right of the button (`left`, `top`, `right`, `bottom`), level with it, when the window
/// (`view_width` × `view_height`) has the room; else under the button, its right edge under the button's (a phone, a button at the window's edge).
fn place(button: [f64; 4], (width, height): (f64, f64), (view_width, view_height): (f64, f64)) -> (f64, f64) {
    let [_, top, right, bottom] = button;
    let (x, y) = if right + GAP + width <= view_width - EDGE { (right + GAP, top - GAP) } else { (clamp_x(right - width, width, view_width, EDGE), bottom + GAP) };
    (x, y.min(view_height - height - EDGE).max(EDGE))
}

/// `active` is how many filters are on: the button is lit and shows it. `children` are the filters, in a panel in the top layer (nothing clips it). With
/// `on_clear`, a "Clear filters" button under them while one is on. Escape, the button again, a press outside or a resize close the panel.
#[component]
pub fn FilterMenu(#[prop(into)] active: Signal<usize>, #[prop(optional)] on_clear: Option<Callback<()>>, children: ChildrenFn) -> impl IntoView {
    let open = RwSignal::new(false);
    let lit = Memo::new(move |_| active.get() > 0);
    let root = NodeRef::<leptos::html::Div>::new();
    let button = NodeRef::<leptos::html::Button>::new();
    let panel = NodeRef::<leptos::html::Div>::new();
    let close = move || {
        open.set(false);
        if let Some(panel) = panel.get_untracked()
            && popover_open(&panel)
        {
            call(&panel, "hidePopover");
        }
    };
    let toggle = move || {
        let (Some(button), Some(panel)) = (button.get_untracked(), panel.get_untracked()) else { return };
        if open.get_untracked() {
            close();
            return;
        }
        open.set(true);
        call(&panel, "showPopover");
        let (at, size) = (button.get_bounding_client_rect(), panel.get_bounding_client_rect());
        let (left, top) = place([at.left(), at.top(), at.right(), at.bottom()], (size.width(), size.height()), viewport());
        let style = web_sys::HtmlElement::style(&panel);
        let _ = style.set_property("left", &format!("{left}px"));
        let _ = style.set_property("top", &format!("{top}px"));
    };
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" && open.get_untracked() {
            close();
        }
    }));
    while_mounted(window_event_listener(ev::pointerdown, move |event| {
        let inside = root.get_untracked().zip(event.target()).is_some_and(|(root, target)| root.contains(target.dyn_ref::<web_sys::Node>()));
        if !inside && open.get_untracked() {
            close();
        }
    }));
    while_mounted(window_event_listener(ev::resize, move |_| close()));
    let label = move || match active.get() {
        0 => "Filters".to_owned(),
        on => format!("Filters, {on} on"),
    };
    view! {
        <div class="gu-fmenu" node_ref=root>
            <button
                type="button"
                class="gu-fmenu-button"
                class:gu-fmenu-on=lit
                node_ref=button
                aria-label=label
                aria-expanded=move || open.get().to_string()
                aria-haspopup="dialog"
                on:click=move |_| toggle()
            >
                {icon(Icon::SlidersHorizontal, 16)}
                {move || lit.get().then(|| view! { <span class="gu-fmenu-count" aria-hidden="true">{active.get()}</span> })}
            </button>
            <div class="gu-fmenu-panel" role="dialog" aria-label="Filters" popover="manual" node_ref=panel>
                {children()}
                {move || {
                    on_clear
                        .filter(|_| lit.get())
                        .map(|clear| view! { <button type="button" class="gu-fmenu-clear" on:click=move |_| clear.run(())>"Clear filters"</button> })
                }}
            </div>
        </div>
    }
}

crate::css::sheet!("filter_menu");

#[cfg(test)]
mod tests {
    use super::place;

    const VIEW: (f64, f64) = (1366.0, 768.0);

    #[test]
    fn the_panel_opens_right_of_the_button_when_there_is_room() {
        assert_eq!(place([800.0, 260.0, 830.0, 290.0], (260.0, 170.0), VIEW), (838.0, 252.0));
    }

    #[test]
    fn without_room_on_the_right_it_hangs_under_the_button() {
        // A phone: the button near the right edge.
        assert_eq!(place([330.0, 300.0, 370.0, 340.0], (300.0, 200.0), (390.0, 844.0)), (70.0, 348.0));
    }

    #[test]
    fn it_stays_inside_the_window() {
        let (_, top) = place([800.0, 700.0, 830.0, 730.0], (260.0, 170.0), VIEW);
        assert_eq!(top, 768.0 - 170.0 - 12.0);
    }
}

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn the_button_names_the_filters_on_and_the_panel_starts_closed() {
        let page = html(|| view! { <FilterMenu active=2_usize on_clear=Callback::new(|()| ())>"Effect"</FilterMenu> });
        assert!(page.contains(r#"aria-label="Filters, 2 on""#), "{page}");
        assert!(page.contains(r#"aria-expanded="false""#), "{page}");
        assert!(page.contains(r#"popover="manual""#), "{page}");
        assert!(page.contains("Clear filters"), "{page}");
    }

    #[test]
    fn with_no_filter_on_there_is_no_count_nor_clear() {
        let page = html(|| view! { <FilterMenu active=0_usize on_clear=Callback::new(|()| ())>"Effect"</FilterMenu> });
        assert!(page.contains(r#"aria-label="Filters""#), "{page}");
        assert!(!page.contains("gu-fmenu-count"), "{page}");
        assert!(!page.contains("Clear filters"), "{page}");
    }
}
