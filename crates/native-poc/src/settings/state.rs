//! Opening the panel and the small actions on its state.

use super::format::{bytes, entry_count};
use super::{CatalogInfo, Job, Preferences, Progress, Settings, StoreInfo};
use crate::catalog::Snapshot;
use crate::panel::Entry;
use crate::store::Store;

impl Settings {
    /// Opens the panel's state: the snapshot's version and counts, and what
    /// the store holds. No network, no file downloaded, one directory walk.
    #[must_use]
    pub fn open(store: &Store, snapshot: Option<&Snapshot>, prefs: Preferences) -> Self {
        let store_info = StoreInfo::read(store).unwrap_or_else(|_| StoreInfo {
            path: store.root().display().to_string(),
            ..StoreInfo::default()
        });
        let mut catalog = CatalogInfo {
            offline: store.offline(),
            local: "none".to_owned(),
            ..CatalogInfo::default()
        };
        if let Some(snapshot) = snapshot {
            catalog.local.clone_from(&snapshot.version);
            catalog.armor = snapshot
                .slots
                .iter()
                .map(|lists| i64::try_from(lists.armor.len()).unwrap_or(i64::MAX))
                .sum();
            catalog.ornaments = snapshot
                .slots
                .iter()
                .map(|lists| i64::try_from(lists.ornaments.len()).unwrap_or(i64::MAX))
                .sum();
            catalog.shaders = i64::try_from(snapshot.shader_list.len()).unwrap_or(i64::MAX);
            catalog.entries = entry_count(snapshot);
        }
        Self {
            open: false,
            catalog,
            store: store_info,
            job: None,
            check: None,
            confirm_clear: false,
            prefs,
            refreshed: false,
            notice: String::new(),
            dir: store.dir().to_owned(),
        }
    }

    /// Re-reads the store's files; after a download or a clear.
    pub fn refresh_store(&mut self, store: &Store) {
        if let Ok(info) = StoreInfo::read(store) {
            self.store = info;
        }
    }

    /// The progress of the running job, or the last one's.
    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        self.job.as_ref().map(Job::read)
    }

    /// Whether a download is running.
    #[must_use]
    pub fn downloading(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.finished())
    }

    /// Asks a running download to stop.
    pub fn cancel_download(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    /// Deletes the store's files, keeping `catalog.json` and the settings,
    /// as the confirmation says.
    pub fn clear_cache(&mut self, store: &Store) {
        match store.clear_files() {
            Ok((files, size)) => {
                self.notice = format!("cleared {} files, {}", files, bytes(size));
                self.catalog.result.clear();
                self.job = None;
            }
            Err(error) => self.notice = format!("clear failed: {error}"),
        }
        self.confirm_clear = false;
        self.refresh_store(store);
    }

    /// Restores the preferences to their defaults and forgets the last
    /// check's line.
    pub fn reset_defaults(&mut self) {
        self.prefs = Preferences::default();
        let _ = self.prefs.save(&self.dir);
        self.catalog.last_check = None;
        self.catalog.result.clear();
        self.notice = "defaults restored".to_owned();
        self.confirm_clear = false;
    }

    /// Sets `auto_check` and writes it.
    pub fn set_auto_check(&mut self, on: bool) {
        self.prefs.auto_check = on;
        let _ = self.prefs.save(&self.dir);
    }

    /// The hashes "Download all" walks: the current class's shaders, armor
    /// and ornaments in the snapshot, each once.
    #[must_use]
    pub fn walk(snapshot: &Snapshot, class: &str) -> Vec<u32> {
        if snapshot.class != class {
            return Vec::new();
        }
        let mut hashes = Vec::new();
        let mut push = |entries: &Vec<Entry>| {
            for entry in entries {
                if !hashes.contains(&entry.hash) {
                    hashes.push(entry.hash);
                }
            }
        };
        push(&snapshot.shader_list);
        for lists in &snapshot.slots {
            push(&lists.armor);
            push(&lists.ornaments);
        }
        hashes
    }
}
