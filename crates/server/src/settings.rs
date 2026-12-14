//! The app's `settings:` block in `config/<env>.yaml`.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    /// Key the Bungie tokens of the sessions are encrypted with at rest
    /// (`TOKEN_KEY`). Required: a server without a valid one does not start.
    pub token_key: accounts::TokenKey,
    /// The Bungie API: its origin (`bungie_base_url`) and the OAuth
    /// application (`bungie`); sign-in is off while that is empty.
    #[serde(flatten)]
    pub bungie: bungie::Config,
    pub outfit_rate: OutfitRate,
    pub site: Site,
    pub cdn_cache: cdn::CdnCache,
    /// Networks (CIDR, or a single address) of the reverse proxies that
    /// reach the app. `X-Forwarded-For` is read only when the connection
    /// comes from one of them, and then its right-most entry, the address
    /// the proxy saw, is the client. Any other peer, and an empty list (the
    /// default), make the peer itself the client: its header is the peer's
    /// to forge. Used by the `/cdn` rate limit and the view count.
    #[serde(default)]
    pub trusted_proxies: Vec<String>,
    /// Marks cookies `Secure`: on wherever the site is served over HTTPS.
    #[serde(default)]
    pub secure_cookies: bool,
    /// How fast outfits are applied to a character in game.
    #[serde(default)]
    pub wear_pacing: WearPacing,
}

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

/// Output of `cargo leptos build`.
#[derive(Debug, Clone, Deserialize)]
pub struct Site {
    /// Folder holding `pkg/` (the wasm bundle and stylesheet), relative to
    /// the working directory.
    pub root: String,
    /// Origin the site is reached at, without a trailing slash: the
    /// absolute URLs of `og:` tags (previews need them) start with it.
    pub public_url: String,
}

/// What an account may store: outfits are saved signed in only. Creations
/// allowed per account: `burst` at once, then one more every
/// `replenish_seconds`; and at most `max_per_account` outfits kept at a
/// time.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct OutfitRate {
    pub replenish_seconds: u64,
    pub burst: u32,
    pub max_per_account: u64,
}
