//! Opening a picker and paging it: the snapshot, the fetch and the detail line.

use std::time::Duration;

use gpui::Context;

use crate::log::detail;
use crate::panel::{self, Target};
use crate::ui::Shell;

impl Shell {
    /// Another page of the open picker: the same query, the next `page`.
    pub(in crate::ui) fn load_more(&mut self, cx: &mut Context<Self>) {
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
    pub(in crate::ui) fn open(&mut self, target: Target, cx: &mut Context<Self>) {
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
}
