//! `Tip` and `InfoTip`: a bubble on hover and on focus.

use crate::dom::{after, call, clamp_x, clear_timer, place_y, popover_open, viewport, while_mounted};
use leptos::ev;
use leptos::prelude::*;

/// The shape of the (i) (a literal `inner_html` on an otherwise static element is written as a plain attribute by the view macro).
const INFO_ICON: &str =
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2" /><path d="M12 11v6M12 7.5v.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none" />"#;

/// Which edge of the trigger the bubble lines up with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Left edges together.
    Start,
    #[default]
    Center,
    /// Right edges together.
    End,
}

impl Align {
    /// The `data-align` value the stylesheet keys on.
    fn attribute(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }

    /// Where a bubble `width` wide starts, for a trigger spanning `left..right`.
    fn left(self, left: f64, right: f64, width: f64) -> f64 {
        match self {
            Self::Start => left,
            Self::Center => (left + right) / 2.0 - width / 2.0,
            Self::End => right - width,
        }
    }
}

/// A bubble on hover and on focus (CSS), or in the top layer (`float`, placed from the trigger) for a trigger inside something that clips.
#[component]
pub fn Tip(
    #[prop(into)] text: String,
    #[prop(into)] id: String,
    #[prop(optional)] align: Align,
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
        let (view_width, view_height) = viewport();
        let top = place_y(at.top(), at.bottom(), size.height(), view_height, 6.0, 8.0);
        let left = clamp_x(align.left(at.left(), at.right(), size.width()), size.width(), view_width, 8.0);
        let style = web_sys::HtmlElement::style(&bubble);
        let _ = style.set_property("top", &format!("{top}px"));
        let _ = style.set_property("left", &format!("{left}px"));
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
        <span class="tip" class:dismissed=move || dismissed.get() data-side="bottom" data-align=align.attribute() data-float=float.then_some("") node_ref=anchor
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

#[cfg(test)]
mod tests {
    use super::Align;

    #[test]
    fn a_bubble_lines_up_with_the_edge_the_align_names() {
        assert_eq!(Align::Start.left(100.0, 140.0, 80.0), 100.0);
        assert_eq!(Align::Center.left(100.0, 140.0, 80.0), 80.0);
        assert_eq!(Align::End.left(100.0, 140.0, 80.0), 60.0);
    }
}

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn the_bubble_is_a_tooltip_that_has_the_given_id() {
        let page = html(|| view! { <Tip text="Hello" id="hello-tip">"?"</Tip> });
        assert!(page.contains(r#"role="tooltip""#), "{page}");
        assert!(page.contains(r#"id="hello-tip""#), "{page}");
        assert!(page.contains(r#"data-align="center""#), "{page}");
        assert!(!page.contains("popover"), "{page}");
    }

    #[test]
    fn the_align_is_written_for_the_stylesheet() {
        let page = html(|| view! { <Tip text="Hello" id="t" align=Align::End float=true>"?"</Tip> });
        assert!(page.contains(r#"data-align="end""#), "{page}");
        assert!(page.contains(r#"popover="manual""#), "{page}");
    }

    #[test]
    fn a_rich_body_is_hidden_from_assistive_technology_behind_the_plain_text() {
        let page = html(|| view! { <Tip text="Plain words" id="t" body=ViewFn::from(|| view! { <b>"Rich"</b> })>"?"</Tip> });
        assert!(page.contains(r#"class="sr-only""#) && page.contains("Plain words"), "{page}");
        assert!(page.contains(r#"aria-hidden="true""#) && page.contains("Rich"), "{page}");
    }

    #[test]
    fn an_info_tip_names_its_button_and_points_at_its_bubble() {
        let page = html(|| view! { <InfoTip label="Why" text="Because" id="why-tip"/> });
        assert!(page.contains(r#"aria-label="Why""#), "{page}");
        assert!(page.contains(r#"aria-describedby="why-tip""#), "{page}");
        assert!(page.contains(r#"id="why-tip""#), "{page}");
    }
}
