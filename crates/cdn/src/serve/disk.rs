use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use axum::body::Bytes;
use loco_rs::storage::Storage;

use crate::{Error, Upstream};

/// Storage folder for downloads in progress, renamed once complete.
const PARTIAL: &str = "partial";

/// Suffix that keeps concurrent downloads of one file apart.
static NEXT_PARTIAL: AtomicU64 = AtomicU64::new(0);

/// The stored file under `key`, if any.
pub(crate) async fn stored(storage: &Storage, key: &str) -> Result<Option<Bytes>, Error> {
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
pub(crate) async fn store(
    storage: &Storage,
    upstream: &Upstream,
    file: &str,
    key: &str,
    bytes: &Bytes,
) -> Result<(), Error> {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let usage = upstream.usage();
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
