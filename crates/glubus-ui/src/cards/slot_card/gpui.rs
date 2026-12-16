//! `SlotCard` for GPUI: a slot of the outfit as `slot_card.css` draws it.

use crate::gpui::tokens::{self, px};
use ::gpui::{AnyElement, App, Div, ElementId, Interactivity, IntoElement, RenderOnce, SharedString, Stateful, StyleRefinement, Window, div, prelude::*};

/// `main` is the big tile, `minis` the small tiles under it and `lines` their names. `collapsed` keeps the big tile only, as a folded column does.
/// The card takes the caller's handlers on its whole area (a hover card, say).
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its handlers")]
pub struct SlotCard {
    base: Stateful<Div>,
    label: &'static str,
    name: SharedString,
    active: bool,
    collapsed: bool,
    main: AnyElement,
    minis: Vec<AnyElement>,
    lines: Vec<SlotLine>,
}

impl SlotCard {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: &'static str, name: impl Into<SharedString>, main: impl IntoElement) -> Self {
        Self { base: div().id(id), label, name: name.into(), active: false, collapsed: false, main: main.into_any_element(), minis: Vec::new(), lines: Vec::new() }
    }

    /// Its picker is open.
    #[must_use]
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    #[must_use]
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    #[must_use]
    pub fn mini(mut self, tile: impl IntoElement) -> Self {
        self.minis.push(tile.into_any_element());
        self
    }

    #[must_use]
    pub fn line(mut self, line: SlotLine) -> Self {
        self.lines.push(line);
        self
    }
}

impl Styled for SlotCard {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for SlotCard {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for SlotCard {}

impl RenderOnce for SlotCard {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let card = self
            .base
            .flex()
            .flex_col()
            .gap(px(tokens::CARD_GAP_Y))
            .p(px(tokens::CARD_PAD))
            .rounded(px(tokens::CARD_RADIUS))
            .border_1()
            .border_color(if self.active { tokens::CARD_ACTIVE_LINE } else { tokens::LINE })
            .bg(if self.active { tokens::CARD_ACTIVE_BG } else { tokens::PLATE })
            .hover(|style| style.border_color(tokens::BORDER_STRONG));
        if self.collapsed {
            return card.items_center().child(self.main);
        }
        let meta =
            div().flex().flex_col().justify_center().gap(px(tokens::CARD_META_GAP)).min_w_0().child(div().text_size(px(tokens::CARD_LABEL_FS)).text_color(tokens::TEXT_3).child(self.label)).child(
                div()
                    .text_size(px(tokens::CARD_NAME_FS))
                    .font_weight(tokens::weight(tokens::CARD_NAME_WEIGHT))
                    .font_family(tokens::FONT_DISPLAY)
                    .line_height(px(tokens::CARD_NAME_FS * tokens::CARD_NAME_LH))
                    .line_clamp(2)
                    .child(self.name),
            );
        card.child(div().flex().flex_row().gap(px(tokens::CARD_GAP_X)).child(self.main).child(div().flex_1().min_w_0().child(meta))).child(
            div()
                .flex()
                .flex_row()
                .gap(px(tokens::CARD_GAP_X))
                .child(div().flex().flex_row().gap(px(tokens::CARD_MINI_GAP)).w(px(tokens::TILE_BIG)).children(self.minis))
                .child(div().flex_1().min_w_0().flex().flex_col().justify_center().children(self.lines)),
        )
    }
}

/// One line beside the small tiles: what a tile holds.
#[derive(IntoElement, Debug)]
pub struct SlotLine {
    label: &'static str,
    value: SharedString,
}

impl SlotLine {
    #[must_use]
    pub fn new(label: &'static str, value: impl Into<SharedString>) -> Self {
        Self { label, value: value.into() }
    }
}

impl RenderOnce for SlotLine {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let cell = || div().text_size(px(tokens::CARD_LINE_FS)).line_height(px(tokens::CARD_LINE_H));
        div()
            .flex()
            .flex_row()
            .child(cell().w(px(tokens::CARD_LINE_LABEL_W)).text_color(tokens::TEXT_3).child(self.label))
            .child(cell().flex_1().min_w_0().text_color(tokens::TEXT).text_ellipsis().child(self.value))
    }
}
