//! `LookRow`: the pieces a guardian visibly wears, as a row of small icons, each with its shader as a swatch on its corner.

use crate::feedback::tooltip::{CardLine, ItemCard, Tone, item_card};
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
    /// The card shown on hover: the piece, what the viewer lacks, then its shader with its swatch.
    fn card(&self) -> ItemCard {
        let mut lines = Vec::new();
        if self.gone {
            lines.push(CardLine::new("No longer in the inventory", Tone::Alert));
        } else if self.missing {
            lines.push(CardLine::new("Not owned", Tone::Alert));
        }
        if let Some(shader) = &self.shader_name {
            let text = if self.shader_missing { format!("{shader} (not owned)") } else { shader.clone() };
            let tone = if self.shader_missing { Tone::Alert } else { Tone::Plain };
            lines.push(CardLine { text, tone, swatch: self.shader_icon.clone() });
        }
        ItemCard { name: self.name.clone(), kind: None, exotic: false, lines, palette: Vec::new() }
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
                        let card = Some(Signal::stored(piece.card()));
                        view! {
                            <li class="gu-look-piece" class:missing=piece.missing class:gone=piece.gone class:shader-missing=piece.shader_missing use:item_card=card>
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

crate::css::sheet!("look_row");

#[cfg(test)]
mod tests {
    use super::{CardLine, LookIcon, Tone};

    fn piece() -> LookIcon {
        LookIcon { name: "Helm".to_owned(), shader_name: Some("Bloom".to_owned()), shader_icon: Some("/bloom.png".to_owned()), ..LookIcon::default() }
    }

    #[test]
    fn the_card_names_the_piece_then_its_shader_with_its_swatch() {
        let card = piece().card();
        assert_eq!(card.name, "Helm");
        assert_eq!(card.lines, [CardLine { text: "Bloom".to_owned(), tone: Tone::Plain, swatch: Some("/bloom.png".to_owned()) }]);
    }

    #[test]
    fn what_the_viewer_lacks_reads_as_an_alert() {
        let card = LookIcon { missing: true, shader_missing: true, ..piece() }.card();
        assert_eq!(card.lines[0], CardLine::new("Not owned", Tone::Alert));
        assert_eq!((card.lines[1].text.as_str(), card.lines[1].tone), ("Bloom (not owned)", Tone::Alert));
        let gone = LookIcon { gone: true, missing: true, shader_name: None, ..piece() }.card();
        assert_eq!(gone.lines, [CardLine::new("No longer in the inventory", Tone::Alert)]);
    }
}
