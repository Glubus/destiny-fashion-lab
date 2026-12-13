//! `LookRow`: the pieces a guardian visibly wears, as a row of small icons, each with its shader as a swatch on its corner.

use leptos::prelude::*;

/// One piece of the look: its icon (the ornament's when one is applied) and the shader on it. `missing` and `shader_missing` mark what the viewer does not own;
/// `gone`, a piece that no longer exists (an in-game loadout's, dismantled), shown as an empty place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookIcon {
    pub name: String,
    pub icon: Option<String>,
    pub shader_name: Option<String>,
    pub shader_icon: Option<String>,
    pub missing: bool,
    pub shader_missing: bool,
    pub gone: bool,
}

impl LookIcon {
    /// What the tooltip says: the piece, then its shader, and what is not owned.
    fn title(&self) -> String {
        let mut title = self.name.clone();
        if self.missing {
            title.push_str(" (not owned)");
        }
        if let Some(shader) = &self.shader_name {
            title.push_str(" · ");
            title.push_str(shader);
            if self.shader_missing {
                title.push_str(" (not owned)");
            }
        }
        title
    }
}

/// How big the icons are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookSize {
    /// Icons of 44 px, on a loadout card.
    #[default]
    Small,
    /// Icons of 52 px, on an outfit card of the gallery.
    Large,
}

/// The icons in the order given; a piece without a shader has no swatch, a piece (or shader) the viewer does not own is outlined in red, a piece gone is an
/// empty place outlined in red dashes. `empty` is said when there is no piece to show. The pieces may change while the row is on screen (the viewer's inventory
/// arrives after the page).
#[component]
pub fn LookRow(#[prop(into)] pieces: Signal<Vec<LookIcon>>, #[prop(optional, into)] empty: String, #[prop(optional)] size: LookSize) -> impl IntoView {
    move || {
        let pieces = pieces.get();
        if pieces.is_empty() {
            return view! { <p class="gu-look-empty">{empty.clone()}</p> }.into_any();
        }
        view! {
            <ul class="gu-look" class:large=size == LookSize::Large>
                {pieces
                    .into_iter()
                    .map(|piece| {
                        let title = piece.title();
                        view! {
                            <li class="gu-look-piece" class:missing=piece.missing class:gone=piece.gone class:shader-missing=piece.shader_missing title=title>
                                {match piece.icon {
                                    Some(src) => view! { <img class="gu-look-icon" src=src alt=piece.name loading="lazy" decoding="async"/> }.into_any(),
                                    None => view! { <span class="gu-look-icon gu-look-blank" role="img" aria-label=piece.name></span> }.into_any(),
                                }}
                                {piece
                                    .shader_icon
                                    .map(|src| view! { <img class="gu-look-swatch" src=src alt="" loading="lazy" decoding="async"/> })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
        .into_any()
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "look_row", css: include_str!("look_row.css"), min: include_str!(concat!(env!("OUT_DIR"), "/look_row.min.css")) };
