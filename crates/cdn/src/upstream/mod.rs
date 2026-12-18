use std::{
    collections::HashMap,
    future::Future,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use axum::{body::Bytes, http::StatusCode};
use dfl_types::cdn::CdnPath;
use tokio::sync::Semaphore;

use crate::{CdnCache, Error};
use flight::{Flight, FlightGuard};
use missing::Missing;
use usage::DiskUsage;

mod flight;
mod missing;
mod usage;

/// Locks `mutex`, ignoring a poisoning.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What every clone of an [`Upstream`] shares.
#[derive(Debug)]
pub(crate) struct Shared {
    max_file_bytes: u64,
    /// Files being produced: requests for one of them wait for the one
    /// that started it.
    flights: Mutex<HashMap<String, Flight>>,
    missing: Mutex<Missing>,
    downloads: Semaphore,
    usage: DiskUsage,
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
    pub(crate) async fn single_flight<F>(
        &self,
        key: String,
        produce: F,
    ) -> Result<Bytes, Arc<Error>>
    where
        F: Future<Output = Result<Bytes, Error>>,
    {
        FlightGuard::join(&self.shared.flights, key)
            .outcome(produce)
            .await
    }

    /// The cache quota; `store` claims bytes from it.
    pub(crate) fn usage(&self) -> &DiskUsage {
        &self.shared.usage
    }

    /// Downloads the file from Bungie, streamed and aborted past the size cap.
    /// A path Bungie answered 404 to lately is not asked for again.
    pub(crate) async fn download(&self, path: &CdnPath) -> Result<Bytes, Error> {
        let shared = &self.shared;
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

        let url = format!("{}/{key}", self.base_url);
        let unavailable = |err: reqwest::Error| Error::Unavailable(Arc::new(err));
        let response = self.client.get(&url).send().await.map_err(unavailable)?;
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
