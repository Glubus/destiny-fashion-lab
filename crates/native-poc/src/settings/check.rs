//! The version check and the per-frame poll of both background jobs.

use std::sync::{Arc, Mutex};

use super::format::clock;
use super::{CheckJob, Settings};
use crate::catalog;
use crate::store::Store;

impl Settings {
    /// Starts `Check for updates`: the catalog refresh on its own thread.
    /// `offline` reports the snapshot without reaching the network.
    pub fn start_check(&mut self, origin: &str, class: &str, offline: bool) {
        if self.check.is_some() {
            return;
        }
        self.catalog.checking = true;
        self.catalog.result = "checking…".to_owned();
        let slot = Arc::new(Mutex::new(None));
        let writer = slot.clone();
        let origin = origin.to_owned();
        let class = class.to_owned();
        let dir = self.dir.clone();
        let thread = std::thread::spawn(move || {
            let result =
                catalog::refresh(&origin, &class, &dir, offline).map_err(|error| error.to_string());
            if let Ok(mut slot) = writer.lock() {
                *slot = Some(result);
            }
        });
        self.check = Some(CheckJob {
            slot,
            thread: Some(thread),
        });
    }

    /// Reaps a finished job and picks up a landed version check. Returns
    /// whether a fresh snapshot is on disk.
    pub fn poll(&mut self, store: &Store) -> bool {
        let mut reaped = false;
        if let Some(job) = &mut self.job
            && job.finished()
            && let Some(thread) = job.thread.take()
        {
            let _ = thread.join();
            reaped = true;
        }
        if reaped {
            self.refresh_store(store);
        }
        let mut refreshed = false;
        let landed = self
            .check
            .as_ref()
            .and_then(|check| check.slot.lock().ok().and_then(|mut slot| slot.take()));
        if let Some(result) = landed {
            if let Some(check) = &mut self.check
                && let Some(thread) = check.thread.take()
            {
                let _ = thread.join();
            }
            self.check = None;
            self.catalog.checking = false;
            self.catalog.last_check = Some(clock());
            match result {
                Ok(refresh) => {
                    self.refresh_store(store);
                    self.catalog.result = catalog::report(&refresh);
                    self.catalog.local.clone_from(&refresh.new);
                    self.catalog.remote = Some(refresh.new.clone());
                    self.catalog.remote_counts =
                        Some((refresh.armor, refresh.ornaments, refresh.shaders));
                    refreshed |= refresh.wrote;
                }
                Err(error) => self.catalog.result = format!("check failed: {error}"),
            }
        }
        self.refreshed |= refreshed;
        refreshed
    }
}
