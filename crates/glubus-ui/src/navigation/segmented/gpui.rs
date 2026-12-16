//! `Segmented` for GPUI: the pill track of `segmented.css`.

use crate::gpui::tokens::{self, px};
use ::gpui::{App, ElementId, IntoElement, RenderOnce, Window, div, prelude::*};
use std::rc::Rc;

type SelectHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// The `options` side by side, `selected` the chosen one; `on_select` gets the index pressed.
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its select handler")]
pub struct Segmented {
    id: ElementId,
    options: Vec<&'static str>,
    selected: Option<usize>,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, options: impl IntoIterator<Item = &'static str>, selected: Option<usize>) -> Self {
        Self { id: id.into(), options: options.into_iter().collect(), selected, on_select: None }
    }

    #[must_use]
    pub fn on_select(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let track =
            div().id(self.id).flex().flex_row().p(px(tokens::CHOICE_PAD)).gap(px(tokens::CHOICE_GAP)).rounded(px(tokens::CHOICE_RADIUS)).border_1().border_color(tokens::LINE).bg(tokens::CHOICE_BG);
        track.children(self.options.into_iter().enumerate().map(|(index, label)| {
            let button = div()
                .id(("choice", index))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(tokens::CHOICE_H))
                .px(px(tokens::CHOICE_PAD_X))
                .rounded(px(tokens::CHOICE_RADIUS))
                .text_size(px(tokens::CHOICE_FS))
                .font_weight(tokens::weight(tokens::CHOICE_WEIGHT))
                .cursor_pointer()
                .child(label);
            let button = if self.selected == Some(index) {
                button.bg(tokens::CHOICE_SEL_BG).text_color(tokens::CHOICE_SEL_TEXT)
            } else {
                button.text_color(tokens::TEXT_2).hover(|style| style.text_color(tokens::TEXT))
            };
            match self.on_select.clone() {
                Some(handler) => button.on_click(move |_event, window, cx| handler(&index, window, cx)),
                None => button,
            }
        }))
    }
}
