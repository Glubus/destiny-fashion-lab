use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use tokio::sync::OnceCell;

use crate::{Error, compact::COMPACT};

/// Bytes the cached CDN files take. Counted once from the disk, then kept
/// up to date by every store, so a request never rescans the folder.
#[derive(Debug)]
pub(crate) struct DiskUsage {
    /// Folders of the storage the quota covers: the CDN files, not the
    /// outfit previews that share the storage.
    roots: [PathBuf; 2],
    max: u64,
    used: AtomicU64,
    scanned: OnceCell<()>,
}

impl DiskUsage {
    pub(crate) fn new(dir: &Path, max: u64) -> Self {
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
    pub(crate) async fn check_room(&self) -> Result<(), Error> {
        self.ready().await?;
        if self.used.load(Ordering::Relaxed) >= self.max {
            return Err(Error::Full);
        }
        Ok(())
    }

    /// Claims `bytes` of the quota, or refuses.
    pub(crate) async fn reserve(&self, bytes: u64) -> Result<(), Error> {
        self.ready().await?;
        self.used
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|total| *total <= self.max)
            })
            .map(|_| ())
            .map_err(|_| Error::Full)
    }

    pub(crate) fn release(&self, bytes: u64) {
        self.used.fetch_sub(bytes, Ordering::Relaxed);
    }
}
