/// Why an account or a session could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// There is no such account.
    #[error("no such account")]
    NotFound,
    /// The key the session tokens are sealed with was never installed.
    #[error("the session token key is not installed")]
    NoKey,
    /// A session token could not be sealed (the value is too large for the
    /// cipher).
    #[error("sealing a session token failed")]
    Seal(#[source] chacha20poly1305::Error),
    /// Bungie failed to renew the access token.
    #[error("Bungie did not renew the access token")]
    Bungie(#[from] bungie::Error),
    #[error("the database failed")]
    Db(#[from] sea_orm::DbErr),
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn a_sealing_failure_keeps_the_cipher_error_as_its_source() {
        let err = Error::Seal(chacha20poly1305::Error);
        assert_eq!(err.to_string(), "sealing a session token failed");
        assert!(err.source().is_some());
    }

    #[test]
    fn a_failed_renewal_keeps_what_bungie_said() {
        let err = Error::from(bungie::Error::Status {
            status: 400,
            body: "invalid_grant".to_owned(),
        });
        assert_eq!(
            err.source().map(ToString::to_string).as_deref(),
            Some("Bungie answered 400: invalid_grant")
        );
    }
}
