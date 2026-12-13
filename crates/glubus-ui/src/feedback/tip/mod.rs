//! `Tip` and `InfoTip`: a bubble on hover and on focus.

use crate::dom::{after, call, clear_timer, popover_open, while_mounted, window};
use leptos::ev;
use leptos::prelude::*;

/// The shape of the (i) (a literal `inner_html` on an otherwise static element is written as a plain attribute by the view macro).
const INFO_ICON: &str =
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2" /><path d="M12 11v6M12 7.5v.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none" />"#;

/// `Tip` of `browse-ui`: a bubble on hover and on focus (CSS), or in the top layer (`float`, placed from the trigger) for a trigger inside something that clips.
#[component]
pub fn Tip(
    #[prop(into)] text: String,
    #[prop(into)] id: String,
    #[prop(default = "center")] align: &'static str,
    #[prop(optional)] float: bool,
    #[prop(optional)] body: Option<ViewFn>,
    children: Children,
) -> impl IntoView {
    let dismissed = RwSignal::new(false);
    let closing = RwSignal::new(0i32);
    let anchor = NodeRef::<leptos::html::Span>::new();
    let bubble = NodeRef::<leptos::html::Span>::new();
    let open = move || {
        dismissed.set(false);
        clear_timer(closing.get_untracked());
        let (Some(anchor), Some(bubble)) = (anchor.get_untracked(), bubble.get_untracked()) else { return };
        if !float || popover_open(&bubble) {
            return;
        }
        call(&bubble, "showPopover");
        let (at, size) = (anchor.get_bounding_client_rect(), bubble.get_bounding_client_rect());
        let view_width = window().inner_width().ok().and_then(|width| width.as_f64()).unwrap_or(0.0);
        let view_height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(0.0);
        let top = if at.bottom() + 6.0 + size.height() > view_height - 8.0 { at.top() - 6.0 - size.height() } else { at.bottom() + 6.0 };
        let wanted = match align {
            "start" => at.left(),
            "end" => at.right() - size.width(),
            _ => at.left() + at.width() / 2.0 - size.width() / 2.0,
        };
        let style = web_sys::HtmlElement::style(&bubble);
        let _ = style.set_property("top", &format!("{}px", top.max(8.0)));
        let _ = style.set_property("left", &format!("{}px", wanted.max(8.0).min(view_width - size.width() - 8.0)));
    };
    let close = move |now: bool| {
        if !float {
            return;
        }
        clear_timer(closing.get_untracked());
        let hide = move || {
            if let Some(bubble) = bubble.get_untracked()
                && popover_open(&bubble)
            {
                call(&bubble, "hidePopover");
            }
        };
        if now {
            hide();
        } else {
            closing.set(after(120, hide));
        }
    };
    while_mounted(window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            dismissed.set(true);
            close(true);
        }
    }));
    let content = match body {
        Some(body) => view! { <span class="sr-only">{text}</span><span aria-hidden="true">{body.run()}</span> }.into_any(),
        None => text.into_any(),
    };
    view! {
        <span class="tip" class:dismissed=move || dismissed.get() data-side="bottom" data-align=align data-float=float.then_some("") node_ref=anchor
            on:mouseenter=move |_| open() on:focusin=move |_| open() on:mouseleave=move |_| close(false) on:focusout=move |_| close(false)>
            {children()}
            <span role="tooltip" id=id class="tip-bubble" popover=float.then_some("manual") node_ref=bubble
                on:mouseenter=move |_| clear_timer(closing.get_untracked()) on:mouseleave=move |_| close(false)>{content}</span>
        </span>
    }
}

/// `InfoTip`: a small (i) whose name says what it explains.
#[component]
pub fn InfoTip(#[prop(into)] label: String, #[prop(into)] text: String, #[prop(into)] id: String) -> impl IntoView {
    let described = id.clone();
    view! {
        <Tip text id>
            <button type="button" class="info-btn" aria-label=label aria-describedby=described>
                <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" focusable="false" inner_html=INFO_ICON></svg>
            </button>
        </Tip>
    }
}
