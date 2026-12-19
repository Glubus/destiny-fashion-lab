//! The Settings panel's state on the shell: open, close, checks, downloads and polling.

use std::sync::Arc;

use crate::ui::Shell;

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
}
