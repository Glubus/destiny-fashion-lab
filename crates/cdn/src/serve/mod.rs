mod disk;

use std::{path::Path, sync::Arc, time::Instant};

use axum::body::Bytes;
use dfl_types::cdn::CdnPath;
use futures_util::{StreamExt, stream};
use loco_rs::storage::Storage;

use self::disk::{store, stored};
use crate::{
    Error, Upstream,
    compact::{converter, served_key},
};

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
        let bytes = upstream.download(path).await?;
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
    let Some(convert) = converter(path) else {
        return fetch(storage, upstream, path).await;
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
            None => upstream.download(path).await?,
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
