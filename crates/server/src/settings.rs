//! The app's `settings:` block in `config/<env>.yaml`.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    /// Key the Bungie tokens of the sessions are encrypted with at rest
    /// (`TOKEN_KEY`). Required: a server without a valid one does not start.
    pub token_key: TokenKey,
    /// Origin of the Bungie API and CDN, without a trailing slash.
    pub bungie_base_url: String,
    pub outfit_rate: OutfitRate,
    pub site: Site,
    pub cdn_cache: CdnCache,
    /// Networks (CIDR, or a single address) of the reverse proxies that
    /// reach the app. `X-Forwarded-For` is read only when the connection
    /// comes from one of them, and then its right-most entry, the address
    /// the proxy saw, is the client. Any other peer, and an empty list (the
    /// default), make the peer itself the client: its header is the peer's
    /// to forge. Used by the `/cdn` rate limit and the view count.
    #[serde(default)]
    pub trusted_proxies: Vec<String>,
    /// Bungie.net OAuth application; sign-in is off while it is empty.
    #[serde(default)]
    pub bungie: Bungie,
    /// Marks cookies `Secure`: on wherever the site is served over HTTPS.
    #[serde(default)]
    pub secure_cookies: bool,
    /// How fast outfits are applied to a character in game.
    #[serde(default)]
    pub wear_pacing: WearPacing,
}

/// Why a `TOKEN_KEY` is not usable. Never quotes the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TokenKeyError {
    #[error("TOKEN_KEY is not set")]
    Missing,
    #[error("TOKEN_KEY is not valid base64")]
    NotBase64,
    #[error("TOKEN_KEY must decode to exactly {} bytes", TokenKey::LEN)]
    WrongLength,
}

/// A 256-bit key, given as base64 (`openssl rand -base64 32`).
#[derive(Clone, PartialEq, Eq)]
pub struct TokenKey([u8; TokenKey::LEN]);

impl TokenKey {
    /// Length of the key, in bytes.
    pub const LEN: usize = 32;

    /// Reads a key from its base64 form.
    ///
    /// # Errors
    /// When the value is empty, not base64, or not 32 bytes long.
    pub fn parse(encoded: &str) -> Result<Self, TokenKeyError> {
        let encoded = encoded.trim();
        if encoded.is_empty() {
            return Err(TokenKeyError::Missing);
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| TokenKeyError::NotBase64)?;
        <[u8; Self::LEN]>::try_from(bytes)
            .map(Self)
            .map_err(|_| TokenKeyError::WrongLength)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; Self::LEN] {
        &self.0
    }
}

/// Keeps the key out of logs.
impl std::fmt::Debug for TokenKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TokenKey(<redacted>)")
    }
}

impl<'de> Deserialize<'de> for TokenKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        Self::parse(&encoded).map_err(serde::de::Error::custom)
    }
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

/// Credentials of the application registered at bungie.net/en/Application
/// (confidential OAuth client).
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Bungie {
    pub api_key: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Bungie {
    /// Whether every credential is set.
    #[must_use]
    pub fn configured(&self) -> bool {
        [&self.api_key, &self.client_id, &self.client_secret]
            .iter()
            .all(|value| !value.trim().is_empty())
    }
}

/// Keeps the secrets out of logs.
impl std::fmt::Debug for Bungie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bungie")
            .field("client_id", &self.client_id)
            .field("configured", &self.configured())
            .finish_non_exhaustive()
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(len: usize) -> String {
        STANDARD.encode(vec![7_u8; len])
    }

    #[test]
    fn a_key_is_32_bytes_of_base64() {
        let key = TokenKey::parse(&encoded(32)).expect("key");
        assert_eq!(key.as_bytes(), &[7_u8; 32]);
        let padded = format!(" {}\n", encoded(32));
        assert_eq!(TokenKey::parse(&padded).expect("key"), key);
    }

    #[test]
    fn a_missing_or_malformed_key_is_refused() {
        // What production gets when `TOKEN_KEY` is set to nothing.
        assert_eq!(TokenKey::parse(""), Err(TokenKeyError::Missing));
        assert_eq!(TokenKey::parse("  "), Err(TokenKeyError::Missing));
        assert_eq!(
            TokenKey::parse("not base64!"),
            Err(TokenKeyError::NotBase64)
        );
        assert_eq!(
            TokenKey::parse(&encoded(31)),
            Err(TokenKeyError::WrongLength)
        );
        assert_eq!(
            TokenKey::parse(&encoded(33)),
            Err(TokenKeyError::WrongLength)
        );
    }

    #[test]
    fn the_settings_block_does_not_load_without_a_valid_key() {
        #[derive(Deserialize)]
        struct Block {
            #[allow(dead_code)]
            token_key: TokenKey,
        }
        let load =
            |key: &str| serde_json::from_value::<Block>(serde_json::json!({ "token_key": key }));
        assert!(load("").is_err());
        assert!(load("c2hvcnQ=").is_err());
        assert!(load(&encoded(32)).is_ok());
        assert!(serde_json::from_value::<Block>(serde_json::json!({})).is_err());
    }

    #[test]
    fn debug_never_shows_the_key() {
        let key = TokenKey::parse(&encoded(32)).expect("key");
        assert_eq!(format!("{key:?}"), "TokenKey(<redacted>)");
    }
}
