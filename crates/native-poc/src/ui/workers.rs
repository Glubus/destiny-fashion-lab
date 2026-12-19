//! The background workers the shell polls and the two clocks that repaint for them.

use gpui::Context;

use super::Shell;
use crate::panel::{self, Layout};

impl Shell {
    /// The rects the shell lays out with.
    #[must_use]
    pub fn rects(&self, width: f32, height: f32) -> Layout {
        panel::layout(width, height, self.panel.collapsed)
    }

    /// Whether a worker still owes the panel something, so the watcher
    /// keeps the frames coming at its 100 ms pace (≤ 10 Hz).
    #[must_use]
    pub fn workers_busy(&self) -> bool {
        self.settings.downloading()
            || self.settings.catalog.checking
            || self.clip_loading.is_some()
            || self.detail_loading.is_some()
    }

    /// Picks up workers as they land, at most ten times a second, without
    /// blocking a drag.
    pub(super) fn watch_workers(cx: &mut Context<Self>) {
        let already = cx
            .try_global::<WorkersWatching>()
            .is_some_and(|flag| flag.0.get());
        if already {
            return;
        }
        let started = cx.default_global::<WorkersWatching>();
        started.0.set(true);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::settings::REPAINT)
                    .await;
                let more = this
                    .update(cx, |this, cx| {
                        this.poll_workers();
                        let busy = this.workers_busy();
                        if busy {
                            cx.notify();
                        } else {
                            cx.default_global::<WorkersWatching>().0.set(false);
                        }
                        busy
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Whether the worker watcher is running: globals are shared by the GPUI
/// app, so two renders cannot start two watchers.
struct WorkersWatching(std::cell::Cell<bool>);
impl gpui::Global for WorkersWatching {}
impl Default for WorkersWatching {
    fn default() -> Self {
        Self(std::cell::Cell::new(false))
    }
}

/// Whether the animation clock is running.
pub(super) struct ClockRunning(pub(super) std::cell::Cell<bool>);
impl gpui::Global for ClockRunning {}
impl Default for ClockRunning {
    fn default() -> Self {
        Self(std::cell::Cell::new(false))
    }
}
