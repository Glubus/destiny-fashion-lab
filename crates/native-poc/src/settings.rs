//! The Settings panel the web app has no page for: the catalog's version
//! against the server's, what the local store holds and how to fill it, and
//! what this build is. State and worker threads only; `ui.rs` draws it.
//!
//! A download runs on its own thread and publishes through a `Mutex`, so
//! the stage keeps answering drags; the panel reads it at most ten times a
//! second ([`REPAINT`]) and never blocks on the network.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tgx::Body;

use crate::catalog::{self, Snapshot};
use crate::panel::Entry;
use crate::store::{Net, Store};

/// How often the panel picks up a running job: ten repaints a second at
/// most, so the progress bar moves without starving the GPU.
pub const REPAINT: Duration = Duration::from_millis(100);

/// The preferences the panel writes: `<data-dir>/settings.json`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Preferences {
    /// Fetch the catalog version when the app starts. On by default, as the
    /// app always did before the panel existed.
    #[serde(default = "yes")]
    pub auto_check: bool,
}

fn yes() -> bool {
    true
}

impl Default for Preferences {
    fn default() -> Self {
        Self { auto_check: true }
    }
}

impl Preferences {
    /// The preferences at `dir`, or the defaults when the file is absent or
    /// does not read.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the preferences, creating `dir`.
    ///
    /// # Errors
    /// The directory or the file could not be written.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("settings.json"), serde_json::to_vec_pretty(self)?)
    }
}

/// What the catalog version check found, as the panel shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogInfo {
    /// The snapshot's version, or `none`.
    pub local: String,
    /// The version `/api/manifest` served, once checked.
    pub remote: Option<String>,
    /// What the server said it imported, once checked: armor, ornaments,
    /// shaders. Kept apart from the local snapshot's own counts.
    pub remote_counts: Option<(i64, i64, i64)>,
    pub armor: i64,
    pub ornaments: i64,
    pub shaders: i64,
    /// Entries the snapshot holds.
    pub entries: usize,
    pub offline: bool,
    /// The local time of the last check, `HH:MM:SS`.
    pub last_check: Option<String>,
    /// The one line the check reported.
    pub result: String,
    pub checking: bool,
}

/// One kind of file in the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Catalog,
    Icons,
    Gear,
    Meshes,
    Textures,
    Bundles,
    Rig,
    Other,
}

impl Category {
    pub const ALL: [Self; 8] = [
        Self::Catalog,
        Self::Icons,
        Self::Gear,
        Self::Meshes,
        Self::Textures,
        Self::Bundles,
        Self::Rig,
        Self::Other,
    ];

    /// What the panel calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Catalog => "Catalog",
            Self::Icons => "Icons",
            Self::Gear => "Gear",
            Self::Meshes => "Meshes",
            Self::Textures => "Textures",
            Self::Bundles => "Bundles",
            Self::Rig => "Skeleton & clips",
            Self::Other => "Other",
        }
    }

    /// The category of a file the index predates (its URL is lost): the
    /// extension says the icons and the clips, and a bundle's own first
    /// bytes say whether it leads with a gear file, a texture container or
    /// the item's JSON. A bundle holding gear, mesh and textures is
    /// `Bundles`.
    #[must_use]
    pub fn infer(path: &std::path::Path) -> Self {
        use std::io::Read as _;
        let ext = path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default();
        match ext {
            "jpg" | "jpeg" | "png" | "webp" => return Self::Icons,
            "js" => return Self::Rig,
            "tgxm" => return Self::Meshes,
            _ => {}
        }
        let Ok(mut file) = std::fs::File::open(path) else {
            return Self::Other;
        };
        let mut head = [0u8; 16];
        let read = file.read(&mut head).unwrap_or(0);
        if read == 0 {
            return Self::Other;
        }
        if head[0] == b'{' {
            return Self::Catalog;
        }
        if ext == "bin" && read >= 8 {
            let length = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let body = &head[4..];
            let leads_gear = (length as u64) < path.metadata().map_or(0, |meta| meta.len())
                && (body[0] == b'{' || body[0] == 0xEF || body.starts_with(b"\r\n"));
            if leads_gear {
                return Self::Gear;
            }
            if body.starts_with(b"TGXM") {
                return Self::Textures;
            }
            return Self::Bundles;
        }
        Self::Other
    }

    /// The category of a URL the store wrote; the catalog's own JSON, the
    /// `/cdn` bundles and the animations are told apart by their paths.
    #[must_use]
    pub fn of(url: Option<&str>) -> Self {
        let Some(url) = url else {
            return Self::Other;
        };
        if url.contains("/api/") {
            return Self::Catalog;
        }
        if url.contains("/geometry/gear/") {
            return Self::Gear;
        }
        if url.contains("/platform/mobile/geometry/") {
            return Self::Meshes;
        }
        if url.contains("/platform/mobile/textures/") {
            return Self::Textures;
        }
        if url.contains("/icons/") || url.contains("/img/") {
            return Self::Icons;
        }
        if url.contains("/animations/") {
            return Self::Rig;
        }
        Self::Other
    }
}

/// What the store holds: the total and each category.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreInfo {
    pub path: String,
    pub files: usize,
    pub bytes: u64,
    /// Files and bytes per category, in [`Category::ALL`] order, empty
    /// categories left out.
    pub categories: Vec<(Category, usize, u64)>,
}

impl StoreInfo {
    /// Reads the store's directory.
    ///
    /// # Errors
    /// A directory of the store could not be read.
    pub fn read(store: &Store) -> std::io::Result<Self> {
        let files = store.catalogue()?;
        let mut categories: Vec<(Category, usize, u64)> = Category::ALL
            .iter()
            .map(|&category| (category, 0, 0))
            .collect();
        let mut bytes = 0u64;
        for (url, path, size) in &files {
            bytes += *size;
            let category = match url.as_deref() {
                Some(url) => Category::of(Some(url)),
                None => Category::infer(path),
            };
            let at = categories
                .iter()
                .position(|(known, _, _)| *known == category)
                .unwrap_or(0);
            categories[at].1 += 1;
            categories[at].2 += *size;
        }
        categories.retain(|(_, count, _)| *count > 0);
        Ok(Self {
            path: store.root().display().to_string(),
            files: files.len(),
            bytes,
            categories,
        })
    }
}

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
    thread: Option<std::thread::JoinHandle<()>>,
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
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let Ok(runtime) = runtime else {
                if let Ok(mut p) = writer.lock() {
                    p.phase = Phase::Failed;
                }
                return;
            };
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
                let document = runtime.block_on(net.text(&url));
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
                let prefetch = runtime.block_on(cdn.prefetch(&item, Body::Male));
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

    /// Asks a running download to stop.
    pub fn cancel_download(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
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

/// The entries a snapshot holds, for the counts.
#[must_use]
pub fn entry_count(snapshot: &Snapshot) -> usize {
    snapshot.shader_list.len()
        + snapshot
            .slots
            .iter()
            .map(|lists| lists.armor.len() + lists.ornaments.len())
            .sum::<usize>()
}

/// The current time as `HH:MM:SS` (UTC: the machine's clock has no zone
/// here).
#[must_use]
pub fn clock() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let day = secs % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        day / 3600,
        day % 3600 / 60,
        day % 60
    )
}

/// A byte count as the panel writes it: `842 B`, `48.2 KiB`, `7.4 MiB`.
#[must_use]
pub fn bytes(count: u64) -> String {
    if count < 1024 {
        format!("{count} B")
    } else if count < 1024 * 1024 {
        format!("{:.1} KiB", count as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", count as f64 / 1_048_576.0)
    }
}

/// What the settings panel's target line says: the build's target.
#[must_use]
pub fn target() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::{Category, Preferences, Progress, Settings, StoreInfo, bytes, clock, target, yes};
    use crate::store::Store;
    use viewer::DownloadStore as _;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dfl-settings-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_url_falls_into_its_category() {
        assert_eq!(
            Category::of(Some("https://x/api/items/1")),
            Category::Catalog
        );
        assert_eq!(
            Category::of(Some("https://x/api/manifest")),
            Category::Catalog
        );
        assert_eq!(
            Category::of(Some(
                "https://x/cdn/bundle?files=common/destiny2_content/geometry/gear/a.js"
            )),
            Category::Gear
        );
        assert_eq!(
            Category::of(Some(
                "https://x/common/destiny2_content/geometry/platform/mobile/geometry/a.tgxm"
            )),
            Category::Meshes
        );
        assert_eq!(
            Category::of(Some(
                "https://x/common/destiny2_content/geometry/platform/mobile/textures/a.tgxm.bin"
            )),
            Category::Textures
        );
        assert_eq!(
            Category::of(Some("https://x/cdn/common/destiny2_content/icons/a.jpg")),
            Category::Icons
        );
        assert_eq!(
            Category::of(Some(
                "https://x/common/destiny_content/animations/destiny_player_skeleton.js"
            )),
            Category::Rig
        );
        assert_eq!(Category::of(None), Category::Other);
    }

    #[test]
    fn a_store_reads_its_files_into_categories() {
        let dir = temp("store");
        let store = Store::open(&dir, false).expect("the store opens");
        store.write("https://x/api/items/1", b"{}");
        store.write(
            "https://x/cdn/common/destiny2_content/icons/a.jpg",
            b"icon!",
        );
        store.write(
            "https://x/cdn/bundle?files=common/destiny2_content/geometry/gear/a.js",
            b"gear",
        );
        let info = StoreInfo::read(&store).expect("the store reads");
        assert_eq!((info.files, info.bytes), (3, 11));
        assert_eq!(
            info.categories,
            vec![
                (Category::Catalog, 1, 2),
                (Category::Icons, 1, 5),
                (Category::Gear, 1, 4),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opening_the_panel_is_one_directory_walk_and_no_network() {
        let dir = temp("open");
        let store = Store::open(&dir, false).expect("the store opens");
        store.write("https://x/api/items/1", b"{}");
        let settings = Settings::open(&store, None, Preferences::default());
        assert_eq!(settings.store.files, 1);
        assert_eq!(settings.catalog.local, "none");
        assert_eq!(settings.catalog.entries, 0);
        assert!(!settings.catalog.offline);
        assert!(settings.prefs.auto_check);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_preferences_round_trip_and_default_to_checking() {
        let dir = temp("prefs");
        assert!(Preferences::load(&dir).auto_check);
        Preferences { auto_check: false }
            .save(&dir)
            .expect("the preferences save");
        assert!(!Preferences::load(&dir).auto_check);
        assert!(yes());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_lines_are_numbers() {
        let progress = Progress {
            queued: 60,
            done: 12,
            skipped: 5,
            failed: 1,
            bytes: 3_456_789,
            current: "Helmet".to_owned(),
            error: None,
            phase: super::Phase::Running,
        };
        assert_eq!(progress.line(), "12 / 60 · 3.3 MiB · 5 skipped · 1 failed");
        assert!((progress.fraction() - 0.2).abs() < 1e-6);
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.0 KiB");
        assert_eq!(bytes(1_048_576), "1.0 MiB");
        assert_eq!(clock().len(), 12, "HH:MM:SS UTC");
        assert!(target().contains(' '));
    }
}
