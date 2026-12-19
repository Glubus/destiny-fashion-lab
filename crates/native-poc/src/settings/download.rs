//! The "Download all" job: its progress, its handle and its thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tgx::Body;

use super::Settings;
use super::format::bytes;
use crate::store::Net;

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Running,
    Done,
    Cancelled,
    Failed,
}

impl Phase {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "working",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

/// A download's live progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub queued: usize,
    pub done: usize,
    /// Items the store already had everything for: nothing was added.
    pub skipped: usize,
    pub failed: usize,
    /// Bytes the store gained.
    pub bytes: u64,
    /// The item being fetched.
    pub current: String,
    /// The last failure's line, when one happened.
    pub error: Option<String>,
    pub phase: Phase,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            queued: 0,
            done: 0,
            skipped: 0,
            failed: 0,
            bytes: 0,
            current: String::new(),
            error: None,
            phase: Phase::Done,
        }
    }
}

impl Progress {
    /// `done` of `queued`.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        if self.queued == 0 {
            return 0.0;
        }
        self.done as f32 / self.queued as f32
    }

    /// The line under the bar: "12 / 60 · 34.2 MiB · 5 skipped".
    #[must_use]
    pub fn line(&self) -> String {
        let mut line = format!(
            "{} / {} · {} · {} skipped",
            self.done,
            self.queued,
            bytes(self.bytes),
            self.skipped
        );
        if self.failed > 0 {
            line.push_str(&format!(" · {} failed", self.failed));
        }
        line
    }
}

/// A running download: its progress, its cancel flag and its thread.
pub struct Job {
    pub progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Job").finish_non_exhaustive()
    }
}

impl Job {
    /// The progress as it stands now.
    #[must_use]
    pub fn read(&self) -> Progress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Asks the thread to stop after the item in hand.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Whether the thread has stopped.
    #[must_use]
    pub fn finished(&self) -> bool {
        !matches!(self.read().phase, Phase::Running)
    }
}

impl Settings {
    /// Starts "Download all" for `hashes` on its own thread. The store is
    /// content-addressed, so an item the store has costs the item's JSON
    /// alone, and one it has in full is skipped: nothing is added.
    pub fn start_download(&mut self, net: Arc<Net>, origin: String, hashes: Vec<u32>) {
        if self.downloading() || hashes.is_empty() {
            return;
        }
        let progress = Arc::new(Mutex::new(Progress {
            queued: hashes.len(),
            current: String::new(),
            phase: Phase::Running,
            ..Progress::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let writer = progress.clone();
        let stop = cancel.clone();
        let thread = std::thread::spawn(move || {
            let cdn = net.cdn(&origin);
            let origin = origin.trim_end_matches('/');
            for hash in hashes {
                if stop.load(Ordering::Relaxed) {
                    if let Ok(mut p) = writer.lock() {
                        p.phase = Phase::Cancelled;
                    }
                    return;
                }
                let url = format!("{origin}/api/items/{hash}");
                let fresh = !net.store.has(&url);
                let document = crate::store::block_on(net.text(&url));
                let document = match document {
                    Ok(document) => document,
                    Err(error) => {
                        if let Ok(mut p) = writer.lock() {
                            p.done += 1;
                            p.failed += 1;
                            p.error = Some(error.to_string());
                        }
                        continue;
                    }
                };
                let (name, _, item) = match crate::item::parse_item(&document) {
                    Ok(item) => item,
                    Err(error) => {
                        if let Ok(mut p) = writer.lock() {
                            p.done += 1;
                            p.failed += 1;
                            p.error = Some(error.to_string());
                        }
                        continue;
                    }
                };
                let prefetch = crate::store::block_on(cdn.prefetch(&item, Body::Male));
                let mut added = if fresh { document.len() as u64 } else { 0 };
                let (files, skipped) = match prefetch {
                    Ok(prefetch) => {
                        added += prefetch.bytes as u64;
                        (prefetch.files, prefetch.skipped)
                    }
                    Err(error) => {
                        if let Ok(mut p) = writer.lock() {
                            p.error = Some(error.to_string());
                        }
                        (0, 0)
                    }
                };
                if let Ok(mut p) = writer.lock() {
                    p.done += 1;
                    p.bytes += added;
                    p.current.clone_from(&name);
                    if added == 0 && skipped > 0 && skipped == files {
                        p.skipped += 1;
                    }
                    if files > 0 && skipped < files && added == 0 {
                        p.failed += 1;
                    }
                }
            }
            if let Ok(mut p) = writer.lock() {
                p.phase = Phase::Done;
            }
        });
        self.job = Some(Job {
            progress,
            cancel,
            thread: Some(thread),
        });
    }
}
