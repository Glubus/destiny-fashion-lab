use crate::stage::browser::state::CDN_CLIENT;
use viewer::Cdn;

/// The server's copy of Bungie's CDN (`/cdn`), same origin.
const CDN_PATH: &str = "/cdn";

/// Absolute URL of the server's CDN copy: reqwest wants absolute URLs.
pub(in crate::stage::browser) fn cdn_base() -> String {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    format!("{origin}{CDN_PATH}")
}

/// The client of the server's CDN copy, shared by everything that loads
/// models.
pub fn cdn() -> Cdn {
    CDN_CLIENT.with(Clone::clone)
}
