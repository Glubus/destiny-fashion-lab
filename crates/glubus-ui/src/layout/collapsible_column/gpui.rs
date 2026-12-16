//! `CollapsibleColumn`'s heading for GPUI: the column's name and the round button that folds it, as `collapsible_column.css` draws them.

use crate::gpui::ClickHandler;
use crate::gpui::tokens::{self, px};
use ::gpui::{App, ClickEvent, ElementId, IntoElement, RenderOnce, Window, div, prelude::*};

/// `right` is a column at the right edge: its button comes first and points the other way. Folded, only the button shows.
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its toggle handler")]
pub struct ColumnHead {
    id: ElementId,
    label: &'static str,
    collapsed: bool,
    right: bool,
    on_toggle: Option<ClickHandler>,
}

impl ColumnHead {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: &'static str, collapsed: bool) -> Self {
        Self { id: id.into(), label, collapsed, right: false, on_toggle: None }
    }

    #[must_use]
    pub fn right(mut self, right: bool) -> Self {
        self.right = right;
        self
    }

    #[must_use]
    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ColumnHead {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // The arrow points to the edge the column shrinks towards, or away from it when it opens.
        let arrow = if self.collapsed == self.right { "<" } else { ">" };
        let toggle = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(tokens::COL_TOGGLE))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_size(px(tokens::COL_HEAD_FS))
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child(arrow);
        let toggle = match self.on_toggle {
            Some(handler) => toggle.on_click(handler),
            None => toggle,
        };
        let head = div().flex().items_center().w_full().h(px(tokens::COL_HEAD_H)).pl(px(tokens::COL_HEAD_PAD_L)).pr(px(tokens::COL_HEAD_PAD_R));
        if self.collapsed {
            return head.justify_center().child(toggle);
        }
        let title = div().text_size(px(tokens::COL_HEAD_FS)).font_weight(tokens::weight(tokens::COL_HEAD_WEIGHT)).text_color(tokens::TEXT_3).child(self.label);
        let head = head.justify_between().child(title).child(toggle);
        if self.right { head.flex_row_reverse() } else { head.flex_row() }
    }
}
