//! `ItemTile`: an item as a square tile with its icon, alone or with its name under it.

use crate::Icon;
use leptos::prelude::*;

/// How big the tile is drawn.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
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

/// An item's icon in a square. `exotic` draws it in gold, `selected` marks the current choice, `empty` is the dashed tile that invites to pick (a plus), `none`
/// the one that clears a choice, `missing` outlines it in red with a lock for an item the viewer does not own (it can still be pressed), `animated` adds sparkles
/// for an item the game animates. With a `caption` the name
/// is written under the tile. `note` is one more line of the tooltip (where the item comes from, say), after the name and "Not owned".
#[component]
pub fn ItemTile(
    #[prop(into)] name: String,
    #[prop(optional_no_strip)] icon: Option<String>,
    #[prop(optional)] size: TileSize,
    #[prop(optional)] exotic: bool,
    #[prop(optional)] animated: bool,
    #[prop(optional)] selected: bool,
    #[prop(optional)] empty: bool,
    #[prop(optional)] none: bool,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] missing: bool,
    #[prop(optional, into)] caption: Option<String>,
    #[prop(optional_no_strip, into)] note: Option<String>,
    #[prop(optional)] on_press: Option<Callback<()>>,
) -> impl IntoView {
    let content = match icon {
        Some(src) => view! { <img src=src alt="" loading="lazy"/> }.into_any(),
        None if none => crate::icon(Icon::X, 20).into_any(),
        None if empty => crate::icon(Icon::Plus, 16).into_any(),
        None => ().into_any(),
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
                class:empty=empty || none
                title=title
                aria-label=aria_label
                aria-pressed=selected.then_some("true")
                disabled=disabled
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

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "item_tile", css: include_str!("item_tile.css"), min: include_str!(concat!(env!("OUT_DIR"), "/item_tile.min.css")) };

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
