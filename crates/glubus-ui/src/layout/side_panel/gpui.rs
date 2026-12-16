//! `SidePanel` for GPUI: the plate of a side column, as `side_panel.css` draws it.

use crate::gpui::tokens::{self, px};
use ::gpui::{Div, IntoElement, div, prelude::*};

/// The plate with its `tabs` on top; the caller adds the pane the tabs show.
#[must_use]
pub fn side_panel(tabs: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(tokens::PANEL_GAP)).p(px(tokens::PANEL_PAD)).rounded(px(tokens::PANEL_RADIUS)).border_1().border_color(tokens::LINE).bg(tokens::PLATE).child(tabs)
}
