//! The phone layout: the stage on top, the tab row, one column under it.

use std::sync::Arc;

use gpui::{Context, FocusHandle, IntoElement, RenderImage, div, prelude::*};

use super::Shell;
use crate::panel::{Layout, PhoneTab};
use glubus_ui::gpui::Segmented;
use glubus_ui::gpui::tokens::{self, px};

impl Shell {
    /// The phone layout: the stage on top, the tabs, then one column (or the
    /// picker, below the stage, while one is open).
    pub(super) fn phone(
        &self,
        layout: &Layout,
        frame: Option<Arc<RenderImage>>,
        focus: &FocusHandle,
        search: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let (stage_top, stage_bottom) = layout.phone_stage_y;
        let folded = self.panel.phone_folded;
        let (_, panel_bottom) = layout.phone_panel_y;
        // Folded, the stage takes the panel's room but leaves the tab row
        // (and its gap) under it, as the web's folded grid does.
        let stage_h = if folded {
            panel_bottom - stage_top - tokens::H_MD - tokens::INSET_SM
        } else {
            stage_bottom - stage_top
        };
        let stage = self.stage(frame, layout.stage.width(), stage_h, focus, None, cx);
        let below = if let Some(target) = self.panel.open_target() {
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(self.picker(target, layout.stage.width(), search, cx))
                .into_any_element()
        } else {
            let selected = PhoneTab::ALL
                .iter()
                .position(|tab| *tab == self.panel.phone_tab);
            let tabs = Segmented::new(
                "phone-tabs",
                PhoneTab::ALL.iter().map(|tab| tab.label()),
                selected,
            )
            .on_select(cx.listener(|this, index: &usize, _window, cx| {
                this.panel.phone_tab = PhoneTab::ALL[*index];
                cx.notify();
            }));
            let fold = div()
                .id("phone-fold")
                .flex()
                .items_center()
                .justify_center()
                .w(px(tokens::H_MD))
                .h(px(tokens::H_MD))
                .rounded_full()
                .border_1()
                .border_color(tokens::LINE)
                .text_size(px(tokens::FS_MD))
                .text_color(tokens::TEXT_2)
                .cursor_pointer()
                .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
                .child(if folded { "^" } else { "v" })
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.panel.phone_folded = !this.panel.phone_folded;
                    cx.notify();
                }));
            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tokens::INSET_SM))
                .child(div().flex_1().min_w_0().child(tabs))
                .child(fold);
            if folded {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(tokens::INSET_SM))
                    .child(row)
                    .into_any_element()
            } else {
                let panel = match self.panel.phone_tab {
                    PhoneTab::Armor => self.armor_column(layout, cx),
                    PhoneTab::Look | PhoneTab::Pose => self.outfit_column(layout, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(tokens::INSET_SM))
                    .child(row)
                    .child(
                        div()
                            .id("phone-panel")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(panel),
                    )
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(tokens::INSET_SM))
            .p(px(tokens::INSET_SM))
            .child(stage)
            .child(below)
    }
}
