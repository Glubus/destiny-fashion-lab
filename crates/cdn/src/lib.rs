//! Bungie CDN files the viewer downloads, kept in the app's storage. Their
//! names are content hashes, so a stored copy never goes stale.
//!
//! [`serve`] gives a file as the site sends it (images re-encoded as WebP),
//! [`warm`] and [`warm_all`] fill the cache ahead of visitors, and
//! [`AnimatedDyes`] reads the table of the dyes the game animates.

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
use dfl_types::cdn::{CdnPath, ICONS, TEXTURES};
use futures_util::{StreamExt, stream};
use loco_rs::storage::{Storage, StorageError};
use tokio::sync::{OnceCell, Semaphore};

mod animated_dyes;
mod config;

pub use animated_dyes::{AnimatedDyes, FILE as ANIMATED_DYES_FILE};
pub use config::CdnCache;

/// Storage folder for downloads in progress, renamed once complete.
const PARTIAL: &str = "partial";

/// Storage folder of the files [`serve`] re-encodes; bump to re-encode
/// them all.
const COMPACT: &str = "webp-v2/";

/// Suffix that keeps concurrent downloads of one file apart.
static NEXT_PARTIAL: AtomicU64 = AtomicU64::new(0);

/// Whether [`serve`] re-encodes the files of `path`'s folder.
fn compacted(path: &CdnPath) -> bool {
    matches!(path.folder(), TEXTURES | ICONS)
}

/// The storage key of the file as [`serve`] gives it.
fn served_key(path: &CdnPath) -> String {
    if compacted(path) {
        format!("{COMPACT}{}", path.key())
    } else {
        path.key()
    }
}

/// Why a file could not be produced.
///
/// The requests waiting on one download all get its outcome, so the public
/// functions answer with an `Arc<Error>`: the single-flight table hands the
/// one error to every waiter instead of cloning it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Bungie has no such file (now or, from its negative cache, lately).
    #[error("Bungie's CDN has no such file")]
    NotFound,
    /// Bungie did not answer or failed.
    #[error("Bungie's CDN did not answer")]
    Unavailable(#[source] Arc<reqwest::Error>),
    /// Bungie sent a file past the size cap.
    #[error("Bungie's CDN sent a file past the size cap")]
    TooLarge,
    /// The downloads were closed before this one could start.
    #[error("the downloads are closed")]
    Closed,
    /// The cache folder is at its quota.
    #[error("the CDN cache is full")]
    Full,
    /// A texture container that does not parse or write.
    #[error("the texture container is not valid")]
    Container(#[from] tgx::Error),
    /// An image that does not decode.
    #[error("the image does not decode")]
    Decode(#[from] image::ImageError),
    /// An image that is neither PNG nor JPEG.
    #[error("neither PNG nor JPEG")]
    UnknownImageKind,
    /// The WebP encoder refused the image.
    #[error("WebP encoding failed: {0}")]
    WebP(String),
    /// A re-encoding that failed, with the file it was for.
    #[error("{file} could not be re-encoded")]
    Reencode {
        file: String,
        #[source]
        source: Box<Error>,
    },
    /// A blocking task of the cache that did not finish.
    #[error("a task of the CDN cache failed")]
    Task(#[from] tokio::task::JoinError),
    /// The storage the files are kept in failed.
    #[error("the CDN storage failed")]
    Storage(#[from] StorageError),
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

    async fn ready(&self) -> Result<(), Error> {
        self.scanned
            .get_or_try_init(|| async {
                let roots = self.roots.clone();
                let bytes = tokio::task::spawn_blocking(move || Self::scan(&roots)).await?;
                self.used.fetch_add(bytes, Ordering::Relaxed);
                Ok(())
            })
            .await
            .map(|_| ())
    }

    /// Refuses before a download when the folder has no room left at all.
    async fn check_room(&self) -> Result<(), Error> {
        self.ready().await?;
        if self.used.load(Ordering::Relaxed) >= self.max {
            return Err(Error::Full);
        }
        Ok(())
    }

    /// Claims `bytes` of the quota, or refuses.
    async fn reserve(&self, bytes: u64) -> Result<(), Error> {
        self.ready().await?;
        self.used
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|total| *total <= self.max)
            })
            .map(|_| ())
            .map_err(|_| Error::Full)
    }

    fn release(&self, bytes: u64) {
        self.used.fetch_sub(bytes, Ordering::Relaxed);
    }
}

type Flight = Arc<OnceCell<Result<Bytes, Arc<Error>>>>;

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
    /// An upstream at `base_url` (Bungie's origin) that downloads and stores
    /// within the limits of `cache`.
    ///
    /// # Panics
    /// When the TLS backend cannot start, as `reqwest::Client::new` does.
    #[must_use]
    pub fn new(base_url: &str, cache: &CdnCache) -> Self {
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
    async fn single_flight<F>(&self, key: String, produce: F) -> Result<Bytes, Arc<Error>>
    where
        F: Future<Output = Result<Bytes, Error>>,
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
        guard
            .flight
            .get_or_init(|| async { produce.await.map_err(Arc::new) })
            .await
            .clone()
    }
}

/// The file at `path`: from storage, else downloaded and stored. Requests
/// for one missing file share a single download.
///
/// # Errors
/// [`Error::NotFound`] when Bungie has no such file, [`Error::Unavailable`]
/// when Bungie fails, [`Error::Full`] when the cache is full, or a storage
/// error.
pub async fn fetch(
    storage: &Storage,
    upstream: &Upstream,
    path: &CdnPath,
) -> Result<Bytes, Arc<Error>> {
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
        store(storage, upstream, path.file(), &key, &bytes).await?;
        Ok(bytes)
    };
    upstream.single_flight(key.clone(), produce).await
}

/// The file at `path` as the site serves it: texture containers and icons
/// with their images as WebP ([`webp`]), re-encoded once and stored;
/// anything else as [`fetch`] gives it. The original of a re-encoded file
/// is read from storage when an earlier version kept it, else downloaded,
/// and not kept.
///
/// # Errors
/// Those of [`fetch`], or [`Error::Reencode`] when an image cannot be
/// re-encoded.
pub async fn serve(
    storage: &Storage,
    upstream: &Upstream,
    path: &CdnPath,
) -> Result<Bytes, Arc<Error>> {
    let convert: fn(&[u8]) -> Result<Vec<u8>, Error> = match path.folder() {
        TEXTURES => compact_textures,
        ICONS => webp,
        _ => return fetch(storage, upstream, path).await,
    };
    let key = served_key(path);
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
            .await?
            .map_err(|err| Error::Reencode {
                file: path.file().to_owned(),
                source: Box::new(err),
            })?;
        let bytes = Bytes::from(converted);
        store(storage, upstream, path.file(), &key, &bytes).await?;
        Ok(bytes)
    };
    upstream.single_flight(key.clone(), produce).await
}

/// Puts the file at `path` in storage as [`serve`] gives it, unless it is
/// there already; `true` when it had to be downloaded.
///
/// # Errors
/// Those of [`serve`].
pub async fn warm(
    storage: &Storage,
    upstream: &Upstream,
    path: &CdnPath,
) -> Result<bool, Arc<Error>> {
    if storage
        .exists(Path::new(&served_key(path)))
        .await
        .map_err(Error::from)?
    {
        return Ok(false);
    }
    serve(storage, upstream, path).await?;
    Ok(true)
}

/// Files between two progress lines of [`warm_all`].
const REPORT_EVERY: usize = 1000;

/// [`warm`] for every path, `jobs` at once, logging the progress and the
/// files that could not be cached; the run goes on past those.
pub async fn warm_all(storage: &Storage, upstream: &Upstream, paths: Vec<CdnPath>, jobs: usize) {
    let total = paths.len();
    let started = Instant::now();
    let mut results = stream::iter(paths)
        .map(|path| async move {
            let result = warm(storage, upstream, &path).await;
            (path, result)
        })
        .buffer_unordered(jobs);
    let (mut done, mut downloaded, mut failed) = (0_usize, 0_usize, 0_usize);
    while let Some((path, result)) = results.next().await {
        done += 1;
        match result {
            Ok(true) => downloaded += 1,
            Ok(false) => {}
            Err(err) => {
                failed += 1;
                tracing::warn!(
                    file = %path,
                    %err,
                    cause = ?std::error::Error::source(&*err),
                    "could not cache"
                );
            }
        }
        if done % REPORT_EVERY == 0 || done == total {
            tracing::info!(
                done,
                total,
                downloaded,
                failed,
                seconds = started.elapsed().as_secs(),
                "CDN cache"
            );
        }
    }
}

/// The stored file under `key`, if any.
async fn stored(storage: &Storage, key: &str) -> Result<Option<Bytes>, Error> {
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
) -> Result<(), Error> {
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
        return Err(err.into());
    }
    Ok(())
}

/// The container with each of its images as WebP ([`webp`]).
fn compact_textures(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let container = tgx::Container::parse(bytes)?;
    let encoded = container
        .files()
        .iter()
        .map(|file| webp(file.data))
        .collect::<Result<Vec<_>, Error>>()?;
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
pub fn webp(image: &[u8]) -> Result<Vec<u8>, Error> {
    let mut config = webp::WebPConfig::new().map_err(|()| Error::WebP("config".into()))?;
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
        return Err(Error::UnknownImageKind);
    };
    Ok(encoded.map_err(|e| Error::WebP(format!("{e:?}")))?.to_vec())
}

/// The pixels of a WebP image, as [`serve`] gives an icon; transparency is
/// dropped.
///
/// # Errors
/// [`Error::WebP`] when the bytes are not a WebP image.
pub fn decode_webp(bytes: &[u8]) -> Result<image::RgbImage, Error> {
    let not_webp = || Error::WebP("not a WebP image".into());
    let decoded = webp::Decoder::new(bytes).decode().ok_or_else(not_webp)?;
    let pixels = if decoded.is_alpha() {
        decoded
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect()
    } else {
        decoded.to_vec()
    };
    image::RgbImage::from_raw(decoded.width(), decoded.height(), pixels).ok_or_else(not_webp)
}

/// Downloads the file from Bungie, streamed and aborted past the size cap.
/// A path Bungie answered 404 to lately is not asked for again.
async fn download(upstream: &Upstream, path: &CdnPath) -> Result<Bytes, Error> {
    let shared = &upstream.shared;
    let key = path.key();
    if locked(&shared.missing).contains(&key, Instant::now()) {
        return Err(Error::NotFound);
    }
    shared.usage.check_room().await?;
    let _slot = shared
        .downloads
        .acquire()
        .await
        .map_err(|_| Error::Closed)?;

    let url = format!("{}/{key}", upstream.base_url);
    let unavailable = |err: reqwest::Error| Error::Unavailable(Arc::new(err));
    let response = upstream
        .client
        .get(&url)
        .send()
        .await
        .map_err(unavailable)?;
    if response.status() == StatusCode::NOT_FOUND {
        locked(&shared.missing).insert(key, Instant::now());
        return Err(Error::NotFound);
    }
    let mut response = response.error_for_status().map_err(unavailable)?;
    if response
        .content_length()
        .is_some_and(|length| length > shared.max_file_bytes)
    {
        return Err(Error::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unavailable)? {
        let total = u64::try_from(body.len() + chunk.len()).unwrap_or(u64::MAX);
        if total > shared.max_file_bytes {
            return Err(Error::TooLarge);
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

    fn upstream() -> Upstream {
        let cache: CdnCache =
            serde_json::from_value(serde_json::json!({ "dir": "unused" })).expect("cache settings");
        Upstream::new("http://bungie.test", &cache)
    }

    #[tokio::test]
    async fn the_waiters_of_one_flight_share_one_error() {
        let upstream = upstream();
        let failing = || async {
            // Lets the second waiter join before the outcome is there.
            tokio::task::yield_now().await;
            Err::<Bytes, _>(Error::Full)
        };
        let (first, second) = tokio::join!(
            upstream.single_flight("file".to_owned(), failing()),
            upstream.single_flight("file".to_owned(), failing()),
        );
        let (first, second) = (first.expect_err("full"), second.expect_err("full"));
        assert!(matches!(*first, Error::Full));
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn a_reencoding_names_its_file_and_keeps_the_cause() {
        use std::error::Error as _;

        let err = Error::Reencode {
            file: "texture.png".to_owned(),
            source: Box::new(Error::UnknownImageKind),
        };
        assert_eq!(err.to_string(), "texture.png could not be re-encoded");
        assert_eq!(
            err.source().map(ToString::to_string).as_deref(),
            Some("neither PNG nor JPEG")
        );
    }

    #[test]
    fn a_webp_image_decodes_to_its_pixels() {
        let jpeg = {
            let mut bytes = Vec::new();
            image::RgbImage::from_pixel(8, 4, image::Rgb([200, 40, 40]))
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Jpeg,
                )
                .expect("encodes");
            bytes
        };
        let decoded = decode_webp(&webp(&jpeg).expect("encodes")).expect("decodes");
        assert_eq!(decoded.dimensions(), (8, 4));
        let [r, g, b] = decoded.get_pixel(3, 2).0;
        assert!(r > 170 && g < 80 && b < 80, "{r} {g} {b}");
        assert!(matches!(decode_webp(b"nope"), Err(Error::WebP(_))));
    }

    #[test]
    fn webp_refuses_an_image_of_another_kind() {
        assert!(matches!(webp(b"GIF89a"), Err(Error::UnknownImageKind)));
        assert!(matches!(
            webp(b"\x89PNG\r\n\x1a\nnot a png"),
            Err(Error::Decode(_))
        ));
    }
}
