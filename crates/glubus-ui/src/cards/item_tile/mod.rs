//! `ItemTile`: an item as a square tile with its icon, alone or with its name under it.

use crate::dom::after;
use crate::feedback::tooltip::{CardLine, ItemCard, PaletteGroup, Tone, item_card};
use crate::{Badge, Icon};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};

/// How big the tile is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TileSize {
    /// As wide as its place.
    #[default]
    Fill,
    /// The small tile of an ornament or a shader.
    Mini,
    /// A tile beside a title, as in a panel's header.
    Small,
    /// The tile of the item a card is about.
    Big,
}

/// The dashed tile that stands for no item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placeholder {
    /// Invites to pick an item (a plus).
    Pick,
    /// Clears the choice (a cross).
    Clear,
}

impl Placeholder {
    fn icon(self) -> impl IntoView {
        match self {
            Self::Pick => crate::icon(Icon::Plus, 16),
            Self::Clear => crate::icon(Icon::X, 20),
        }
    }
}

/// An item's icon in a square, or a `placeholder` when it has none. `exotic` draws it in gold, `selected` marks the current choice, `missing` outlines it in
/// red with a lock for an item the viewer does not own (it can still be pressed), `animated` adds sparkles for an item the game animates. With a `caption`
/// the name is written under the tile. Hovering (or focusing) a tile shows the item's card: its name, its `kind` ("Helmet ornament"), what it lacks, its
/// effect, the `note` (where the item comes from, say) and the `palette` (a shader's dye colors). `flash` draws the eye to it, a pick made for the visitor: the list
/// scrolls to it and a ring pulses around it. A placeholder has no card: it stands for no item. `selected`, `flash` and `missing` change the tile in place. A
/// `badge` ("D1": where the item comes from) sits in the bottom left corner of the icon; the `kind` says it in full for a screen reader.
#[component]
pub fn ItemTile(
    #[prop(into)] name: String,
    #[prop(optional_no_strip)] icon: Option<String>,
    #[prop(optional)] size: TileSize,
    #[prop(optional)] exotic: bool,
    #[prop(optional)] animated: bool,
    #[prop(optional, into)] selected: Signal<bool>,
    #[prop(optional_no_strip)] placeholder: Option<Placeholder>,
    #[prop(optional, into)] missing: Signal<bool>,
    #[prop(optional, into)] caption: Option<String>,
    #[prop(optional_no_strip, into)] note: Option<String>,
    #[prop(optional_no_strip, into)] kind: Option<String>,
    #[prop(optional)] palette: Vec<PaletteGroup>,
    #[prop(optional, into)] flash: Signal<bool>,
    #[prop(optional_no_strip, into)] badge: Option<String>,
    #[prop(optional)] on_press: Option<Callback<()>>,
) -> impl IntoView {
    let content = match (icon, placeholder) {
        (Some(src), _) => view! { <img src=src alt="" loading="lazy"/> }.into_any(),
        (None, Some(placeholder)) => placeholder.icon().into_any(),
        (None, None) => ().into_any(),
    };
    let captioned = caption.is_some();
    let check = move || {
        (selected.get() && captioned).then(|| view! { <span class="gu-item-check" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" focusable="false"><path d="m5 12.5 4.5 4.5L19 7.5"></path></svg></span> })
    };
    let label = name.clone();
    let aria_label = move || if missing.get() { format!("{label}, not owned") } else { label.clone() };
    let lock = move || missing.get().then(|| view! { <span class="gu-item-lock" aria-hidden="true">{crate::icon(Icon::Lock, 13)}</span> });
    let spark = animated.then(|| view! { <span class="gu-item-spark" aria-hidden="true">{crate::icon(Icon::Sparkles, 13)}</span> });
    let badge = badge.map(|text| view! { <span class="gu-item-badge" aria-hidden="true"><Badge>{text}</Badge></span> });
    // The lines the label does not already say, for a screen reader: all but "Not owned".
    let description = card(&name, kind.clone(), exotic, false, animated, note.clone(), palette.clone()).lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join(". ");
    let card = placeholder.is_none().then(|| Signal::derive(move || card(&name, kind.clone(), exotic, missing.get(), animated, note.clone(), palette.clone())));
    view! {
        <div class="gu-item" class:mini=size == TileSize::Mini class:small=size == TileSize::Small class:big=size == TileSize::Big class:gold=exotic class:on=move || selected.get() class:missing=move || missing.get() class:gu-item-flash=move || flash.get()>
            <button
                type="button"
                class="gu-tile"
                class:exotic=exotic
                class:missing=move || missing.get()
                class:sel=move || selected.get()
                class:empty=placeholder.is_some()
                use:item_card=card
                use:reveal=flash
                aria-label=aria_label
                aria-description=(!description.is_empty()).then_some(description)
                aria-pressed=move || selected.get().then_some("true")
                on:click=move |_| {
                    if let Some(press) = on_press {
                        press.run(());
                    }
                }
            >
                {content}
                {badge}
            </button>
            {check}
            {lock}
            {spark}
            {caption.map(|caption| view! { <span class="gu-item-name">{caption}</span> })}
        </div>
    }
}

/// `use:reveal=on`: each time `on` turns true, once laid out, scrolls the element's list to it, gently and no further than needed. A directive: it runs
/// where the element is made in the browser, never in a server render.
fn reveal(element: web_sys::Element, on: Signal<bool>) {
    Effect::new(move |_| {
        if on.get() {
            scroll_into_view(element.clone());
        }
    });
}

fn scroll_into_view(element: web_sys::Element) {
    after(0, move || {
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &JsValue::from_str("block"), &JsValue::from_str("nearest"));
        let _ = js_sys::Reflect::set(&options, &JsValue::from_str("behavior"), &JsValue::from_str("smooth"));
        if let Ok(scroll) = js_sys::Reflect::get(&element, &JsValue::from_str("scrollIntoView"))
            && let Some(scroll) = scroll.dyn_ref::<js_sys::Function>()
        {
            let _ = scroll.call1(&element, &options);
        }
    });
}

/// The card of a tile's item: "Not owned" when `missing`, "Animated in game" when `animated`, then the `note`, and the `palette` under them.
fn card(name: &str, kind: Option<String>, exotic: bool, missing: bool, animated: bool, note: Option<String>, palette: Vec<PaletteGroup>) -> ItemCard {
    let mut lines = Vec::new();
    if missing {
        lines.push(CardLine::new("Not owned", Tone::Alert));
    }
    if animated {
        lines.push(CardLine::new("Animated in game", Tone::Effect));
    }
    lines.extend(note.filter(|note| !note.is_empty()).map(|note| CardLine::new(note, Tone::Muted)));
    ItemCard { name: name.to_owned(), kind: kind.filter(|kind| !kind.is_empty()), exotic, lines, palette }
}

crate::css::sheet!("item_tile");

#[cfg(feature = "gpui")]
pub(crate) mod gpui;

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn a_plain_tile_is_a_button_named_by_its_item() {
        let page = html(|| view! { <ItemTile name="Helm"/> });
        assert!(page.contains(r#"aria-label="Helm""#), "{page}");
        assert!(!page.contains("title=") && !page.contains("aria-description"), "{page}");
        assert!(!page.contains("aria-pressed"), "{page}");
        assert!(!page.contains("<svg"), "{page}");
    }

    #[test]
    fn what_the_label_does_not_say_is_its_description() {
        let page = html(|| view! { <ItemTile name="Helm" missing=true animated=true note=Some("Source: Eververse".to_owned())/> });
        assert!(page.contains(r#"aria-description="Animated in game. Source: Eververse""#), "{page}");
    }

    #[test]
    fn a_badge_is_drawn_on_the_tile_and_hidden_from_readers() {
        let page = html(|| view! { <ItemTile name="Helm" badge=Some("D1".to_owned())/> });
        assert!(page.contains(r#"aria-hidden="true" class="gu-item-badge""#) && page.contains(">D1<"), "{page}");
        let plain = html(|| view! { <ItemTile name="Helm"/> });
        assert!(!plain.contains("gu-item-badge"), "{plain}");
    }

    #[test]
    fn a_selected_tile_is_pressed() {
        let page = html(|| view! { <ItemTile name="Helm" selected=true/> });
        assert!(page.contains(r#"aria-pressed="true""#), "{page}");
    }

    #[test]
    fn a_missing_item_is_named_as_not_owned_with_a_lock_hidden_from_readers() {
        let page = html(|| view! { <ItemTile name="Helm" missing=true/> });
        assert!(page.contains(r#"aria-label="Helm, not owned""#), "{page}");
        assert!(page.contains(r#"aria-hidden="true" class="gu-item-lock""#), "{page}");
    }

    #[test]
    fn a_placeholder_draws_its_glyph_in_the_dashed_tile_and_an_icon_wins_over_it() {
        let empty = html(|| view! { <ItemTile name="Nothing" placeholder=Some(Placeholder::Pick)/> });
        assert!(empty.contains("empty") && empty.contains("<svg"), "{empty}");
        let pictured = html(|| view! { <ItemTile name="Helm" icon=Some("/helm.png".to_owned()) placeholder=Some(Placeholder::Clear)/> });
        assert!(pictured.contains(r#"src="/helm.png""#) && !pictured.contains("<svg"), "{pictured}");
    }

    #[test]
    fn a_caption_names_the_tile_and_the_selected_one_is_checked() {
        let page = html(|| view! { <ItemTile name="Helm" caption="Helm" selected=true/> });
        assert!(page.contains(r#"class="gu-item-name""#) && page.contains("gu-item-check"), "{page}");
    }
}

#[cfg(test)]
mod tests {
    use super::{CardLine, Tone, card};

    #[test]
    fn the_card_lists_ownership_then_the_effect_then_the_note() {
        let full = card("Helm", Some("Helmet".to_owned()), true, true, true, Some("Source: Eververse".to_owned()), Vec::new());
        assert_eq!((full.name.as_str(), full.kind.as_deref(), full.exotic), ("Helm", Some("Helmet"), true));
        assert_eq!(full.lines, [CardLine::new("Not owned", Tone::Alert), CardLine::new("Animated in game", Tone::Effect), CardLine::new("Source: Eververse", Tone::Muted)]);
    }

    #[test]
    fn an_owned_plain_item_has_no_lines_and_empty_parts_are_dropped() {
        let plain = card("Helm", Some(String::new()), false, false, false, Some(String::new()), Vec::new());
        assert!(plain.lines.is_empty());
        assert_eq!(plain.kind, None);
    }
}
