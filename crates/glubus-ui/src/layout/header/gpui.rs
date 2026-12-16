//! `SiteHeader`'s page links for GPUI, as `header.css` draws them.

use crate::gpui::tokens::{self, px};
use ::gpui::{Div, div, prelude::*};

/// A page link of the header. The `current` page is marked as the site marks `aria-current="page"`: a bar under the link, its full width.
#[must_use]
pub fn header_link(label: &'static str, current: bool) -> Div {
    let link = div()
        .relative()
        .flex()
        .items_center()
        .h(px(tokens::HEADER_LINK_H))
        .px(px(tokens::HEADER_LINK_PAD_X))
        .rounded(px(tokens::HEADER_LINK_RADIUS))
        .text_size(px(tokens::HEADER_LINK_FS))
        .font_weight(tokens::weight(tokens::HEADER_LINK_WEIGHT))
        .child(label);
    if current {
        link.text_color(tokens::TEXT).border_b(px(tokens::HEADER_MARK_H)).border_color(tokens::ACCENT)
    } else {
        link.text_color(tokens::TEXT_2).hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
    }
}
