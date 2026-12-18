//! The app's `settings:` block in `config/<env>.yaml`.

use loco_rs::app::AppContext;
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
    pub wear_pacing: wear::WearPacing,
    /// The table of watermark → season the manifest import reads the items'
    /// seasons from; DIM's by default.
    #[serde(default = "Settings::default_season_watermarks_url")]
    pub season_watermarks_url: String,
}

impl Settings {
    /// The `settings:` block of the app's config.
    ///
    /// # Panics
    /// When the block is invalid; boot checks it.
    #[must_use]
    pub fn checked(ctx: &AppContext) -> Self {
        ctx.config
            .settings()
            .expect("config needs a valid `settings:` block (see Settings)")
    }

    fn default_season_watermarks_url() -> String {
        catalog::manifest::seasons::WATERMARKS_URL.to_owned()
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
