//! `Net`: the one client over the store, and the shared async runtime.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

use super::Store;
use viewer::DownloadStore;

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
