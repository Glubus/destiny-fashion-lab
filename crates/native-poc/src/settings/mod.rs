//! The Settings panel the web app has no page for: the catalog's version
//! against the server's, what the local store holds and how to fill it, and
//! what this build is. State and worker threads only; `ui.rs` draws it.
//!
//! A download runs on its own thread and publishes through a `Mutex`, so
//! the stage keeps answering drags; the panel reads it at most ten times a
//! second ([`REPAINT`]) and never blocks on the network.

mod category;
mod check;
mod download;
mod format;
mod info;
mod preferences;
mod state;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::catalog;

pub use category::Category;
pub use download::{Job, Phase, Progress};
pub use format::{bytes, entry_count, target};
pub use info::{CatalogInfo, StoreInfo};
pub use preferences::Preferences;
use std::time::Duration;

/// How often the panel picks up a running job: ten repaints a second at
/// most, so the progress bar moves without starving the GPU.
pub const REPAINT: Duration = Duration::from_millis(100);

/// A version check in flight.
struct CheckJob {
    slot: Arc<Mutex<Option<Result<catalog::Refresh, String>>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The Settings panel.
pub struct Settings {
    pub open: bool,
    pub catalog: CatalogInfo,
    pub store: StoreInfo,
    pub job: Option<Job>,
    check: Option<CheckJob>,
    /// The Clear cache confirmation is showing.
    pub confirm_clear: bool,
    pub prefs: Preferences,
    /// The check brought a fresh snapshot: the shell reloads it.
    refreshed: bool,
    /// The last store action's line, under the Local data rows.
    pub notice: String,
    dir: PathBuf,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Settings")
            .field("catalog", &self.catalog)
            .field("store", &self.store)
            .field("job", &self.job.as_ref().map(Job::read))
            .finish_non_exhaustive()
    }
}
