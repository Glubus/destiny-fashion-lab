//! The Settings panel the Account chip opens.

use std::sync::Arc;

use gpui::{Context, IntoElement, div, prelude::*};

use super::Shell;
use crate::panel::Layout;
use glubus_ui::gpui::tokens::{self, px};
use glubus_ui::gpui::{ActionButton, ActionKind, Switch};

impl Shell {
    /// The Settings panel's state.
    #[must_use]
    pub fn settings(&self) -> &crate::settings::Settings {
        &self.settings
    }

    /// Opens the Settings panel: one directory walk, no network. The time it
    /// takes is what the selftest bounds.
    pub fn open_settings(&mut self) -> std::time::Duration {
        let started = std::time::Instant::now();
        self.clear_hover();
        if !self.settings.open {
            self.settings = crate::settings::Settings::open(
                &self.net.store,
                self.snapshot.as_deref(),
                self.settings.prefs.clone(),
            );
            self.settings.open = true;
        }
        started.elapsed()
    }

    pub fn close_settings(&mut self) {
        self.settings.open = false;
        self.settings.confirm_clear = false;
    }

    /// "Check for updates": the catalog refresh on its own thread.
    pub fn start_check(&mut self) {
        let offline = self.net.store.offline();
        self.settings
            .start_check(&self.origin, &self.panel.class, offline);
    }

    /// "Download all": every shader, armor and ornament hash the snapshot
    /// has for this class.
    pub fn start_download_all(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            self.settings.notice = "no catalog snapshot: check for updates first".to_owned();
            return;
        };
        let hashes = crate::settings::Settings::walk(snapshot, &self.panel.class);
        if hashes.is_empty() {
            self.settings.notice = "the snapshot is another class's: check for updates".to_owned();
            return;
        }
        self.settings.notice.clear();
        self.settings
            .start_download(self.net.clone(), self.origin.clone(), hashes);
    }

    /// Picks up a finished job or check, a landed clip and a detail.
    /// Returns whether the snapshot on disk changed.
    pub fn poll_workers(&mut self) -> bool {
        let refreshed = self.settings.poll(&self.net.store);
        if refreshed {
            self.snapshot = crate::catalog::Snapshot::load(self.net.store.dir()).map(Arc::new);
            self.settings = crate::settings::Settings::open(
                &self.net.store,
                self.snapshot.as_deref(),
                self.settings.prefs.clone(),
            );
            self.settings.open = true;
        }
        self.poll_animation();
        self.poll_detail();
        refreshed
    }

    /// Deletes the store's files after the confirmation.
    pub fn clear_cache(&mut self) {
        self.settings.clear_cache(&self.net.store);
    }

    /// The cache's hits and misses, and what it keeps.
    #[must_use]
    pub fn cache_stats(&self) -> (u32, u32, usize) {
        (self.cache.hits, self.cache.misses, self.cache.len())
    }

    /// The Settings panel: three groups over a scrim, as the site's
    /// flyouts are drawn. The Account chip opens and closes it; escape
    /// closes it; nothing under it takes a click.
    pub(super) fn settings_panel(
        &self,
        layout: &Layout,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let info = &self.settings;
        let catalog = &info.catalog;
        let store = &info.store;
        let card_w = if layout.wide {
            tokens::FLY_W
        } else {
            (layout.stage.width() - 2.0 * tokens::INSET_SM).max(tokens::FLY_W / 2.0)
        };
        let inner_w = card_w - 2.0 * (tokens::PANEL_PAD + tokens::HAIRLINE);
        let section_title = |label: &'static str| {
            div()
                .text_size(px(tokens::SECTION_FS))
                .font_weight(tokens::weight(tokens::SECTION_WEIGHT))
                .text_color(tokens::TEXT_3)
                .child(label)
        };
        let line = |label: &'static str, value: String, weak: bool| {
            div()
                .flex()
                .flex_row()
                .gap(px(tokens::INSET_SM))
                .items_baseline()
                .child(
                    div()
                        .w(px(tokens::CARD_LINE_LABEL_W + tokens::INSET_LG))
                        .flex_shrink_0()
                        .text_size(px(tokens::FS_SM))
                        .text_color(tokens::TEXT_3)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(tokens::FS_SM))
                        .text_color(if weak { tokens::TEXT_2 } else { tokens::TEXT })
                        .text_ellipsis()
                        .child(value),
                )
        };
        let group = |title: &'static str, rows: Vec<gpui::AnyElement>| {
            let mut body = div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .child(section_title(title));
            for row in rows {
                body = body.child(row);
            }
            body
        };

        // Catalog: local against remote, the counts, the check.
        let remote = match (&catalog.remote, catalog.checking) {
            (_, true) => "checking…".to_owned(),
            (Some(remote), false) if *remote == catalog.local => {
                format!("{remote} (up to date)")
            }
            (Some(remote), false) => remote.clone(),
            (None, false) => "not checked".to_owned(),
        };
        let network = if catalog.offline {
            "Offline — the local store answers".to_owned()
        } else {
            "Online".to_owned()
        };
        let check = ActionButton::new("Check for updates")
            .disabled(catalog.checking)
            .on_press(cx.listener(|this, _event, _window, cx| {
                this.start_check();
                cx.notify();
            }));
        let last = catalog.last_check.clone().map_or_else(
            || "Last check: never".to_owned(),
            |at| format!("Last check: {at}"),
        );
        let catalog_group = group(
            "CATALOG",
            vec![
                line("Local", catalog.local.clone(), false).into_any_element(),
                line("Remote", remote, true).into_any_element(),
                line(
                    "Counts",
                    format!("{} armor · {} ornaments", catalog.armor, catalog.ornaments),
                    false,
                )
                .into_any_element(),
                line(
                    "·",
                    format!("{} shaders · {} entries", catalog.shaders, catalog.entries),
                    true,
                )
                .into_any_element(),
                match catalog.remote_counts {
                    Some((armor, ornaments, shaders)) => line(
                        "Remote",
                        format!("{armor} armor · {ornaments} ornaments · {shaders} shaders"),
                        true,
                    )
                    .into_any_element(),
                    None => div().hidden().into_any_element(),
                },
                line("State", network, true).into_any_element(),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(check)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(tokens::FS_XS))
                            .text_color(tokens::TEXT_3)
                            .child(last),
                    )
                    .into_any_element(),
                div()
                    .text_size(px(tokens::FS_SM))
                    .text_color(if catalog.result.starts_with("check failed") {
                        tokens::DANGER
                    } else {
                        tokens::TEXT_2
                    })
                    .child(if catalog.result.is_empty() {
                        "No check yet".to_owned()
                    } else {
                        catalog.result.clone()
                    })
                    .into_any_element(),
                self.settings_check_toggle(cx).into_any_element(),
            ],
        );

        // Local data: the path, the categories, download all, clear cache.
        let mut store_rows = vec![
            line("Store", store.path.clone(), true).into_any_element(),
            line(
                "Files",
                format!(
                    "{} files · {}",
                    store.files,
                    crate::settings::bytes(store.bytes)
                ),
                false,
            )
            .into_any_element(),
        ];
        for (category, files, size) in &store.categories {
            store_rows.push(
                line(
                    "·",
                    format!(
                        "{} — {} files · {}",
                        category.label(),
                        files,
                        crate::settings::bytes(*size)
                    ),
                    true,
                )
                .into_any_element(),
            );
        }
        let progress = info.progress();
        let downloading = info.downloading();
        let (bar, progress_line, cancel) = match &progress {
            Some(progress) => {
                let bar = div()
                    .h(px(tokens::METER_H))
                    .w_full()
                    .rounded(px(tokens::RADIUS_MD))
                    .bg(tokens::TRACK)
                    .child(
                        div()
                            .h_full()
                            .w(px(inner_w * progress.fraction()))
                            .rounded(px(tokens::RADIUS_MD))
                            .bg(if progress.phase == crate::settings::Phase::Failed {
                                tokens::DANGER
                            } else {
                                tokens::ACCENT
                            }),
                    )
                    .into_any_element();
                let current = if progress.current.is_empty() {
                    progress.phase.label().to_owned()
                } else {
                    format!("{} — {}", progress.phase.label(), progress.current)
                };
                let cancel =
                    ActionButton::new("Cancel")
                        .disabled(!downloading)
                        .on_press(cx.listener(|this, _event, _window, cx| {
                            this.settings.cancel_download();
                            cx.notify();
                        }));
                (
                    Some(bar),
                    Some(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(tokens::FS_SM))
                                    .text_color(tokens::TEXT)
                                    .child(progress.line()),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .text_ellipsis()
                                    .child(current),
                            )
                            .into_any_element(),
                    ),
                    Some(cancel.into_any_element()),
                )
            }
            None => (None, None, None),
        };
        let download = ActionButton::new("Download all")
            .kind(ActionKind::Primary)
            .disabled(downloading || self.snapshot.is_none())
            .on_press(cx.listener(|this, _event, _window, cx| {
                this.start_download_all();
                cx.notify();
            }));
        let clear = ActionButton::new("Clear cache")
            .disabled(store.files == 0 || downloading)
            .on_press(cx.listener(|this, _event, _window, cx| {
                this.settings.confirm_clear = true;
                cx.notify();
            }));
        let clear_row = if info.confirm_clear {
            div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .p(px(tokens::INSET_MD))
                .rounded(px(tokens::RADIUS_MD))
                .border_1()
                .border_color(tokens::DANGER)
                .child(
                    div()
                        .text_size(px(tokens::FS_SM))
                        .text_color(tokens::TEXT)
                        .child(format!(
                            "Delete {} files ({})? catalog.json stays, so the picker still works offline.",
                            store.files,
                            crate::settings::bytes(store.bytes)
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(tokens::INSET_SM))
                        .child(
                            ActionButton::new("Delete files").kind(ActionKind::Primary).on_press(cx.listener(
                                |this, _event, _window, cx| {
                                    this.clear_cache();
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            ActionButton::new("Keep files").on_press(cx.listener(
                                |this, _event, _window, cx| {
                                    this.settings.confirm_clear = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(tokens::INSET_SM))
                .child(download)
                .child(clear)
                .child(ActionButton::new("Reset to defaults").on_press(cx.listener(
                    |this, _event, _window, cx| {
                        this.settings.reset_defaults();
                        cx.notify();
                    },
                )))
                .child(if let Some(cancel) = cancel {
                    cancel
                } else {
                    div().hidden().into_any_element()
                })
                .into_any_element()
        };
        let mut local_rows = store_rows;
        if let Some(bar) = bar {
            local_rows.push(bar);
        }
        if let Some(line) = progress_line {
            local_rows.push(line);
        }
        local_rows.push(
            div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .child(clear_row)
                .child(
                    div()
                        .text_size(px(tokens::FS_XS))
                        .text_color(tokens::TEXT_3)
                        .child(if info.notice.is_empty() {
                            "Downloads are content-addressed: an item the store has is skipped."
                                .to_owned()
                        } else {
                            info.notice.clone()
                        }),
                )
                .into_any_element(),
        );
        let local_group = group("LOCAL DATA", local_rows);

        // About: the build, the GPU and the site.
        let about_group = group(
            "ABOUT",
            vec![
                line("Version", env!("CARGO_PKG_VERSION").to_owned(), false).into_any_element(),
                line("Target", crate::settings::target(), true).into_any_element(),
                line("GPU", crate::gpu::adapter(), true).into_any_element(),
                div()
                    .id("site")
                    .cursor_pointer()
                    .text_size(px(tokens::FS_SM))
                    .text_color(tokens::ACCENT)
                    .child("d2fl.prism.am")
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        cx.open_url(&this.origin);
                    }))
                    .into_any_element(),
            ],
        );

        let body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .gap(px(tokens::PANEL_GAP))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(catalog_group)
            .child(local_group)
            .child(about_group);
        let close = div()
            .id("settings-close")
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::H_MD))
            .h(px(tokens::H_MD))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("×")
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.close_settings();
                cx.notify();
            }));
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(tokens::FLY_TITLE_FS))
                    .font_weight(tokens::weight(tokens::FLY_TITLE_WEIGHT))
                    .font_family(tokens::FONT_DISPLAY)
                    .child("Settings"),
            )
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child("Destiny Fashion Lab — what this app keeps and plays"),
            );
        let card = div()
            .id("settings")
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .w(px(card_w))
            .max_h(px(
                (layout.columns_y.1 - layout.columns_y.0).max(tokens::FLY_W)
            ))
            .p(px(tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::FLY_BG)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.0),
                    px(tokens::SHADOW_3_Y),
                    tokens::SHADOW_3_COLOR.into(),
                )
                .blur_radius(px(tokens::SHADOW_3_BLUR)),
            ])
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(tokens::INSET_MD))
                    .child(title)
                    .child(close),
            )
            .child(body);
        div()
            .id("settings-scrim")
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .flex()
            .items_center()
            .justify_center()
            .p(px(tokens::INSET_MD))
            .bg(tokens::SCRIM)
            .child(card)
            .into_any_element()
    }

    /// The "Check for updates on launch" switch of the Catalog group.
    pub(super) fn settings_check_toggle(&self, cx: &mut Context<Self>) -> Switch {
        Switch::new(
            "auto-check",
            "Check for updates on launch",
            self.settings.prefs.auto_check,
        )
        .on_toggle(cx.listener(|this, _event, _window, cx| {
            let on = !this.settings.prefs.auto_check;
            this.settings.set_auto_check(on);
            cx.notify();
        }))
    }
}
