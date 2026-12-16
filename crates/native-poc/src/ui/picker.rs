//! The picker flyout: its tabs, search, filters, tiles and pager.

use std::time::Duration;

use gpui::{Context, FocusHandle, IntoElement, div, prelude::*};

use super::Shell;
use crate::log::detail;
use crate::panel::{self, Target};
use dfl_types::outfit::Kind;
use glubus_ui::gpui::tokens::{self, px};
use glubus_ui::gpui::{ActionButton, ActionKind, ItemTile, Segmented};

impl Shell {
    /// Another page of the open picker: the same query, the next `page`.
    pub(super) fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.panel.open_target() else {
            return;
        };
        let query = format!(
            "{}&page={}",
            target.query(&self.panel.class),
            self.panel.page + 2
        );
        let origin = self.origin.clone();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(None));
        let writer = queue.clone();
        std::thread::spawn(move || {
            let page = panel::fetch_page(&origin, &query);
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(page);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let landed = queue.lock().ok().and_then(|mut slot| slot.take());
                let Some((entries, totals)) = landed else {
                    continue;
                };
                this.update(cx, |this, cx| {
                    this.panel.append(entries);
                    this.panel.totals = totals;
                    this.start_icon_downloads(cx);
                    cx.notify();
                })
                .ok();
                break;
            }
        })
        .detach();
        cx.notify();
    }

    /// Opens a picker and fetches its list off the UI thread.
    pub(super) fn open(&mut self, target: Target, cx: &mut Context<Self>) {
        let Some(query) = self.click_tile(target) else {
            cx.notify();
            return;
        };
        // The snapshot answers first: no network, no wait.
        if let Some(entries) = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.entries_for(target, &self.panel.class))
            .filter(|entries| !entries.is_empty())
        {
            let started = std::time::Instant::now();
            let count = entries.len();
            self.set_picker(entries);
            detail!(
                "ui: picker {count} entries from the snapshot in {:?}",
                started.elapsed()
            );
            self.start_icon_downloads(cx);
            cx.notify();
            return;
        }
        let origin = self.origin.clone();
        let queue = std::sync::Arc::new(std::sync::Mutex::new(None));
        let writer = queue.clone();
        std::thread::spawn(move || {
            let page = panel::fetch_page(&origin, &query);
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(page);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let landed = queue.lock().ok().and_then(|mut slot| slot.take());
                let Some((entries, totals)) = landed else {
                    continue;
                };
                this.update(cx, |this, cx| {
                    this.panel.set_page(entries, totals);
                    if let Some(target) = this.panel.picker
                        && let Some(hash) = this.current_hash(target)
                    {
                        this.ensure_detail(hash);
                    }
                    this.start_icon_downloads(cx);
                    cx.notify();
                })
                .ok();
                break;
            }
        })
        .detach();
        if let Some(hash) = self.current_hash(target) {
            self.ensure_detail(hash);
            if !self.details.contains_key(&hash) {
                self.details.insert(
                    hash,
                    panel::Detail {
                        hash,
                        name: self
                            .panel
                            .entries
                            .iter()
                            .find(|entry| entry.hash == hash)
                            .map_or_else(String::new, |entry| entry.name.clone()),
                        kind: target.kind.label().to_owned(),
                        slot: target.slot.map(|slot| panel::SLOTS[slot].to_owned()),
                        season: None,
                        source: None,
                        owned: None,
                    },
                );
            }
        }
        cx.notify();
    }

    /// The picker: a plate beside the stage's top, with its tabs, its search,
    /// its filters and the results as tiles.
    pub(super) fn picker(
        &self,
        target: Target,
        stage_w: f32,
        search: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let width = tokens::FLY_W.min(stage_w - 2.0 * tokens::FLY_INSET);
        let kinds: Vec<Kind> = match target.slot {
            Some(_) => vec![Kind::Armor, Kind::Ornament, Kind::Shader],
            None => vec![Kind::Weapon, Kind::Shader],
        };
        let selected = kinds.iter().position(|kind| *kind == target.kind);
        let labels: Vec<&'static str> = kinds.iter().map(|kind| kind.label()).collect();
        let slot = target.slot;
        let tabs = Segmented::new("picker-kinds", labels, selected).on_select(cx.listener(
            move |this, index: &usize, _window, cx| {
                this.open(
                    Target {
                        slot,
                        kind: kinds[*index],
                    },
                    cx,
                );
                cx.notify();
            },
        ));
        let close = div()
            .id("fly-close")
            .flex()
            .items_center()
            .justify_center()
            .w(px(tokens::FLY_TOOL))
            .h(px(tokens::FLY_TOOL))
            .rounded_full()
            .border_1()
            .border_color(tokens::LINE)
            .text_color(tokens::TEXT_2)
            .cursor_pointer()
            .hover(|style| style.bg(tokens::WASH_HOVER).text_color(tokens::TEXT))
            .child("×")
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.panel.close();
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
                    .child(target.title()),
            )
            .child(
                div()
                    .text_size(px(tokens::FLY_SUB_FS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(format!("Equipped: {}", self.equipped(target))),
            );
        let filter = self.panel.filter.clone();
        let search_row = div()
            .id("search")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .h(px(tokens::H_MD))
            .px(px(tokens::INSET_MD))
            .rounded(px(tokens::RADIUS_MD))
            .border_1()
            .border_color(if self.search_focused {
                tokens::ACCENT
            } else {
                tokens::LINE
            })
            .bg(tokens::PLATE)
            .cursor_pointer()
            .track_focus(search)
            .child(
                div()
                    .text_size(px(tokens::FS_MD))
                    .text_color(tokens::TEXT_3)
                    .child("⌕"),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(tokens::FS_MD))
                    .text_color(if filter.is_empty() {
                        tokens::TEXT_3
                    } else {
                        tokens::TEXT
                    })
                    .child(if filter.is_empty() {
                        "Search".to_owned()
                    } else {
                        format!("{filter}▏")
                    }),
            )
            .when(!filter.is_empty(), |row| {
                row.child(ActionButton::new("Clear").on_press(cx.listener(
                    |this, _event, _window, cx| {
                        this.panel.set_filter("");
                        cx.notify();
                    },
                )))
            })
            .on_click(cx.listener(|this, _event, window, cx| {
                this.search_focused = true;
                if let Some(handle) = this.search_focus.clone() {
                    window.focus(&handle, cx);
                }
                cx.notify();
            }));
        // The web's SortControl: the order's name, and a button that turns
        // it round. The catalog serves one order per name (by name), so the
        // menu offers the names the app can sort locally.
        let sort_button = ActionButton::new(self.panel.sort.label()).on_press(cx.listener(
            |this, _event, _window, cx| {
                let at = panel::Sort::ALL
                    .iter()
                    .position(|sort| *sort == this.panel.sort)
                    .unwrap_or(0);
                this.panel.sort = panel::Sort::ALL[(at + 1) % panel::Sort::ALL.len()];
                cx.notify();
            },
        ));
        let reverse = ActionButton::new(if self.panel.sort_reversed {
            "Z→A"
        } else {
            "A→Z"
        })
        .on_press(cx.listener(|this, _event, _window, cx| {
            this.panel.sort_reversed = !this.panel.sort_reversed;
            cx.notify();
        }));
        let active = self.panel.filters_active();
        let filters = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::INSET_SM))
            .child(
                ActionButton::new("Filters")
                    .kind(ActionKind::primary_if(active > 0))
                    .on_press(cx.listener(|this, _event, _window, cx| {
                        this.panel.filters_open = !this.panel.filters_open;
                        cx.notify();
                    })),
            )
            .child(if active > 0 {
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::ACCENT)
                    .child(format!("{active} on"))
                    .into_any_element()
            } else {
                div().hidden().into_any_element()
            })
            .child(
                div()
                    .ml_auto()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .child("Sort"),
            )
            .child(sort_button)
            .child(reverse);
        let shader_tab = target.kind == Kind::Shader;
        let filter_menu = if self.panel.filters_open {
            let mut menu = div()
                .flex()
                .flex_col()
                .gap(px(tokens::INSET_SM))
                .p(px(tokens::INSET_MD))
                .rounded(px(tokens::RADIUS_MD))
                .border_1()
                .border_color(tokens::LINE)
                .bg(tokens::PLATE);
            if shader_tab {
                let effect = self.panel.with_effect;
                let mut swatches = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tokens::INSET_SM));
                for (index, color) in dfl_types::catalog::ShaderColor::ALL.into_iter().enumerate() {
                    let picked = self.panel.colors.contains(&color);
                    swatches = swatches.child(
                        div()
                            .id(("swatch", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(tokens::H_SM))
                            .h(px(tokens::H_SM))
                            .rounded(px(tokens::RADIUS_MD))
                            .border_1()
                            .border_color(if picked {
                                tokens::ACCENT
                            } else {
                                tokens::BORDER_STRONG
                            })
                            .bg(tokens::hex(color.swatch()))
                            .cursor_pointer()
                            .child(if picked {
                                "✓".to_owned()
                            } else {
                                String::new()
                            })
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.panel
                                    .toggle_color(dfl_types::catalog::ShaderColor::ALL[index]);
                                cx.notify();
                            })),
                    );
                }
                let with_effect = ActionButton::new("With effect")
                    .kind(ActionKind::primary_if(effect))
                    .on_press(cx.listener(|this, _event, _window, cx| {
                        this.panel.with_effect = !this.panel.with_effect;
                        cx.notify();
                    }));
                let clear = ActionButton::new("Clear filters")
                    .disabled(active == 0)
                    .on_press(cx.listener(|this, _event, _window, cx| {
                        this.panel.clear_filters();
                        cx.notify();
                    }));
                menu = menu
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tokens::INSET_SM))
                            .child(with_effect)
                            .child(
                                div()
                                    .ml_auto()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .child("Colors · up to 2"),
                            )
                            .child(clear),
                    )
                    .child(swatches);
            } else {
                menu = menu.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(tokens::FS_SM))
                                .text_color(tokens::TEXT_2)
                                .child("Owned only"),
                        )
                        .child(
                            div()
                                .text_size(px(tokens::FS_XS))
                                .text_color(tokens::TEXT_3)
                                .child("Needs a Bungie sign-in: not available in this build."),
                        ),
                );
            }
            Some(menu)
        } else {
            None
        };
        let entries = self.panel.filtered_entries();
        let inner = width - 2.0 * (tokens::FLY_PAD + tokens::HAIRLINE);
        let columns = ((inner + tokens::RESULTS_GAP_X)
            / (tokens::RESULTS_MIN + tokens::RESULTS_GAP_X))
            .floor()
            .max(1.0) as usize;
        let column_w =
            (inner - (columns.saturating_sub(1)) as f32 * tokens::RESULTS_GAP_X) / columns as f32;
        let mut grid = div()
            .id("entries")
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::RESULTS_GAP_Y))
            .gap(px(tokens::RESULTS_GAP_X))
            .flex_1()
            .min_h_0()
            .pb(px(tokens::INSET_LG))
            .overflow_y_scroll();
        for (index, entry) in entries.iter().enumerate() {
            let worn = self.equipped(target) == entry.name;
            let tile = ItemTile::fill(
                ("entry", entry.hash),
                self.entry_icon(Some(entry)),
                column_w,
            )
            .selected(worn)
            .caption(entry.name.clone());
            let tile = self
                .with_hover_card(tile, (*entry).clone(), cx)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.clear_hover();
                    if this.click_entry(index) {
                        if let Some(status) = this.begin_reload() {
                            this.status = status;
                        }
                        Self::watch(cx);
                    }
                    cx.notify();
                }));
            grid = grid.child(tile);
        }
        // The last page was full and the catalog did not say it was the
        // last: there may be more. A snapshot is complete for its class, so
        // it never offers more; a short page never does either.
        let more = if self.panel.has_more() {
            ActionButton::new("Load more")
                .on_press(cx.listener(|this, _event, _window, cx| this.load_more(cx)))
                .into_any_element()
        } else {
            div().hidden().into_any_element()
        };
        let details = self.detail_text(target);
        let count = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(px(tokens::RESULTS_COUNT_FS))
            .text_color(tokens::TEXT_3)
            .child({
                let total = self
                    .panel
                    .totals
                    .map_or(entries.len() as u64, |(_, items)| items);
                let pages = self.panel.totals.map_or_else(
                    || format!("page {}", self.panel.page + 1),
                    |(pages, _)| {
                        if pages <= 1 {
                            format!("page {}", self.panel.page + 1)
                        } else {
                            format!("page {} of {pages}", self.panel.page + 1)
                        }
                    },
                );
                format!("{total} items · {pages}")
            })
            .child(more);
        div()
            .absolute()
            .top(px(tokens::FLY_TOP))
            .left(px(tokens::FLY_INSET))
            .bottom(px(tokens::FLY_INSET))
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::FLY_PAD))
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
            .child(tabs)
            .child(search_row)
            .child(filters)
            .child(match filter_menu {
                Some(menu) => menu,
                None => div().hidden(),
            })
            .child(grid)
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(details),
            )
            .child(count)
    }
}
