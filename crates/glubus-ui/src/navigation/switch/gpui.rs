//! `Switch`: an on/off setting with its label, a knob in a track. GPUI only: the site has no settings to switch.

use crate::gpui::ClickHandler;
use crate::gpui::tokens::{self, px};
use ::gpui::{App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

/// The track is the accent while `on`; a press on the knob or the label calls `on_toggle`.
#[derive(IntoElement)]
#[allow(missing_debug_implementations, reason = "holds its toggle handler")]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    on: bool,
    on_toggle: Option<ClickHandler>,
}

impl Switch {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self { id: id.into(), label: label.into(), on, on_toggle: None }
    }

    #[must_use]
    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let track_h = tokens::H_SM / 2.0;
        let knob = track_h - 2.0 * tokens::HAIRLINE;
        let track = div()
            .w(px(tokens::H_SM))
            .h(px(track_h))
            .rounded_full()
            .bg(if self.on { tokens::ACCENT } else { tokens::TRACK })
            .child(div().mt(px(tokens::HAIRLINE)).ml(px(if self.on { track_h } else { tokens::HAIRLINE })).size(px(knob)).rounded_full().bg(tokens::TEXT));
        let row = div()
            .id(self.id)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .cursor_pointer()
            .child(track)
            .child(div().text_size(px(tokens::FS_SM)).text_color(tokens::TEXT_2).child(self.label));
        match self.on_toggle {
            Some(handler) => row.on_click(handler),
            None => row,
        }
    }
}
