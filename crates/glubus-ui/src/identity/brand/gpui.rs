//! `Brand` for GPUI: the accent mark and the site's name, as the site header draws them.

use crate::gpui::tokens::{self, px};
use ::gpui::{Div, SharedString, div, prelude::*};

/// The mark (a square in the accent with the header's colour at its centre) and `name` beside it.
#[must_use]
pub fn brand(name: impl Into<SharedString>) -> Div {
    let mark = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(tokens::BRAND_MARK))
        .rounded(px(tokens::BRAND_MARK / 5.0))
        .bg(tokens::ACCENT)
        .child(div().size(px(tokens::BRAND_MARK / 2.0)).bg(tokens::HEADER_BG));
    div()
        .flex()
        .items_center()
        .gap(px(tokens::INSET_SM))
        .h_full()
        .text_size(px(tokens::BRAND_NAME_FS))
        .font_weight(tokens::weight(tokens::BRAND_NAME_WEIGHT))
        .text_color(tokens::TEXT)
        .font_family(tokens::FONT_DISPLAY)
        .child(mark)
        .child(name.into())
}
