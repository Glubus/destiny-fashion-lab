//! `ActionButton` for GPUI: the same pill as `action_button.css`.

use super::ActionKind;
use crate::gpui::ClickHandler;
use crate::gpui::tokens::{self, px};
use ::gpui::{App, ClickEvent, IntoElement, RenderOnce, Window, div, prelude::*};

/// A pill button named by its `label` (also its element id). A disabled button is drawn faded and takes no click, as `.gu-action:disabled`.
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its click handler")]
pub struct ActionButton {
    label: &'static str,
    kind: ActionKind,
    disabled: bool,
    on_press: Option<ClickHandler>,
}

impl ActionButton {
    #[must_use]
    pub fn new(label: &'static str) -> Self {
        Self { label, kind: ActionKind::Ghost, disabled: false, on_press: None }
    }

    #[must_use]
    pub fn kind(mut self, kind: ActionKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_press(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ActionButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let button = div()
            .id(self.label)
            .flex()
            .items_center()
            .justify_center()
            .h(px(tokens::ACTION_H))
            .px(px(tokens::ACTION_PAD_X))
            .rounded(px(tokens::ACTION_RADIUS))
            .text_size(px(tokens::ACTION_FS))
            .font_weight(tokens::weight(tokens::ACTION_WEIGHT))
            .child(self.label);
        let button = match self.kind {
            ActionKind::Primary => button.bg(tokens::ACCENT).text_color(tokens::INK),
            ActionKind::Ghost => button.bg(tokens::ACTION_BG).border_1().border_color(tokens::ACTION_LINE).text_color(tokens::TEXT),
        };
        match self.on_press {
            Some(handler) if !self.disabled => {
                let button = button.cursor_pointer().on_click(handler);
                if self.kind == ActionKind::Ghost { button.hover(|style| style.bg(tokens::ACTION_HOVER)) } else { button }
            }
            _ if self.disabled => button.opacity(tokens::ACTION_DISABLED_OPACITY),
            _ => button,
        }
    }
}
