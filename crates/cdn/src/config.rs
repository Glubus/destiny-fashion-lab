//! The `cdn_cache` section of the app's settings.

use serde::Deserialize;

/// Copies of the Bungie CDN files the viewer downloads.
#[derive(Debug, Clone, Deserialize)]
pub struct CdnCache {
    /// Folder of the app's storage, relative to the working directory.
    pub dir: String,
    /// Most bytes the cached CDN files (`common/` and `webp-v2/` of `dir`)
    /// may take: past it, files not cached yet are refused with a 503 while
    /// cached ones keep being served. Other folders of the storage (outfit
    /// previews) are not counted. The disk may be shared with other sites.
    #[serde(default = "CdnCache::default_max_total_bytes")]
    pub max_total_bytes: u64,
    /// Largest file downloaded from Bungie; a bigger one is aborted.
    #[serde(default = "CdnCache::default_max_file_bytes")]
    pub max_file_bytes: u64,
    /// Seconds to connect to Bungie's CDN.
    #[serde(default = "CdnCache::default_connect_timeout_seconds")]
    pub connect_timeout_seconds: u64,
    /// Seconds for a whole download from Bungie, body included.
    #[serde(default = "CdnCache::default_request_timeout_seconds")]
    pub request_timeout_seconds: u64,
    /// Downloads from Bungie at once, whatever the number of visitors.
    #[serde(default = "CdnCache::default_max_concurrent_downloads")]
    pub max_concurrent_downloads: usize,
    /// Seconds a path Bungie answered 404 to is answered 404 without asking
    /// Bungie again.
    #[serde(default = "CdnCache::default_missing_ttl_seconds")]
    pub missing_ttl_seconds: u64,
    /// Most such paths remembered; the oldest are forgotten first.
    #[serde(default = "CdnCache::default_missing_max_entries")]
    pub missing_max_entries: usize,
    /// Most files one `/cdn/bundle` request may name (duplicates count).
    #[serde(default = "CdnCache::default_bundle_max_files")]
    pub bundle_max_files: usize,
    /// Most bytes one `/cdn/bundle` response may hold, repeated files
    /// included; a bigger one is refused with a 413.
    #[serde(default = "CdnCache::default_bundle_max_bytes")]
    pub bundle_max_bytes: u64,
    /// `/cdn` requests one client may send at once: the burst, then one
    /// more every `rate_replenish_millis`.
    #[serde(default = "CdnCache::default_rate_burst")]
    pub rate_burst: u32,
    /// Milliseconds before a client regains one `/cdn` request.
    #[serde(default = "CdnCache::default_rate_replenish_millis")]
    pub rate_replenish_millis: u64,
}

impl CdnCache {
    const fn default_max_total_bytes() -> u64 {
        16 << 30
    }
    const fn default_max_file_bytes() -> u64 {
        64 << 20
    }
    const fn default_connect_timeout_seconds() -> u64 {
        5
    }
    const fn default_request_timeout_seconds() -> u64 {
        120
    }
    const fn default_max_concurrent_downloads() -> usize {
        16
    }
    const fn default_missing_ttl_seconds() -> u64 {
        600
    }
    const fn default_missing_max_entries() -> usize {
        10_000
    }
    const fn default_bundle_max_files() -> usize {
        128
    }
    const fn default_bundle_max_bytes() -> u64 {
        64 << 20
    }
    const fn default_rate_burst() -> u32 {
        120
    }
    const fn default_rate_replenish_millis() -> u64 {
        250
    }
}
