//! The app's `settings:` block in `config/<env>.yaml`.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    /// Key the Bungie tokens of the sessions are encrypted with at rest
    /// (`TOKEN_KEY`). Required: a server without a valid one does not start.
    pub token_key: TokenKey,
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
