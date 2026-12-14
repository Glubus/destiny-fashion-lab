//! `ItemTile`: an item as a square tile with its icon, alone or with its name under it.

use crate::Icon;
use leptos::prelude::*;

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
/// the name is written under the tile. `note` is one more line of the tooltip (where the item comes from, say), after the name and "Not owned".
#[component]
#[expect(clippy::fn_params_excessive_bools, reason = "named props that combine freely, not positional arguments")]
pub fn ItemTile(
    #[prop(into)] name: String,
    #[prop(optional_no_strip)] icon: Option<String>,
    #[prop(optional)] size: TileSize,
    #[prop(optional)] exotic: bool,
    #[prop(optional)] animated: bool,
    #[prop(optional)] selected: bool,
    #[prop(optional_no_strip)] placeholder: Option<Placeholder>,
    #[prop(optional)] missing: bool,
    #[prop(optional, into)] caption: Option<String>,
    #[prop(optional_no_strip, into)] note: Option<String>,
    #[prop(optional)] on_press: Option<Callback<()>>,
) -> impl IntoView {
    let content = match (icon, placeholder) {
        (Some(src), _) => view! { <img src=src alt="" loading="lazy"/> }.into_any(),
        (None, Some(placeholder)) => placeholder.icon().into_any(),
        (None, None) => ().into_any(),
    };
    let check = (selected && caption.is_some()).then(|| view! { <span class="gu-item-check" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" focusable="false"><path d="m5 12.5 4.5 4.5L19 7.5"></path></svg></span> });
    let aria_label = if missing { format!("{name}, not owned") } else { name.clone() };
    let lock = missing.then(|| view! { <span class="gu-item-lock" aria-hidden="true">{crate::icon(Icon::Lock, 13)}</span> });
    let spark = animated.then(|| view! { <span class="gu-item-spark" aria-hidden="true">{crate::icon(Icon::Sparkles, 13)}</span> });
    let title = tooltip(&name, missing, animated, note.as_deref());
    view! {
        <div class="gu-item" class:mini=size == TileSize::Mini class:small=size == TileSize::Small class:big=size == TileSize::Big class:gold=exotic class:on=selected class:missing=missing>
            <button
                type="button"
                class="gu-tile"
                class:exotic=exotic
                class:missing=missing
                class:sel=selected
                class:empty=placeholder.is_some()
                title=title
                aria-label=aria_label
                aria-pressed=selected.then_some("true")
                on:click=move |_| {
                    if let Some(press) = on_press {
                        press.run(());
                    }
                }
            >
                {content}
            </button>
            {check}
            {lock}
            {spark}
            {caption.map(|caption| view! { <span class="gu-item-name">{caption}</span> })}
        </div>
    }
}

/// The tooltip of a tile: the name, "Not owned" when `missing`, "Animated in game" when `animated`, then the `note`, one per line.
fn tooltip(name: &str, missing: bool, animated: bool, note: Option<&str>) -> String {
    let mut lines = vec![name];
    if missing {
        lines.push("Not owned");
    }
    if animated {
        lines.push("Animated in game");
    }
    lines.extend(note.filter(|note| !note.is_empty()));
    lines.join("\n")
}

crate::css::sheet!("item_tile");

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    #[test]
    fn a_plain_tile_is_a_button_named_by_its_item() {
        let page = html(|| view! { <ItemTile name="Helm"/> });
        assert!(page.contains(r#"aria-label="Helm""#), "{page}");
        assert!(!page.contains("aria-pressed"), "{page}");
        assert!(!page.contains("<svg"), "{page}");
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
    use super::tooltip;

    #[test]
    fn the_tooltip_lists_the_name_then_ownership_then_the_note() {
        assert_eq!(tooltip("Helm", false, false, None), "Helm");
        assert_eq!(tooltip("Helm", true, false, None), "Helm\nNot owned");
        assert_eq!(tooltip("Helm", true, false, Some("Source: Eververse")), "Helm\nNot owned\nSource: Eververse");
        assert_eq!(tooltip("Helm", false, false, Some("Source: Eververse")), "Helm\nSource: Eververse");
        assert_eq!(tooltip("Helm", false, false, Some("")), "Helm");
        assert_eq!(tooltip("Helm", true, true, Some("Source: Eververse")), "Helm\nNot owned\nAnimated in game\nSource: Eververse");
    }
}
