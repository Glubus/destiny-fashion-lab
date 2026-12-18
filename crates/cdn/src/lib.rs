//! Bungie CDN files the viewer downloads, kept in the app's storage. Their
//! names are content hashes, so a stored copy never goes stale.
//!
//! [`serve`] gives a file as the site sends it (images re-encoded as WebP),
//! [`warm`] and [`warm_all`] fill the cache ahead of visitors, and
//! [`AnimatedDyes`] reads the table of the dyes the game animates.

mod animated_dyes;
mod compact;
mod config;
mod disk;
mod error;
mod flight;
mod missing;
mod serve;
mod upstream;

pub use animated_dyes::{AnimatedDyes, FILE as ANIMATED_DYES_FILE};
pub use compact::{decode_webp, webp};
pub use config::CdnCache;
pub use error::Error;
pub use serve::{fetch, serve, warm, warm_all};
pub use upstream::Upstream;
