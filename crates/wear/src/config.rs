//! The `wear_pacing` section of the app's settings.

use serde::Deserialize;

/// Bungie lets an account change two sockets per second at most and
/// throttles beyond that: applying an outfit is a series of calls, spaced
/// and retried on throttling.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default)]
pub struct WearPacing {
    /// Wait between two socket changes.
    pub pause_ms: u64,
    /// Retries of one change that Bungie throttled.
    pub throttle_retries: u32,
    /// Longest wait before such a retry, whatever Bungie asks.
    pub throttle_wait_cap_ms: u64,
}

impl Default for WearPacing {
    fn default() -> Self {
        Self {
            pause_ms: 600,
            throttle_retries: 3,
            throttle_wait_cap_ms: 5_000,
        }
    }
}
