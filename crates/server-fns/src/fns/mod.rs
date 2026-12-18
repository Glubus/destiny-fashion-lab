//! The server functions: every call the app makes to the server.
//!
//! Each one is `/rpc/<name>`. Reads are `GET` with flat arguments in the
//! query; everything that changes data is a `POST` of JSON (the default form
//! encoding is one a page of another site can send). A body only forwards to
//! the server's [`Backend`](crate::Backend); it is not compiled for the
//! browser, which gets a stub that calls the route with `fetch`.
//!
//! The session is never an argument: the server reads it from the request.
//! Reads of an account answer `Cache-Control: private, no-store`.

/// Calls the method of the same name on the backend of the context, with
/// the request, and gives HTTP errors their status.
#[cfg(feature = "ssr")]
macro_rules! forward {
    (private $method:ident($($arg:expr),*)) => {{
        $crate::backend::no_store();
        forward!($method($($arg),*))
    }};
    ($method:ident($($arg:expr),*)) => {{
        let (backend, who) = $crate::backend::backend()?;
        $crate::backend::respond(backend.$method(&who $(, $arg)*).await)
    }};
}

mod account;
mod catalog;
mod characters;
mod outfits;
mod social;
#[cfg(test)]
mod tests;

pub use account::*;
pub use catalog::*;
pub use characters::*;
pub use outfits::*;
pub use social::*;
