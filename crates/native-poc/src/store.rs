//! The native build's content-addressed asset store: every file the shell
//! downloads (the catalog's JSON, the CDN's bundles, the item icons, the
//! skeleton and its clips) is written once under a key derived from its URL,
//! atomically, and read from disk the next time. `--offline` turns every
//! miss into an error, so a store built by one online load proves an outfit
//! can be worn again with no network at all.
//!
//! The web keeps its own cache: `viewer` only consults this store when the
//! native binary hands it one, so the wasm build is unchanged.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock};

use viewer::DownloadStore;

/// The store under `%LOCALAPPDATA%/dfl/native`, or `dir` when the command
/// line names one.
pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("dfl").join("native")
}

/// Files fetched so far, and bytes read from and written to the disk.
#[derive(Debug, Default)]
pub struct Stats {
    pub hits: AtomicU64,
    pub misses: AtomicU64,
    pub written: AtomicU64,
    pub bytes_read: AtomicU64,
    pub bytes_written: AtomicU64,
}

/// The disk store: `<dir>/files/<xx>/<key>.<ext>`.
#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    /// The store's directory: `index.tsv` and `catalog.json` live beside
    /// `files/`, so clearing the cache keeps them.
    dir: PathBuf,
    offline: bool,
    pub stats: Stats,
}

impl Store {
    /// Opens (or creates) the store at `dir`.
    ///
    /// # Errors
    /// The directory could not be created.
    pub fn open(dir: &Path, offline: bool) -> Result<Arc<Self>, std::io::Error> {
        let root = dir.join("files");
        std::fs::create_dir_all(&root)?;
        Ok(Arc::new(Self {
            root,
            dir: dir.to_owned(),
            offline,
            stats: Stats::default(),
        }))
    }

    /// The directory the store lives in: `files/`, `catalog.json` and
    /// `settings.json` beside each other.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The directory the downloaded files live in.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether the URL's file is already on disk, without reading it.
    #[must_use]
    pub fn has(&self, url: &str) -> bool {
        self.path(url).exists()
    }

    /// The store's files as `(URL, bytes)`, from the index `write` keeps;
    /// a file the index does not know has `None`.
    ///
    /// # Errors
    /// A directory of the store could not be read.
    pub fn catalogue(&self) -> Result<Vec<(Option<String>, PathBuf, u64)>, std::io::Error> {
        let index = self.index();
        let mut files = Vec::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    dirs.push(entry.path());
                    continue;
                }
                let path = entry.path();
                if path.extension().and_then(std::ffi::OsStr::to_str) == Some("part") {
                    continue;
                }
                let key = path.file_stem().and_then(std::ffi::OsStr::to_str);
                let url = key.and_then(|key| index.get(key)).cloned();
                files.push((url, path, entry.metadata()?.len()));
            }
        }
        Ok(files)
    }

    /// Deletes the downloaded files (`files/**`) and the index that names
    /// them; `catalog.json`, a setting, stays. The store is usable again at
    /// once, empty.
    ///
    /// # Errors
    /// A file could not be deleted.
    pub fn clear_files(&self) -> Result<(usize, u64), std::io::Error> {
        let (files, bytes) = self.usage()?;
        std::fs::remove_dir_all(&self.root)?;
        std::fs::create_dir_all(&self.root)?;
        let _ = std::fs::remove_file(self.index_path());
        Ok((files, bytes))
    }

    /// The index of key to URL, as `write` appends it.
    fn index(&self) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        let Ok(text) = std::fs::read_to_string(self.index_path()) else {
            return map;
        };
        for line in text.lines() {
            if let Some((key, url)) = line.split_once('\t') {
                map.insert(key.to_owned(), url.to_owned());
            }
        }
        map
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join("index.tsv")
    }

    /// Appends `url` to the index, once its file exists. A failure only
    /// costs the Settings screen's categories, never the download.
    fn record(&self, url: &str) {
        use std::io::Write as _;
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.index_path())
        else {
            return;
        };
        let _ = writeln!(file, "{}\t{url}", key(url));
    }

    /// The path a URL's bytes live at.
    #[must_use]
    pub fn path(&self, url: &str) -> PathBuf {
        let key = key(url);
        self.root
            .join(&key[..2])
            .join(format!("{key}.{}", extension(url)))
    }

    /// A file's bytes as written by [`DownloadStore::write`].
    #[must_use]
    pub fn bytes(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.path(url);
        let bytes = std::fs::read(&path).ok()?;
        self.stats.hits.fetch_add(1, Ordering::Relaxed);
        self.stats
            .bytes_read
            .fetch_add(bytes.len() as u64, Ordering::Relaxed);
        Some(bytes)
    }

    /// Every file the store keeps, and their total size.
    ///
    /// # Errors
    /// A directory of the store could not be read.
    pub fn usage(&self) -> Result<(usize, u64), std::io::Error> {
        let mut files = 0;
        let mut bytes = 0;
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    dirs.push(entry.path());
                } else {
                    files += 1;
                    bytes += entry.metadata()?.len();
                }
            }
        }
        Ok((files, bytes))
    }

    #[must_use]
    pub fn offline(&self) -> bool {
        self.offline
    }
}

impl DownloadStore for Store {
    fn read(&self, url: &str) -> Option<Vec<u8>> {
        let found = self.bytes(url);
        if found.is_none() {
            self.stats.misses.fetch_add(1, Ordering::Relaxed);
        }
        found
    }

    fn write(&self, url: &str, bytes: &[u8]) {
        let path = self.path(url);
        let fresh = !path.exists();
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return;
        }
        // Temp file in the same directory, then a rename: a reader never
        // sees half a file, and a crash leaves only the temp behind.
        let temp = path.with_extension(format!("{}.part", std::process::id()));
        if std::fs::write(&temp, bytes).is_err() {
            let _ = std::fs::remove_file(&temp);
            return;
        }
        if std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
            return;
        }
        self.stats.written.fetch_add(1, Ordering::Relaxed);
        self.stats
            .bytes_written
            .fetch_add(bytes.len() as u64, Ordering::Relaxed);
        if fresh {
            self.record(url);
        }
    }

    fn contains(&self, url: &str) -> bool {
        self.has(url)
    }

    fn offline(&self) -> bool {
        self.offline
    }
}

/// The URL's key: two FNV-1a passes with different offsets, so a collision
/// needs two independent 64-bit matches. The URL carries the CDN path and
/// its content hash already.
#[must_use]
pub fn key(url: &str) -> String {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut a = 0xcbf2_9ce4_8422_2325u64;
    let mut b = 0x8422_2325_cbf2_9ce4u64;
    for byte in url.as_bytes() {
        a ^= u64::from(*byte);
        a = a.wrapping_mul(PRIME);
        b = b.rotate_left(5) ^ u64::from(*byte);
        b = b.wrapping_mul(PRIME);
    }
    format!("{a:016x}{b:016x}")
}

/// The extension of the URL's last path segment, so an icon keeps a name
/// an image decoder knows.
#[must_use]
pub fn extension(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or_default();
    match last.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() && ext.len() <= 5 => ext,
        _ => "bin",
    }
}

/// The whole native side's downloads: one client, the store, and whether
/// the network is allowed. Every fetch the shell makes goes through here or
/// through the `Cdn` it hands the store to.
pub struct Net {
    client: reqwest::Client,
    pub store: Arc<Store>,
    /// How many URLs this run asked the network for: an offline run must
    /// leave it at zero.
    pub attempts: AtomicU64,
}

impl std::fmt::Debug for Net {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Net")
            .field("store", &self.store)
            .finish_non_exhaustive()
    }
}

impl Net {
    /// Forgets the requests made so far, for a run that must prove an
    /// offline path makes none.
    pub fn reset_attempts(&self) {
        self.attempts.store(0, Ordering::Relaxed);
    }

    #[must_use]
    pub fn new(store: Arc<Store>) -> Arc<Self> {
        Arc::new(Self {
            client: reqwest::Client::new(),
            store,
            attempts: AtomicU64::new(0),
        })
    }

    /// The `Cdn` for the origin, reading and writing through the store.
    #[must_use]
    pub fn cdn(&self, origin: &str) -> viewer::Cdn {
        viewer::Cdn::server(&format!("{}/cdn", origin.trim_end_matches('/')))
            .with_store(self.store.clone())
    }

    /// A URL's bytes: from the store, else the network (unless offline).
    ///
    /// # Errors
    /// The download failed, or an offline store has no copy.
    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        if let Some(bytes) = self.store.read(url) {
            return Ok(bytes);
        }
        if self.store.offline() {
            return Err(format!("offline: {url} is not in the local store").into());
        }
        self.attempts.fetch_add(1, Ordering::Relaxed);
        let bytes = self
            .client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        self.store.write(url, &bytes);
        Ok(bytes.into())
    }

    /// A URL's text.
    ///
    /// # Errors
    /// The download failed, or an offline store has no copy.
    pub async fn text(&self, url: &str) -> Result<String, Box<dyn std::error::Error>> {
        Ok(String::from_utf8(self.bytes(url).await?)?)
    }

    /// Downloads `url` into the store unless it is there already, for the
    /// icons the UI draws by path. Returns the path, or `None` once an
    /// offline store lacks it.
    pub fn icon_path(&self, url: &str) -> Option<PathBuf> {
        let path = self.store.path(url);
        if path.exists() {
            return Some(path);
        }
        if self.store.offline() {
            return None;
        }
        block_on(self.bytes(url)).ok()?;
        Some(path)
    }
}

/// The shell's one store, opened from the command line before anything
/// loads; every fetch and every icon goes through it.
static NET: OnceLock<Arc<Net>> = OnceLock::new();

/// The process's one async runtime. A client keeps its pooled connections on
/// the runtime that opened them, so a runtime per call left the next request
/// on a dead connection, failing at once.
static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("net")
        .enable_all()
        .build()
        .expect("the network runtime starts")
});

/// Runs `future` to completion on the shared runtime, from any thread that is not one of its own.
///
/// # Panics
/// The runtime cannot start (no thread or I/O driver for the process).
pub fn block_on<F: Future>(future: F) -> F::Output {
    RUNTIME.block_on(future)
}

/// Opens the process's store. Called once, from `main`.
pub fn init(net: Arc<Net>) {
    let _ = NET.set(net);
}

/// The process's store.
#[must_use]
pub fn net() -> &'static Arc<Net> {
    NET.get()
        .expect("the store is opened before the first load")
}

/// The URL of a catalog icon: the site's own `/cdn` copy for the game's
/// icons, Bungie's for the placeholders, as `state::api::icon_url` builds
/// them for the web.
#[must_use]
pub fn icon_url(origin: &str, icon: &str) -> Option<String> {
    if icon.is_empty() {
        return None;
    }
    Some(if icon.starts_with("/common/destiny2_content/icons/") {
        format!("{}/cdn{icon}", origin.trim_end_matches('/'))
    } else {
        format!("https://www.bungie.net{icon}")
    })
}

#[cfg(test)]
mod tests {
    use super::{Store, extension, icon_url, key};
    use viewer::DownloadStore;

    fn temp_store(name: &str) -> (std::path::PathBuf, std::sync::Arc<Store>) {
        let dir =
            std::env::temp_dir().join(format!("dfl-store-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir, false).expect("the store opens");
        (dir, store)
    }

    #[test]
    fn a_write_is_a_read_next_time_and_one_file() {
        let (dir, store) = temp_store("roundtrip");
        let url = "https://example.test/cdn/common/icons/gear_helm.png";
        assert!(store.read(url).is_none());
        store.write(url, b"PNG bytes");
        assert_eq!(store.read(url).as_deref(), Some(&b"PNG bytes"[..]));
        let (files, bytes) = store.usage().expect("the store is readable");
        assert_eq!((files, bytes), (1, 9));
        assert_eq!(store.read(url).as_deref(), Some(&b"PNG bytes"[..]));
        assert_eq!(
            store.usage().expect("readable").0,
            1,
            "a hit writes nothing"
        );
        assert_eq!(
            store
                .path(url)
                .extension()
                .and_then(std::ffi::OsStr::to_str),
            Some(extension(url)),
            "the icon keeps its name"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_offline_store_refuses_a_miss_and_serves_a_hit() {
        let (dir, store) = temp_store("offline");
        store.write("https://example.test/a", b"a");
        let offline = Store::open(&dir, true).expect("the store opens");
        assert_eq!(
            offline.read("https://example.test/a").as_deref(),
            Some(&b"a"[..])
        );
        assert!(offline.read("https://example.test/b").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_icon_is_the_sites_copy_or_bungies_placeholder() {
        assert_eq!(
            icon_url(
                "https://d2fl.prism.am",
                "/common/destiny2_content/icons/a.png"
            )
            .as_deref(),
            Some("https://d2fl.prism.am/cdn/common/destiny2_content/icons/a.png")
        );
        assert_eq!(
            icon_url("https://d2fl.prism.am", "/img/placeholder.png").as_deref(),
            Some("https://www.bungie.net/img/placeholder.png")
        );
        assert_eq!(icon_url("https://d2fl.prism.am", ""), None);
    }

    #[test]
    fn keys_are_stable_distinct_and_path_shaped() {
        let one = key("https://example.test/cdn/a");
        assert_eq!(one, key("https://example.test/cdn/a"));
        assert_ne!(one, key("https://example.test/cdn/b"));
        assert_eq!(one.len(), 32);
        assert_eq!(extension("https://x/y/icon.webp?x=1"), "webp");
        assert_eq!(extension("https://x/y/noext"), "bin");
        assert_eq!(extension("https://x/y/"), "bin");
    }
}
