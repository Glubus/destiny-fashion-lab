use dfl_types::{account, owned::Inventory};
use leptos::{
    prelude::server,
    server_fn::codec::{GetUrl, Json},
};

use crate::FnError;

/// Who is signed in, and whether signing in is offered. Signed out and not
/// configured are answers, not errors.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn me() -> Result<account::Me, FnError> {
    forward!(private me())
}

/// What the signed-in account owns.
///
/// # Errors
/// `Unauthorized` when signed out.
#[server(prefix = "/rpc", input = GetUrl)]
pub async fn owned() -> Result<Inventory, FnError> {
    forward!(private owned())
}

/// Ends the session and clears its cookie.
///
/// # Errors
/// Only server failures.
#[server(prefix = "/rpc", input = Json)]
pub async fn sign_out() -> Result<(), FnError> {
    let (backend, who) = crate::backend::backend()?;
    let cookie = crate::backend::respond(backend.sign_out(&who).await)?;
    if let Some(cookie) = cookie {
        crate::backend::set_cookie(&cookie);
    }
    Ok(())
}
