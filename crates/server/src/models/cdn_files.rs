//! Bungie CDN files the viewer downloads, kept in the app's storage. Their
//! names are content hashes, so a stored copy never goes stale.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{body::Bytes, http::StatusCode};
use loco_rs::{controller::ErrorDetail, prelude::*, storage::Storage};
use tokio::sync::{OnceCell, Semaphore};

use crate::settings::CdnCache;

/// The CDN folders the site reads: gear files, geometry, textures, the
/// Destiny 1 animations holding the guardian skeleton, and the icons of
/// items and emblems.
const FOLDERS: [&str; 5] = [
    GEAR,
    GEOMETRY,
    TEXTURES,
    "common/destiny_content/animations/",
    ICONS,
];

/// Gear files: an item's dyes and the parts of its model.
pub const GEAR: &str = "common/destiny2_content/geometry/gear/";

/// Meshes.
pub const GEOMETRY: &str = "common/destiny2_content/geometry/platform/mobile/geometry/";

/// The texture folder: containers of PNG and JPEG images, served with
/// them as WebP.
pub const TEXTURES: &str = "common/destiny2_content/geometry/platform/mobile/textures/";

/// Icons of items and emblems, one JPEG or PNG each, served as WebP.
pub const ICONS: &str = "common/destiny2_content/icons/";

/// Storage folder for downloads in progress, renamed once complete.
const PARTIAL: &str = "partial";

/// Storage folder of the files [`serve`] re-encodes; bump to re-encode
/// them all.
const COMPACT: &str = "webp-v2/";

/// Suffix that keeps concurrent downloads of one file apart.
static NEXT_PARTIAL: AtomicU64 = AtomicU64::new(0);

/// A file of one of the viewer's CDN folders: anything else is refused,
/// so the cache is no open proxy to Bungie.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CdnPath {
    folder: &'static str,
    file: String,
}

impl CdnPath {
    /// Parses `path`, relative to the CDN origin.
    #[must_use]
    pub fn parse(path: &str) -> Option<Self> {
        let (folder, file) = FOLDERS
            .iter()
            .find_map(|folder| Some((*folder, path.strip_prefix(folder)?)))?;
        let plain = !file.is_empty()
            && !file.starts_with('.')
            && file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
        plain.then(|| Self {
            folder,
            file: file.to_owned(),
        })
    }

    /// Storage keys use `/` on every platform: the local store refuses
    /// the `\` that `Path::join` puts on Windows.
    fn key(&self) -> String {
        format!("{}{}", self.folder, self.file)
    }

    /// Whether [`serve`] re-encodes it.
    fn compacted(&self) -> bool {
        matches!(self.folder, TEXTURES | ICONS)
    }

    /// The storage key of the file as [`serve`] gives it.
    fn served_key(&self) -> String {
        if self.compacted() {
            format!("{COMPACT}{}", self.key())
        } else {
            self.key()
        }
    }

    /// Media type of the file as [`serve`] gives it.
    #[must_use]
    pub fn content_type(&self) -> &'static str {
        if self.folder == ICONS {
            return "image/webp";
        }
        match self.file.rsplit_once('.').map(|(_, ext)| ext) {
            Some("js") => "application/json",
            _ => "application/octet-stream",
        }
    }
}

impl std::fmt::Display for CdnPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", self.folder, self.file)
    }
}

/// Why a file could not be produced. Cloneable, so that every request
/// waiting on one download gets the outcome.
#[derive(Debug, Clone, thiserror::Error)]
enum Fail {
    /// Bungie has no such file (now or, from its negative cache, lately).
    #[error("not found")]
    NotFound,
    /// Bungie did not answer, failed, or sent a file past the size cap.
    #[error("Bungie's CDN is unavailable")]
    Unavailable,
    /// The cache folder is at its quota.
    #[error("the CDN cache is full")]
    Full,
    #[error("{0}")]
    Internal(String),
}

impl From<Fail> for Error {
    fn from(fail: Fail) -> Self {
        match fail {
            Fail::NotFound => Self::NotFound,
            Fail::Unavailable => Self::CustomError(
                StatusCode::BAD_GATEWAY,
                ErrorDetail::new("cdn_unavailable", "Bungie's CDN did not answer"),
            ),
            Fail::Full => Self::CustomError(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorDetail::new("cdn_cache_full", "The CDN cache is full"),
            ),
            Fail::Internal(message) => Self::string(&message),
        }
    }
}

impl From<loco_rs::Error> for Fail {
    fn from(err: loco_rs::Error) -> Self {
        Self::Internal(err.to_string())
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Paths Bungie answered 404 to, oldest first. Every entry lives the same
/// time, so the insertion order is the expiry order.
#[derive(Debug)]
struct Missing {
    ttl: Duration,
    capacity: usize,
    order: VecDeque<(Instant, String)>,
    keys: HashSet<String>,
}

impl Missing {
    fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity,
            order: VecDeque::new(),
            keys: HashSet::new(),
        }
    }

    fn forget_oldest(&mut self) {
        if let Some((_, key)) = self.order.pop_front() {
            self.keys.remove(&key);
        }
    }

    fn expire(&mut self, now: Instant) {
        while self
            .order
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) >= self.ttl)
        {
            self.forget_oldest();
        }
    }

    fn contains(&mut self, key: &str, now: Instant) -> bool {
        self.expire(now);
        self.keys.contains(key)
    }

    /// Remembers `key`; at capacity, the oldest entry makes room.
    fn insert(&mut self, key: String, now: Instant) {
        self.expire(now);
        if self.capacity == 0 || self.keys.contains(&key) {
            return;
        }
        while self.order.len() >= self.capacity {
            self.forget_oldest();
        }
        self.keys.insert(key.clone());
        self.order.push_back((now, key));
    }
}

/// Bytes the cached CDN files take. Counted once from the disk, then kept
/// up to date by every store, so a request never rescans the folder.
#[derive(Debug)]
struct DiskUsage {
    /// Folders of the storage the quota covers: the CDN files, not the
    /// outfit previews that share the storage.
    roots: [PathBuf; 2],
    max: u64,
    used: AtomicU64,
    scanned: OnceCell<()>,
}

impl DiskUsage {
    fn new(dir: &Path, max: u64) -> Self {
        Self {
            roots: [dir.join("common"), dir.join(COMPACT.trim_end_matches('/'))],
            max,
            used: AtomicU64::new(0),
            scanned: OnceCell::new(),
        }
    }

    /// Bytes under `roots`, as the disk has them now.
    fn scan(roots: &[PathBuf]) -> u64 {
        let mut total = 0_u64;
        let mut folders = roots.to_vec();
        while let Some(folder) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                if meta.is_dir() {
                    folders.push(entry.path());
                } else {
                    total = total.saturating_add(meta.len());
                }
            }
        }
        total
    }

    async fn ready(&self) -> Result<(), Fail> {
        self.scanned
            .get_or_try_init(|| async {
                let roots = self.roots.clone();
                let bytes = tokio::task::spawn_blocking(move || Self::scan(&roots))
                    .await
                    .map_err(|err| Fail::Internal(err.to_string()))?;
                self.used.fetch_add(bytes, Ordering::Relaxed);
                Ok(())
            })
            .await
            .map(|_| ())
    }

    /// Refuses before a download when the folder has no room left at all.
    async fn check_room(&self) -> Result<(), Fail> {
        self.ready().await?;
        if self.used.load(Ordering::Relaxed) >= self.max {
            tracing::warn!(max = self.max, "CDN cache full, download refused");
            return Err(Fail::Full);
        }
        Ok(())
    }

    /// Claims `bytes` of the quota, or refuses.
    async fn reserve(&self, bytes: u64) -> Result<(), Fail> {
        self.ready().await?;
        self.used
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|total| *total <= self.max)
            })
            .map(|_| ())
            .map_err(|_| {
                tracing::warn!(max = self.max, bytes, "CDN cache full, file not stored");
                Fail::Full
            })
    }

    fn release(&self, bytes: u64) {
        self.used.fetch_sub(bytes, Ordering::Relaxed);
    }
}

type Flight = Arc<OnceCell<Result<Bytes, Fail>>>;

/// What every clone of an [`Upstream`] shares.
#[derive(Debug)]
struct Shared {
    max_file_bytes: u64,
    /// Files being produced: requests for one of them wait for the one
    /// that started it.
    flights: Mutex<HashMap<String, Flight>>,
    missing: Mutex<Missing>,
    downloads: Semaphore,
    usage: DiskUsage,
}

/// Removes a finished flight once its last waiter leaves, whether it got
/// the outcome or its request was dropped.
struct FlightGuard<'a> {
    flights: &'a Mutex<HashMap<String, Flight>>,
    key: String,
    flight: Flight,
}

impl Drop for FlightGuard<'_> {
    fn drop(&mut self) {
        let mut flights = locked(self.flights);
        // The map and this guard hold it: no other waiter is left.
        if Arc::strong_count(&self.flight) <= 2
            && flights
                .get(&self.key)
                .is_some_and(|flight| Arc::ptr_eq(flight, &self.flight))
        {
            flights.remove(&self.key);
        }
    }
}

/// Where missing files come from.
#[derive(Debug, Clone)]
pub struct Upstream {
    pub client: reqwest::Client,
    /// Bungie origin, without a trailing slash.
    pub base_url: String,
    shared: Arc<Shared>,
}

impl Upstream {
    /// # Panics
    /// When the TLS backend cannot start, as `reqwest::Client::new` does.
    #[must_use]
    pub fn new(settings: &crate::settings::Settings) -> Self {
        Self::with_cache(&settings.bungie_base_url, &settings.cdn_cache)
    }

    /// An upstream at `base_url` (Bungie's origin) that downloads and stores
    /// within the limits of `cache`.
    ///
    /// # Panics
    /// When the TLS backend cannot start, as `reqwest::Client::new` does.
    #[must_use]
    pub fn with_cache(base_url: &str, cache: &CdnCache) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(cache.connect_timeout_seconds))
            .timeout(Duration::from_secs(cache.request_timeout_seconds))
            .build()
            .expect("the TLS backend starts");
        Self {
            client,
            base_url: base_url.to_owned(),
            shared: Arc::new(Shared {
                max_file_bytes: cache.max_file_bytes,
                flights: Mutex::new(HashMap::new()),
                missing: Mutex::new(Missing::new(
                    Duration::from_secs(cache.missing_ttl_seconds),
                    cache.missing_max_entries,
                )),
                downloads: Semaphore::new(cache.max_concurrent_downloads.max(1)),
                usage: DiskUsage::new(Path::new(&cache.dir), cache.max_total_bytes),
            }),
        }
    }

    /// The outcome of `produce`, run once for all the concurrent calls with
    /// the same `key`. A waiter whose request is dropped hands the work to
    /// another; the last one out clears the flight.
    async fn single_flight<F>(&self, key: String, produce: F) -> Result<Bytes, Fail>
    where
        F: Future<Output = Result<Bytes, Fail>>,
    {
        let flight = locked(&self.shared.flights)
            .entry(key.clone())
            .or_default()
            .clone();
        let guard = FlightGuard {
            flights: &self.shared.flights,
            key,
            flight,
        };
        guard.flight.get_or_init(|| produce).await.clone()
    }
}

/// The file at `path`: from storage, else downloaded and stored. Requests
/// for one missing file share a single download.
///
/// # Errors
/// `NotFound` when Bungie has no such file, a 502 when Bungie fails, a 503
/// when the cache is full, or a storage error.
pub async fn fetch(storage: &Storage, upstream: &Upstream, path: &CdnPath) -> Result<Bytes> {
    let key = path.key();
    if let Some(bytes) = stored(storage, &key).await? {
        return Ok(bytes);
    }
    let produce = async {
        // The flight before ours may have stored it.
        if let Some(bytes) = stored(storage, &key).await? {
            return Ok(bytes);
        }
        let bytes = download(upstream, path).await?;
        store(storage, upstream, &path.file, &key, &bytes).await?;
        Ok(bytes)
    };
    Ok(upstream.single_flight(key.clone(), produce).await?)
}

/// The file at `path` as the site serves it: texture containers and icons
/// with their images as WebP ([`webp`]), re-encoded once and stored;
/// anything else as [`fetch`] gives it. The original of a re-encoded file
/// is read from storage when an earlier version kept it, else downloaded,
/// and not kept.
///
/// # Errors
/// Those of [`fetch`], or an internal error when an image cannot be
/// re-encoded.
pub async fn serve(storage: &Storage, upstream: &Upstream, path: &CdnPath) -> Result<Bytes> {
    let convert: fn(&[u8]) -> std::result::Result<Vec<u8>, CompactError> = match path.folder {
        TEXTURES => compact_textures,
        ICONS => webp,
        _ => return fetch(storage, upstream, path).await,
    };
    let key = path.served_key();
    if let Some(bytes) = stored(storage, &key).await? {
        return Ok(bytes);
    }
    let produce = async {
        if let Some(bytes) = stored(storage, &key).await? {
            return Ok(bytes);
        }
        let original = match stored(storage, &path.key()).await? {
            Some(bytes) => bytes,
            None => download(upstream, path).await?,
        };
        let converted = tokio::task::spawn_blocking(move || convert(&original))
            .await
            .map_err(|e| Fail::Internal(e.to_string()))?
            .map_err(|err| {
                tracing::error!(file = %path.file, error = %err, "WebP re-encoding failed");
                Fail::Internal(format!("{}: {err}", path.file))
            })?;
        let bytes = Bytes::from(converted);
        store(storage, upstream, &path.file, &key, &bytes).await?;
        Ok(bytes)
    };
    Ok(upstream.single_flight(key.clone(), produce).await?)
}

/// Puts the file at `path` in storage as [`serve`] gives it, unless it is
/// there already; `true` when it had to be downloaded.
///
/// # Errors
/// Those of [`serve`].
pub async fn warm(storage: &Storage, upstream: &Upstream, path: &CdnPath) -> Result<bool> {
    if storage.exists(Path::new(&path.served_key())).await? {
        return Ok(false);
    }
    serve(storage, upstream, path).await?;
    Ok(true)
}

/// The stored file under `key`, if any.
async fn stored(storage: &Storage, key: &str) -> Result<Option<Bytes>> {
    let key = Path::new(key);
    if !storage.exists(key).await? {
        return Ok(None);
    }
    let bytes: Vec<u8> = storage.download(key).await?;
    Ok(Some(bytes.into()))
}

/// Stores `bytes` under `key`. Written aside, then renamed: a crash
/// mid-write leaves no truncated file under the final name.
///
/// The bytes are claimed from the quota first; a full cache refuses them.
async fn store(
    storage: &Storage,
    upstream: &Upstream,
    file: &str,
    key: &str,
    bytes: &Bytes,
) -> Result<(), Fail> {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let usage = &upstream.shared.usage;
    usage.reserve(size).await?;
    let n = NEXT_PARTIAL.fetch_add(1, Ordering::Relaxed);
    let partial = format!("{PARTIAL}/{file}.{n}");
    let partial = Path::new(&partial);
    let written = async {
        storage.upload(partial, bytes).await?;
        storage.rename(partial, Path::new(key)).await
    }
    .await;
    if let Err(err) = written {
        usage.release(size);
        return Err(Fail::Internal(err.to_string()));
    }
    Ok(())
}

/// Why an image could not be re-encoded.
#[derive(Debug, thiserror::Error)]
pub enum CompactError {
    #[error(transparent)]
    Container(#[from] tgx::Error),
    #[error(transparent)]
    Decode(#[from] image::ImageError),
    #[error("neither PNG nor JPEG")]
    Unknown,
    #[error("WebP encoding failed: {0}")]
    WebP(String),
}

/// The container with each of its images as WebP ([`webp`]).
fn compact_textures(bytes: &[u8]) -> std::result::Result<Vec<u8>, CompactError> {
    let container = tgx::Container::parse(bytes)?;
    let encoded = container
        .files()
        .iter()
        .map(|file| webp(file.data))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let files = container
        .files()
        .iter()
        .zip(&encoded)
        .map(|(file, webp)| tgx::File {
            name: file.name,
            data: webp,
        })
        .collect();
    Ok(tgx::Container::new(container.version, container.identifier, files).to_bytes()?)
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";

/// `image` as WebP. A PNG goes lossless: the same RGBA pixels, about a
/// third smaller. A JPEG, already lossy, goes lossy at quality 90: about
/// 28 % smaller, 45 dB PSNR (median) from the JPEG's own pixels, where
/// lossless WebP would be three times the JPEG.
///
/// # Errors
/// An image that is neither PNG nor JPEG, or does not decode.
pub fn webp(image: &[u8]) -> std::result::Result<Vec<u8>, CompactError> {
    let mut config = webp::WebPConfig::new().map_err(|()| CompactError::WebP("config".into()))?;
    let encoded = if image.starts_with(PNG_SIGNATURE) {
        let pixels =
            image::load_from_memory_with_format(image, image::ImageFormat::Png)?.into_rgba8();
        config.lossless = 1;
        // Effort 3 of 6: nearly the smallest files, about 10 ms a texture.
        config.method = 3;
        config.quality = 50.0;
        // Keeps the color of transparent pixels, which shaders read.
        config.exact = 1;
        webp::Encoder::from_rgba(pixels.as_raw(), pixels.width(), pixels.height())
            .encode_advanced(&config)
    } else if image.starts_with(JPEG_SIGNATURE) {
        let pixels =
            image::load_from_memory_with_format(image, image::ImageFormat::Jpeg)?.into_rgb8();
        config.lossless = 0;
        config.method = 4;
        config.quality = 90.0;
        webp::Encoder::from_rgb(pixels.as_raw(), pixels.width(), pixels.height())
            .encode_advanced(&config)
    } else {
        return Err(CompactError::Unknown);
    };
    Ok(encoded
        .map_err(|e| CompactError::WebP(format!("{e:?}")))?
        .to_vec())
}

/// Downloads the file from Bungie, streamed and aborted past the size cap.
/// A path Bungie answered 404 to lately is not asked for again.
async fn download(upstream: &Upstream, path: &CdnPath) -> Result<Bytes, Fail> {
    let shared = &upstream.shared;
    let key = path.key();
    if locked(&shared.missing).contains(&key, Instant::now()) {
        return Err(Fail::NotFound);
    }
    shared.usage.check_room().await?;
    let _slot = shared
        .downloads
        .acquire()
        .await
        .map_err(|_| Fail::Unavailable)?;

    let url = format!("{}/{key}", upstream.base_url);
    let unavailable = |err: reqwest::Error| {
        tracing::warn!(%url, error = %err, "CDN download failed");
        Fail::Unavailable
    };
    let response = upstream
        .client
        .get(&url)
        .send()
        .await
        .map_err(unavailable)?;
    if response.status() == StatusCode::NOT_FOUND {
        locked(&shared.missing).insert(key, Instant::now());
        return Err(Fail::NotFound);
    }
    let mut response = response.error_for_status().map_err(unavailable)?;
    let too_large = || {
        tracing::warn!(%url, max = shared.max_file_bytes, "CDN file too large, download aborted");
        Fail::Unavailable
    };
    if response
        .content_length()
        .is_some_and(|length| length > shared.max_file_bytes)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unavailable)? {
        let total = u64::try_from(body.len() + chunk.len()).unwrap_or(u64::MAX);
        if total > shared.max_file_bytes {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgets_missing_paths_after_their_time_and_the_oldest_past_the_capacity() {
        let start = Instant::now();
        let mut missing = Missing::new(Duration::from_secs(10), 2);
        missing.insert("a".into(), start);
        missing.insert("b".into(), start + Duration::from_secs(1));
        assert!(missing.contains("a", start + Duration::from_secs(9)));

        // A third entry pushes the oldest out.
        missing.insert("c".into(), start + Duration::from_secs(2));
        assert!(!missing.contains("a", start + Duration::from_secs(3)));
        assert!(missing.contains("b", start + Duration::from_secs(3)));
        assert_eq!(missing.order.len(), 2);

        // Each entry expires on its own clock.
        assert!(!missing.contains("b", start + Duration::from_secs(11)));
        assert!(missing.contains("c", start + Duration::from_secs(11)));
        assert!(!missing.contains("c", start + Duration::from_secs(12)));
        assert!(missing.keys.is_empty() && missing.order.is_empty());
    }

    #[test]
    fn accepts_files_of_the_viewer_folders_only() {
        let texture = "common/destiny2_content/geometry/platform/mobile/textures/ab12_3.tgxm.bin";
        let parsed = CdnPath::parse(texture).expect("texture path");
        assert_eq!(parsed.content_type(), "application/octet-stream");
        let icon = CdnPath::parse("common/destiny2_content/icons/ab12.jpg").expect("icon path");
        assert_eq!(icon.content_type(), "image/webp");
        assert!(CdnPath::parse("common/destiny2_content/geometry/gear/x.js").is_some());
        assert!(
            CdnPath::parse("common/destiny_content/animations/destiny_player_skeleton.js")
                .is_some()
        );

        for refused in [
            "common/destiny2_content/geometry/gear/",
            "common/destiny2_content/geometry/gear/../../../Platform/User",
            "common/destiny2_content/geometry/gear/sub/x.js",
            "common/destiny2_content/geometry/gear/.hidden",
            "common/destiny2_content/sandbox/x.js",
            "Platform/Destiny2/Manifest/",
        ] {
            assert_eq!(CdnPath::parse(refused), None, "{refused}");
        }
    }
}
