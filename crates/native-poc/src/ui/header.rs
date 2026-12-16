//! The site header: the brand, the pages, the Account chip.

use gpui::{Context, div, prelude::*};

use super::Shell;
use crate::panel::Layout;
use glubus_ui::gpui::tokens::{self, px};
use glubus_ui::gpui::{ActionButton, brand, header_link};

impl Shell {
    /// The Account chip: the web's signed-out chip, which opens Settings
    /// here (the web has no settings surface). A ring and the accent mark
    /// the chip while the panel is open.
    pub(super) fn account(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let open = self.settings.open;
        div()
            .id("account")
            .flex()
            .items_center()
            .h(px(tokens::HEADER_ITEM_H))
            .px(px(tokens::ACCOUNT_PAD_X))
            .rounded(px(tokens::RADIUS_MD))
            .border_1()
            .border_color(if open { tokens::ACCENT } else { tokens::LINE })
            .text_size(px(tokens::ACCOUNT_FS))
            .text_color(if open { tokens::TEXT } else { tokens::TEXT_2 })
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("Account")
            .on_click(cx.listener(|this, _event, _window, cx| {
                if this.settings.open {
                    this.close_settings();
                } else {
                    let _ = this.open_settings();
                }
                cx.notify();
            }))
    }

    /// The site header: the brand, the pages, the account.
    pub(super) fn header(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(layout.header_h))
            .px(px(tokens::EDITOR_PAD_X))
            .bg(tokens::HEADER_BG)
            .child(brand("Destiny Fashion Lab").mr(px(20.0)));
        if layout.wide {
            header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .ml(px(20.0))
                        .child(header_link("Editor", true))
                        .child(header_link("Gallery", false))
                        .child(header_link("Changelog", false)),
                )
                .child(self.account(cx))
        } else {
            // The phone: the pages fold behind a Menu button, as the web's
            // header does under 760 px; the Account chip stays.
            header.child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(self.account(cx))
                    .child(ActionButton::new("Menu")),
            )
        }
    }
}
