//! The application's credentials, the connection pool and the envelope every
//! platform call comes wrapped in.

use std::{sync::LazyLock, time::Duration};

use crate::prelude::*;

/// `ErrorCode` of a successful answer.
const SUCCESS: i32 = 1;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The one connection pool of all calls.
pub(crate) static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .unwrap_or_default()
});

/// Credentials of the application registered at bungie.net/en/Application
/// (confidential OAuth client).
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Credentials {
    pub api_key: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Credentials {
    /// Whether every credential is set.
    #[must_use]
    pub fn configured(&self) -> bool {
        [&self.api_key, &self.client_id, &self.client_secret]
            .iter()
            .all(|value| !value.trim().is_empty())
    }
}

/// Keeps the secrets out of logs.
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("client_id", &self.client_id)
            .field("configured", &self.configured())
            .finish_non_exhaustive()
    }
}

/// What the client needs from the app's `settings:` block. It reads two of
/// the block's keys, so the app's settings flatten it into themselves.
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Origin of the Bungie API and CDN, without a trailing slash.
    #[serde(rename = "bungie_base_url")]
    pub base_url: String,
    /// Bungie.net OAuth application; sign-in is off while it is empty.
    #[serde(default, rename = "bungie")]
    pub credentials: Credentials,
}

/// The application's credentials plus the origin to talk to.
#[derive(Clone)]
pub struct Client {
    pub(crate) base_url: String,
    pub(crate) api_key: String,
    pub(crate) client_id: String,
    pub(crate) client_secret: String,
}

/// Keeps the API key and the client secret out of logs.
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.base_url)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// `None` while the Bungie credentials are not all set.
    #[must_use]
    pub fn new(config: &Config) -> Option<Self> {
        let credentials = &config.credentials;
        credentials.configured().then(|| Self {
            base_url: config.base_url.trim_end_matches('/').to_owned(),
            api_key: credentials.api_key.clone(),
            client_id: credentials.client_id.clone(),
            client_secret: credentials.client_secret.clone(),
        })
    }

    pub(crate) async fn api<T: DeserializeOwned>(
        &self,
        path: String,
        access_token: &str,
    ) -> Result<T, Error> {
        let request = HTTP.get(format!("{}{path}", self.base_url));
        self.send(request, access_token).await
    }

    /// Sends a platform call and unwraps its envelope. A token is sent
    /// when `access_token` is not empty.
    pub(crate) async fn send<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        access_token: &str,
    ) -> Result<T, Error> {
        let request = request.header("X-API-Key", &self.api_key);
        let request = if access_token.is_empty() {
            request
        } else {
            request.bearer_auth(access_token)
        };
        let response = request.send().await.map_err(Error::Unreachable)?;
        let envelope: Envelope<T> = read_envelope(response).await?;
        if envelope.error_code != SUCCESS {
            return Err(envelope.into_error());
        }
        envelope
            .response
            .ok_or_else(|| Error::Malformed("no Response".to_owned()))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Envelope<T> {
    #[serde(default)]
    error_code: i32,
    #[serde(default)]
    error_status: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    throttle_seconds: u32,
    response: Option<T>,
}

impl<T> Envelope<T> {
    fn into_error(self) -> Error {
        Error::Api {
            code: self.error_code,
            status: self.error_status,
            message: self.message,
            throttle_seconds: self.throttle_seconds,
        }
    }
}

/// [`read`] for a platform call: an HTTP error status whose body is still
/// an envelope with an error code (Bungie answers some refusals, like a
/// token its scopes do not cover, that way) is that error, not a bare
/// status.
async fn read_envelope<T: DeserializeOwned>(
    response: reqwest::Response,
) -> Result<Envelope<T>, Error> {
    let status = response.status();
    if status.is_success() {
        return read(response).await;
    }
    let body = response.text().await.unwrap_or_default();
    match serde_json::from_str::<Envelope<serde::de::IgnoredAny>>(&body) {
        Ok(envelope) if envelope.error_code != 0 && envelope.error_code != SUCCESS => {
            Err(envelope.into_error())
        }
        _ => Err(Error::Status {
            status: status.as_u16(),
            body: body.chars().take(300).collect(),
        }),
    }
}

pub(crate) async fn read<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, Error> {
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(Error::Status {
            status: status.as_u16(),
            body: body.chars().take(300).collect(),
        });
    }
    let body = response.bytes().await.map_err(Error::Unreachable)?;
    serde_json::from_slice(&body).map_err(Error::Decode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_debug_keeps_the_secrets_out() {
        let client = Client {
            base_url: "https://bungie.test".to_owned(),
            api_key: "the-api-key".to_owned(),
            client_id: "the-client-id".to_owned(),
            client_secret: "the-client-secret".to_owned(),
        };
        let shown = format!("{client:?}");
        assert!(shown.contains("the-client-id"));
        assert!(!shown.contains("the-api-key"));
        assert!(!shown.contains("the-client-secret"));
    }
}
