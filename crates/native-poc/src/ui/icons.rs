//! The icons the panel draws: which ones, their downloads and their files.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui::Context;

use super::Shell;
use crate::panel::{self, Entry};
use crate::store;

impl Shell {
    /// The icons the panel shows: the slots', the weapon's, the picker's.
    pub(super) fn icons(&self) -> Vec<String> {
        let mut icons = Vec::new();
        let mut push = |entry: Option<&Entry>| {
            if let Some(icon) = entry.and_then(|entry| entry.icon.clone()) {
                icons.push(icon);
            }
        };
        for slot in 0..panel::SLOTS.len() {
            push(self.panel.ornaments[slot].as_ref());
            push(self.panel.slots[slot].as_ref());
        }
        push(self.panel.weapon.as_ref());
        push(self.panel.shader.as_ref());
        for entry in &self.panel.entries {
            push(Some(entry));
        }
        icons
    }

    /// Downloads the icons the panel will draw, off the UI thread, and
    /// repaints as they land: a tile shows its icon once the store has it.
    pub(super) fn start_icon_downloads(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .icons()
            .into_iter()
            .filter(|icon| !self.icons_asked.contains(icon))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let mut urls = Vec::new();
        for icon in wanted {
            self.icons_asked.insert(icon.clone());
            if let Some(url) = store::icon_url(&self.origin, &icon) {
                urls.push(url);
            }
        }
        if urls.is_empty() {
            return;
        }
        let left = self.icons_pending.clone();
        left.fetch_add(urls.len(), Ordering::SeqCst);
        let net = self.net.clone();
        // Six at a time: a picker's page is a hundred small files, and one
        // thread leaves half of them as letters when the first frame paints.
        let workers = urls.len().min(6);
        let queue = std::sync::Arc::new(std::sync::Mutex::new(urls.into_iter()));
        for _ in 0..workers {
            let net = net.clone();
            let queue = queue.clone();
            let left = left.clone();
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|mut queue| queue.next());
                    let Some(url) = next else {
                        break;
                    };
                    let _ = net.icon_path(&url);
                    left.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
        cx.spawn(async move |_this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
                let running = _this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.icons_pending.load(Ordering::SeqCst)
                    })
                    .unwrap_or(0);
                if running == 0 {
                    break;
                }
            }
        })
        .detach();
    }

    /// The store's path for an icon, once it is on disk.
    pub(super) fn icon_path(&self, icon: &str) -> Option<PathBuf> {
        let url = store::icon_url(&self.origin, icon)?;
        let path = self.net.store.path(&url);
        path.exists().then_some(path)
    }

    /// The icon file of `entry` once it is on disk, for its tile.
    pub(super) fn entry_icon(&self, entry: Option<&Entry>) -> Option<PathBuf> {
        self.icon_path(entry?.icon.as_deref()?)
    }
}
