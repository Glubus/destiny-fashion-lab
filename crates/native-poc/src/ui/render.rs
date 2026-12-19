//! `Shell`'s render: the header, the three columns or the phone stack, and the overlays.

use gpui::{Context, IntoElement, Render, Window, div, prelude::*};

use super::Shell;
use glubus_ui::gpui::tokens::{self, px};

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(status) = self.poll_reload() {
            self.status = status;
        }
        self.poll_workers();
        if self.workers_busy() {
            Self::watch_workers(cx);
        }
        if self.panel.playing && self.clip.is_some() {
            Self::run_clock(cx);
        }
        let _owed = self.take_stage_redraw();
        self.start_icon_downloads(cx);
        let bounds = window.bounds().size;
        let width: f32 = bounds.width.into();
        let height: f32 = bounds.height.into();
        self.window_size = (width, height);
        let layout = self.rects(width, height);
        self.phone_now = !layout.wide;
        let scale = window.scale_factor();
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let search = self
            .search_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let header = self.header(&layout, cx);
        let body = if layout.wide {
            let (top, bottom) = layout.columns_y;
            let column_h = (bottom - top).max(1.0);
            let stage_w = (layout.stage.right - layout.stage.left).max(1.0);
            let frame = self.frame_for([
                (stage_w * scale).max(1.0) as u32,
                (column_h * scale).max(1.0) as u32,
            ]);
            let picker = self
                .panel
                .open_target()
                .map(|target| self.picker(target, stage_w, &search, cx));
            self.set_stage_geometry((layout.stage.left, layout.columns_y.0), (stage_w, column_h));
            let stage = self.stage(frame, stage_w, column_h, &focus, picker, cx);
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .gap(px(tokens::EDITOR_GAP))
                .px(px(tokens::EDITOR_PAD_X))
                .pt(px(tokens::EDITOR_PAD_TOP))
                .pb(px(tokens::EDITOR_PAD_BOTTOM))
                .child(self.armor_column(&layout, cx))
                .child(stage)
                .child(self.outfit_column(&layout, cx))
        } else {
            let (stage_top, stage_bottom) = layout.phone_stage_y;
            let stage_w = (layout.stage.right - layout.stage.left).max(1.0);
            let frame = self.frame_for([
                (stage_w * scale).max(1.0) as u32,
                ((stage_bottom - stage_top) * scale).max(1.0) as u32,
            ]);
            self.set_stage_geometry(
                (tokens::INSET_SM, stage_top),
                (stage_w, (stage_bottom - stage_top).max(1.0)),
            );
            self.phone(&layout, frame, &focus, &search, cx)
        };
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(tokens::BG)
            .text_color(tokens::TEXT)
            .font_family(tokens::FONT_BODY)
            .text_size(px(tokens::FS_MD))
            .child(header)
            .child(body);
        if !self.settings.open && self.hover.is_some() {
            root = root.child(self.hover_card());
        }
        if self.settings.open {
            let panel = self.settings_panel(&layout, cx);
            root = root.child(panel);
        }
        root
    }
}
