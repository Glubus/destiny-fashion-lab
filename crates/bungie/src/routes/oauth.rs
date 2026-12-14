//! The OAuth endpoints: the authorize page and `/Platform/App/OAuth/Token/`.

use crate::prelude::*;

/// What the token endpoint hands out.
#[derive(Clone, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    /// Seconds.
    pub expires_in: i64,
    pub refresh_token: String,
    /// Seconds.
    pub refresh_expires_in: i64,
    /// The Bungie.net membership id of the user. Never empty: the token
    /// endpoint's answer without one is refused.
    #[serde(default)]
    pub membership_id: String,
}

/// Keeps the tokens out of logs.
impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("membership_id", &self.membership_id)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// Where to send the user's browser to approve the application.
    ///
    /// # Errors
    /// When `bungie_base_url` is not a URL.
    pub fn authorize_url(&self, state: &str) -> Result<String, Error> {
        let base = format!("{}/en/OAuth/Authorize", self.base_url);
        reqwest::Url::parse_with_params(
            &base,
            [
                ("client_id", self.client_id.as_str()),
                ("response_type", "code"),
                ("state", state),
            ],
        )
        .map(String::from)
        .map_err(|source| Error::BadUrl { url: base, source })
    }

    /// Trades the code Bungie sent to the callback for tokens.
    ///
    /// # Errors
    /// [`Error`]; a rejection when the code is wrong, used or expired.
    pub async fn exchange_code(&self, code: &str) -> Result<Tokens, Error> {
        self.token(&[("grant_type", "authorization_code"), ("code", code)])
            .await
    }

    /// New tokens for a refresh token.
    ///
    /// # Errors
    /// [`Error`]; a rejection when the refresh token is revoked or expired.
    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, Error> {
        self.token(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .await
    }

    async fn token(&self, form: &[(&str, &str)]) -> Result<Tokens, Error> {
        let response = HTTP
            .post(format!("{}/Platform/App/OAuth/Token/", self.base_url))
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(form)
            .send()
            .await
            .map_err(Error::Unreachable)?;
        let tokens: Tokens = read(response).await?;
        if tokens.membership_id.trim().is_empty() {
            return Err(Error::Malformed(
                "the token answer has no membership_id".to_owned(),
            ));
        }
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_url_that_is_no_url_keeps_its_parse_error() {
        use std::error::Error as _;

        let client = Client {
            base_url: "not a url".to_owned(),
            api_key: String::new(),
            client_id: "id".to_owned(),
            client_secret: String::new(),
        };
        let err = client.authorize_url("state").expect_err("not a URL");
        assert!(matches!(&err, Error::BadUrl { url, .. } if url == "not a url/en/OAuth/Authorize"));
        assert_eq!(
            err.to_string(),
            "`not a url/en/OAuth/Authorize` is not a URL"
        );
        assert!(err.source().is_some());
    }
}
