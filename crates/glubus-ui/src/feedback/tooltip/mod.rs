//! `tooltip` and `item_card`: the one hover bubble of the page, naming an icon-only control or showing an item's card.

use crate::dom::{Listener, after, call, clamp_x, clear_timer, listen, place_y, popover_open, viewport, window};
use leptos::html::ElementType;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::{JsCast, JsValue};

/// How a line of an item card reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    /// A fact about the item.
    #[default]
    Plain,
    /// Something the viewer lacks (red).
    Alert,
    /// What the game animates (accent, a sparkle).
    Effect,
    /// A side note, as where the item comes from.
    Muted,
}

impl Tone {
    fn class(self) -> &'static str {
        match self {
            Self::Plain => "gu-tip-line",
            Self::Alert => "gu-tip-line alert",
            Self::Effect => "gu-tip-line effect",
            Self::Muted => "gu-tip-line muted",
        }
    }
}

/// One line under an item card's name; `swatch`, an image drawn before the text (a shader's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CardLine {
    pub text: String,
    pub tone: Tone,
    pub swatch: Option<String>,
}

impl CardLine {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self { text: text.into(), tone, swatch: None }
    }
}

/// Two colors of an item's palette under a `label`: a shader's primary and secondary tint on one part of the armor ("Plate").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteGroup {
    pub label: String,
    /// CSS colors as `#rrggbb`; any other text is not drawn.
    pub colors: [String; 2],
}

/// What an item's card shows: its name on a band (gold for an exotic), the kind of item under it, its lines, then its palette.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ItemCard {
    pub name: String,
    pub kind: Option<String>,
    pub exotic: bool,
    pub lines: Vec<CardLine>,
    pub palette: Vec<PaletteGroup>,
}

/// Whether `color` is a `#rrggbb` color, the only text a palette chip is painted with.
fn is_hex_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// What the bubble shows.
enum Content {
    Text(String),
    Card(ItemCard),
}

mod bubble {
    //! The one element every bubble shares, in the top layer.
    use super::*;
    use std::cell::{Cell, RefCell};

    /// After a bubble closes, the next one this soon (ms) opens at once: the pointer is going from one item to its neighbour.
    const WARM_MS: f64 = 300.0;

    /// The shared element and the page-wide listeners that hide it; made on the first bubble and kept for the page's life.
    struct Bubble {
        element: web_sys::HtmlElement,
        _hide_on: [Listener<web_sys::Event>; 2],
    }

    thread_local! {
        static TIP: RefCell<Option<Bubble>> = const { RefCell::new(None) };
        static OWNER: RefCell<Option<web_sys::Element>> = const { RefCell::new(None) };
        static TIMER: Cell<i32> = const { Cell::new(0) };
        static WARM_UNTIL: Cell<f64> = const { Cell::new(0.0) };
    }

    fn create() -> Bubble {
        let document = window().document().expect("a window has a document");
        let element: web_sys::HtmlElement = document.create_element("div").expect("a div can be created").unchecked_into();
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
                WARM_UNTIL.set(js_sys::Date::now() + WARM_MS);
            }
        });
    }

    pub fn show(node: &web_sys::HtmlElement, content: &Content) {
        let tip = element();
        tip.set_text_content(None);
        match content {
            Content::Text(text) => {
                tip.set_class_name("gu-tooltip");
                tip.set_text_content(Some(text));
            }
            Content::Card(card) => {
                tip.set_class_name("gu-tooltip gu-tooltip-card");
                fill(&tip, card);
            }
        }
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

    /// Runs `then` after `ms`, or at once (on the next turn) while a bubble shows or has just closed.
    pub fn later(ms: i32, then: impl FnOnce() + 'static) {
        clear_timer(TIMER.get());
        let warm = TIP.with_borrow(|tip| tip.as_ref().is_some_and(|tip| popover_open(&tip.element))) || js_sys::Date::now() < WARM_UNTIL.get();
        TIMER.set(after(if warm { 0 } else { ms }, then));
    }

    /// Writes `card` into the bubble with DOM calls (its text is never read as HTML).
    fn fill(tip: &web_sys::HtmlElement, card: &ItemCard) {
        let Some(document) = tip.owner_document() else { return };
        let add = |parent: &web_sys::Element, tag: &str, class: &str| {
            let element = document.create_element(tag).expect("an element can be created");
            element.set_class_name(class);
            let _ = parent.append_child(&element);
            element
        };
        let head = add(tip.as_ref(), "div", if card.exotic { "gu-tip-head gu-tip-gold" } else { "gu-tip-head" });
        add(&head, "strong", "gu-tip-name").set_text_content(Some(&card.name));
        if let Some(kind) = &card.kind {
            add(&head, "span", "gu-tip-kind").set_text_content(Some(kind));
        }
        if !card.lines.is_empty() {
            let list = add(tip.as_ref(), "ul", "gu-tip-lines");
            for line in &card.lines {
                let item = add(&list, "li", line.tone.class());
                if let Some(src) = &line.swatch {
                    let _ = add(&item, "img", "gu-tip-swatch").set_attribute("src", src);
                }
                let _ = item.append_with_str_1(&line.text);
            }
        }
        if !card.palette.is_empty() {
            let palette = add(tip.as_ref(), "div", "gu-tip-palette");
            for group in &card.palette {
                let part = add(&palette, "div", "gu-tip-dyes");
                let strip = add(&part, "div", "gu-tip-strip");
                for color in group.colors.iter().filter(|color| is_hex_color(color)) {
                    let _ = add(&strip, "i", "").set_attribute("style", &format!("background:{color}"));
                }
                add(&part, "span", "").set_text_content(Some(&group.label));
            }
        }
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
        if let Some(element) = node.get() {
            attach(element.unchecked_into(), move || text.try_get_untracked().filter(|text| !text.is_empty()).map(Content::Text));
        }
    });
}

/// `use:name_tip=text`: `tooltip` as a directive, for a control made in a list. It runs where the element is made in the browser, never in a server render.
pub(crate) fn name_tip(element: web_sys::Element, text: String) {
    attach(element.unchecked_into(), move || (!text.is_empty()).then(|| Content::Text(text.clone())));
}

/// `use:item_card=card`: the card of the item the element stands for, in the shared bubble, as `tooltip` shows a name. A directive: it runs where the element
/// is made in the browser, never in a server render. `None`: the element stands for no item and has no card.
pub(crate) fn item_card(element: web_sys::Element, card: Option<Signal<ItemCard>>) {
    if let Some(card) = card {
        attach(element.unchecked_into(), move || Some(Content::Card(card.get_untracked())));
    }
}

/// Gives `element` the listeners that show `content` (nothing when it is `None`) and hide it again, until the owner that called this is cleaned up.
fn attach(element: web_sys::HtmlElement, content: impl Fn() -> Option<Content> + Clone + 'static) {
    let mounted = SendWrapper::new((element.clone(), listeners(element, content)));
    on_cleanup(move || {
        let (element, listeners) = mounted.take();
        drop(listeners);
        bubble::release(&element);
    });
}

/// How long the pointer rests on an element before its bubble opens: long enough that sweeping across a grid opens none, short enough to feel at once.
const HOVER_DELAY_MS: i32 = 120;

/// Whether `event` comes from a finger: a touch has no hover, and the press it ends in hides the bubble anyway.
fn by_touch(event: &web_sys::Event) -> bool {
    js_sys::Reflect::get(event, &JsValue::from_str("pointerType")).ok().and_then(|kind| kind.as_string()).is_some_and(|kind| kind == "touch")
}

/// What the control hears: the pointer or the keyboard focus arriving, then whatever should hide the bubble again.
fn listeners(element: web_sys::HtmlElement, content: impl Fn() -> Option<Content> + Clone + 'static) -> Vec<Listener<web_sys::Event>> {
    let (shown, hovered) = (element.clone(), content.clone());
    let mut heard = vec![listen(&element, "pointerenter", false, true, move |event: web_sys::Event| {
        if by_touch(&event) {
            return;
        }
        let (shown, content) = (shown.clone(), hovered.clone());
        bubble::later(HOVER_DELAY_MS, move || {
            if shown.is_connected()
                && let Some(content) = content()
            {
                bubble::show(&shown, &content);
            }
        });
    })];
    let focused = element.clone();
    heard.push(listen(&element, "focus", false, true, move |_| {
        if focused.matches(":focus-visible").unwrap_or(false)
            && let Some(content) = content()
        {
            bubble::show(&focused, &content);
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

crate::css::sheet!("tooltip");

#[cfg(test)]
mod tests {
    use super::is_hex_color;

    #[test]
    fn a_palette_chip_takes_only_a_hex_color() {
        assert!(is_hex_color("#a1b2c3"));
        assert!(!is_hex_color("#a1b2c"));
        assert!(!is_hex_color("red"));
        assert!(!is_hex_color("#000;x:1"));
        assert!(!is_hex_color("#ééé"));
    }
}
