use std::time::Duration;

/// Why a call to Bungie failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No answer: network failure or timeout.
    #[error("Bungie is unreachable")]
    Unreachable(#[source] reqwest::Error),
    /// An HTTP error status. A 4xx from the token endpoint means Bungie
    /// refuses the code or refresh token.
    #[error("Bungie answered {status}: {body}")]
    Status { status: u16, body: String },
    /// An answer whose envelope reports an error.
    #[error("Bungie error {code} {status}: {message}")]
    Api {
        code: i32,
        status: String,
        message: String,
        /// Seconds Bungie asks to wait before calling again; 0 when it does
        /// not say.
        throttle_seconds: u32,
    },
    /// `base_url` does not make a URL.
    #[error("`{url}` is not a URL")]
    BadUrl {
        url: String,
        #[source]
        source: url::ParseError,
    },
    /// An answer that is not the JSON documented.
    #[error("unexpected answer from Bungie")]
    Decode(#[source] serde_json::Error),
    /// An answer of the documented JSON with a part missing.
    #[error("unexpected answer from Bungie: {0}")]
    Malformed(String),
}

impl Error {
    /// Bungie understood the request and refused it, as opposed to being
    /// unreachable or failing. A 408 (timeout) or 429 (throttle) is Bungie
    /// asking to try again, not a refusal of the credentials: like a 5xx, it
    /// fails this request and nothing more.
    #[must_use]
    pub fn is_rejection(&self) -> bool {
        matches!(
            self,
            Self::Status { status, .. } if (400..500).contains(status) && !matches!(status, 408 | 429)
        )
    }

    /// The `ErrorCode` of the envelope, when Bungie sent one.
    #[must_use]
    pub const fn code(&self) -> Option<i32> {
        match self {
            Self::Api { code, .. } => Some(*code),
            _ => None,
        }
    }

    /// Bungie refuses an action because the application's OAuth scopes do
    /// not cover it ("Move or equip Destiny items"): `ApplicationDisallowedByScope`
    /// and `AccessNotPermittedByApplicationScope`, or the HTTP 401/403 that
    /// can carry them.
    #[must_use]
    pub fn is_missing_scope(&self) -> bool {
        match self {
            Self::Api { code, .. } => matches!(code, 2105 | 2108),
            Self::Status { status, .. } => matches!(status, 401 | 403),
            _ => false,
        }
    }

    /// How long Bungie wants us to wait when it throttles a call, `None`
    /// for any other failure: the `ThrottleLimitExceeded*` and
    /// `PerUser`/`PerApplication`/`PerEndpoint` throttle codes, the game
    /// server's own throttle, and HTTP 429.
    #[must_use]
    pub fn throttled(&self) -> Option<Duration> {
        match self {
            Self::Api {
                code: 31 | 35 | 36 | 37 | 51 | 54 | 55 | 56 | 57 | 1672,
                throttle_seconds,
                ..
            } => Some(Duration::from_secs(u64::from(*throttle_seconds))),
            Self::Status { status: 429, .. } => Some(Duration::ZERO),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_refusal_is_a_rejection() {
        let status = |status| Error::Status {
            status,
            body: String::new(),
        };
        for refused in [400, 401, 403] {
            assert!(status(refused).is_rejection(), "{refused}");
        }
        for transient in [408, 429, 500, 502, 503] {
            assert!(!status(transient).is_rejection(), "{transient}");
        }
    }

    #[test]
    fn an_undecodable_answer_keeps_the_json_error_as_its_source() {
        use std::error::Error as _;

        let cause = serde_json::from_str::<crate::Tokens>("{").expect_err("not JSON");
        let err = Error::Decode(cause);
        assert_eq!(err.to_string(), "unexpected answer from Bungie");
        assert!(err.source().is_some());
        assert!(!err.is_rejection());
    }
}
