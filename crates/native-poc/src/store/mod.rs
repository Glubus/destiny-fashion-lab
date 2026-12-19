//! The native build's content-addressed asset store: every file the shell
//! downloads (the catalog's JSON, the CDN's bundles, the item icons, the
//! skeleton and its clips) is written once under a key derived from its URL,
//! atomically, and read from disk the next time. `--offline` turns every
//! miss into an error, so a store built by one online load proves an outfit
//! can be worn again with no network at all.
//!
//! The web keeps its own cache: `viewer` only consults this store when the
//! native binary hands it one, so the wasm build is unchanged.

mod disk;
mod net;
#[cfg(test)]
mod tests;

pub use disk::{Store, default_dir};
pub use net::{Net, block_on, init, net};

/// The URL of a catalog icon: the site's own `/cdn` copy for the game's
/// icons, Bungie's for the placeholders, as `state::api::icon_url` builds
/// them for the web.
#[must_use]
pub fn icon_url(origin: &str, icon: &str) -> Option<String> {
    if icon.is_empty() {
        return None;
    }
    Some(if icon.starts_with("/common/destiny2_content/icons/") {
        format!("{}/cdn{icon}", origin.trim_end_matches('/'))
    } else {
        format!("https://www.bungie.net{icon}")
    })
}
