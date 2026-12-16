//! `ItemTile` for GPUI: an item's icon in a square, as `item_tile.css` draws it.

use crate::gpui::tokens::{self, px};
use ::gpui::{App, Div, ElementId, Interactivity, IntoElement, RenderOnce, SharedString, Stateful, StyleRefinement, Window, div, img, prelude::*};
use std::path::PathBuf;

/// The tile takes the caller's handlers (`on_click`, `on_hover`, `on_mouse_move`) on its whole area. Without an `icon` it is an empty raised square,
/// the place the icon lands in.
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its handlers")]
pub struct ItemTile {
    base: Stateful<Div>,
    icon: Option<PathBuf>,
    side: f32,
    radius: f32,
    selected: bool,
    caption: Option<SharedString>,
}

impl ItemTile {
    fn new(id: impl Into<ElementId>, icon: Option<PathBuf>, side: f32, radius: f32) -> Self {
        Self { base: div().id(id).cursor_pointer(), icon, side, radius, selected: false, caption: None }
    }

    /// The tile of the item a card is about (`TileSize::Big`).
    #[must_use]
    pub fn big(id: impl Into<ElementId>, icon: Option<PathBuf>) -> Self {
        Self::new(id, icon, tokens::TILE_BIG, tokens::TILE_RADIUS)
    }

    /// The small tile of an ornament or a shader (`TileSize::Mini`).
    #[must_use]
    pub fn mini(id: impl Into<ElementId>, icon: Option<PathBuf>) -> Self {
        Self::new(id, icon, tokens::TILE_MINI, tokens::TILE_RADIUS_MINI)
    }

    /// As wide as its place (`TileSize::Fill`): GPUI has no square-by-width, so the place's `width` is given.
    #[must_use]
    pub fn fill(id: impl Into<ElementId>, icon: Option<PathBuf>, width: f32) -> Self {
        Self::new(id, icon, width, tokens::RADIUS_LG)
    }

    /// Ringed in the accent: the current choice.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The item's name under the tile.
    #[must_use]
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
}

impl Styled for ItemTile {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for ItemTile {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for ItemTile {}

impl RenderOnce for ItemTile {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self { base, icon, side, radius, selected, caption } = self;
        let picture = match icon {
            Some(path) => img(path).w(px(side)).h(px(side)).into_any_element(),
            None => div().size_full().bg(tokens::PLATE_RAISED).into_any_element(),
        };
        let square = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(side))
            .h(px(side))
            .rounded(px(radius))
            .bg(tokens::TILE_BG)
            .border_1()
            .border_color(if selected { tokens::ACCENT } else { tokens::TILE_LINE })
            .overflow_hidden()
            .hover(|style| style.border_color(tokens::TILE_LINE_HOVER))
            .child(picture);
        let square = if selected { div().p(px(tokens::TILE_SEL_RING_W)).rounded(px(radius + tokens::TILE_SEL_RING_W)).bg(tokens::TILE_SEL_RING).child(square) } else { div().child(square) };
        let Some(caption) = caption else {
            return base.child(square);
        };
        let line = tokens::TILE_NAME_FS * tokens::TILE_NAME_LH;
        base.flex()
            .flex_col()
            .items_center()
            .gap(px(tokens::CARD_MINI_GAP))
            .child(square)
            .child(div().w(px(side)).h(px(line)).text_size(px(tokens::TILE_NAME_FS)).line_height(px(line)).text_color(tokens::TEXT_2).text_ellipsis().child(caption))
    }
}
