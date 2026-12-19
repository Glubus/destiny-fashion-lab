//! The disk store: `<dir>/files/<xx>/<key>.<ext>`, its index and its keys.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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
