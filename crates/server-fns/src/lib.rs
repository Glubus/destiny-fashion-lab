//! What the app asks of the server, as Leptos server functions.
//!
//! One signature is the contract for both sides: the browser calls the route
//! `/rpc/<name>`, and a server render calls the body in place. The bodies
//! forward to a [`Backend`] that the server provides, so this crate holds no
//! logic and names no database; a build for the browser never sees the
//! server's dependencies.

#[cfg(feature = "ssr")]
mod backend;
mod error;
mod fns;

#[cfg(feature = "ssr")]
pub use backend::{Backend, Shared, backend, look_for_page, outfit_for_page, respond, set_cookie};
pub use error::FnError;
pub use fns::*;

/// Where every function is mounted.
pub const PREFIX: &str = "/rpc";

/// The response of the HTTP call being answered; `None` while a page is
/// rendered, whose status and headers a function must not touch.
#[cfg(feature = "ssr")]
fn rpc_options() -> Option<leptos_axum::ResponseOptions> {
    use leptos::prelude::use_context;

    let parts = use_context::<http::request::Parts>()?;
    let rest = parts.uri.path().strip_prefix(PREFIX)?;
    if rest.starts_with('/') {
        use_context::<leptos_axum::ResponseOptions>()
    } else {
        None
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::PREFIX;
    use leptos::server_fn::axum::server_fn_paths;

    /// Every function, with the method it answers.
    const FUNCTIONS: [(&str, &str); 24] = [
        ("GET", "outfit_social"),
        ("POST", "set_liked"),
        ("POST", "add_comment"),
        ("POST", "delete_comment"),
        ("POST", "set_tags"),
        ("GET", "catalog"),
        ("GET", "dice_pool"),
        ("GET", "item"),
        ("GET", "gallery"),
        ("GET", "outfit"),
        ("GET", "saved_codes"),
        ("GET", "saved_page"),
        ("GET", "my_outfits_page"),
        ("GET", "my_outfit_codes"),
        ("GET", "me"),
        ("GET", "character_outfit"),
        ("GET", "loadouts_overview"),
        ("GET", "owned"),
        ("POST", "save_outfit"),
        ("POST", "delete_outfit"),
        ("POST", "set_saved"),
        ("POST", "sign_out"),
        ("POST", "wear"),
        ("POST", "import_dim"),
    ];

    /// The routes the registry holds, as `METHOD name` of those under the
    /// prefix: the paths are API for open tabs, and a read must be `GET`
    /// only if it changes nothing.
    #[test]
    fn the_routes_are_the_documented_ones() {
        let mut found: Vec<(String, String)> = server_fn_paths()
            .filter_map(|(path, method)| {
                path.strip_prefix(PREFIX)
                    .and_then(|name| name.strip_prefix('/'))
                    .map(|name| (method.to_string(), name.to_owned()))
            })
            .collect();
        found.sort();
        let mut expected: Vec<(String, String)> = FUNCTIONS
            .iter()
            .map(|(method, name)| ((*method).to_owned(), (*name).to_owned()))
            .collect();
        expected.sort();
        assert_eq!(found, expected);
    }
}
