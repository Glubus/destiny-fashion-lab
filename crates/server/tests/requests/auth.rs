//! What protects the sessions: tokens sealed at rest, cookies only this host
//! can set, a same-origin rule for requests that change data, and a server
//! that does not start without its key.

#![expect(clippy::result_large_err, reason = "loco's Result is large by design")]
use std::net::SocketAddr;

use accounts::ModelExt as _;
use accounts::sessions::{self, ModelExt as _};
use axum::http::{HeaderName, HeaderValue};
use axum_test::TestServer;
use bungie::{Client, Credentials, Memberships, Tokens};
use chrono::{Duration, Utc};
use loco_rs::{
    app::{AppContext, Hooks},
    boot::StartMode,
    environment::Environment,
    testing::prelude::*,
};
use sea_orm::{ActiveModelTrait, ActiveValue, EntityTrait};
use serde_json::json;
use serial_test::serial;
use server::{app::App, settings::Settings};

/// `public_url` of `config/test.yaml`.
const SITE: &str = "https://dfl.test";

fn tokens() -> Tokens {
    Tokens {
        access_token: "access-plain".to_owned(),
        expires_in: 3600,
        refresh_token: "refresh-plain".to_owned(),
        refresh_expires_in: 7_776_000,
        membership_id: "4611686018".to_owned(),
    }
}

/// A new session: its row and the cookie token.
async fn open_session(ctx: &AppContext) -> (sessions::Model, String) {
    let memberships = Memberships {
        destiny: None,
        display_name: "Osef#1234".to_owned(),
    };
    let account = accounts::Model::sign_in(&ctx.db, "4611686018", &memberships)
        .await
        .expect("account");
    sessions::Model::open(&ctx.db, account.id, &tokens())
        .await
        .expect("session")
}

/// A Bungie client that is never reached: no test here lets a token expire
/// into a refresh that could succeed.
fn client(ctx: &AppContext) -> Client {
    let mut settings: Settings = ctx.config.settings().expect("settings");
    settings.bungie.credentials = Credentials {
        api_key: "key".to_owned(),
        client_id: "client".to_owned(),
        client_secret: "secret".to_owned(),
    };
    Client::new(&settings.bungie).expect("configured client")
}

async fn rows(ctx: &AppContext) -> Vec<sessions::Model> {
    sessions::Entity::find().all(&ctx.db).await.expect("rows")
}

fn flip_last_char(sealed: &str) -> String {
    let mut sealed = sealed.to_owned();
    let last = sealed.pop().expect("a value");
    sealed.push(if last == 'A' { 'B' } else { 'A' });
    sealed
}

#[tokio::test]
#[serial]
async fn tokens_are_sealed_at_rest_and_come_back() {
    request::<App, _, _>(|_, ctx| async move {
        let (session, token) = open_session(&ctx).await;
        let stored = &rows(&ctx).await[0];
        for (value, plain) in [
            (&stored.access_token, "access-plain"),
            (&stored.refresh_token, "refresh-plain"),
        ] {
            assert!(value.starts_with("v1."), "{value}");
            assert!(!value.contains(plain));
        }
        assert_ne!(stored.access_token, stored.refresh_token);
        assert_eq!(session.access_token().as_deref(), Some("access-plain"));
        assert_eq!(session.refresh_token().as_deref(), Some("refresh-plain"));

        let signed = sessions::Model::authenticate(&ctx.db, &client(&ctx), &token)
            .await
            .expect("authenticate")
            .expect("signed in");
        assert_eq!(signed.access_token, "access-plain");
        let debug = format!("{signed:?}");
        assert!(
            !debug.contains("access-plain") && debug.contains("redacted"),
            "{debug}"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_token_that_does_not_decrypt_ends_the_session() {
    request::<App, _, _>(|_, ctx| async move {
        let client = client(&ctx);
        let tamper = |column: &str, value: String| {
            let column = column.to_owned();
            let db = ctx.db.clone();
            async move {
                let row = rows_of(&db).await.remove(0);
                let mut active: sessions::ActiveModel = row.into();
                match column.as_str() {
                    "access" => active.access_token = ActiveValue::Set(value),
                    "refresh" => {
                        active.refresh_token = ActiveValue::Set(value);
                        // Only a renewal reads the refresh token.
                        active.access_expires_at =
                            ActiveValue::Set((Utc::now() - Duration::minutes(1)).into());
                    }
                    _ => unreachable!(),
                }
                active.update(&db).await.expect("update");
            }
        };
        async fn rows_of(db: &sea_orm::DatabaseConnection) -> Vec<sessions::Model> {
            sessions::Entity::find().all(db).await.expect("rows")
        }

        // A modified value, then a column holding plaintext (what the
        // sessions of before the encryption look like).
        for (column, damage) in [
            ("access", flip_last_char as fn(&str) -> String),
            ("access", |_| "access-plain".to_owned()),
            ("refresh", flip_last_char),
            ("refresh", |_| "refresh-plain".to_owned()),
        ] {
            let (_, token) = open_session(&ctx).await;
            let row = rows(&ctx).await.remove(0);
            let sealed = if column == "access" {
                &row.access_token
            } else {
                &row.refresh_token
            };
            tamper(column, damage(sealed)).await;

            let outcome = sessions::Model::authenticate(&ctx.db, &client, &token)
                .await
                .expect("a bad value is no session, not an error");
            assert!(outcome.is_none(), "{column}");
            assert!(
                rows(&ctx).await.is_empty(),
                "{column}: the session is deleted"
            );
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_value_moved_to_another_session_does_not_open() {
    request::<App, _, _>(|_, ctx| async move {
        let (first, _) = open_session(&ctx).await;
        let (second, token) = open_session(&ctx).await;
        let mut moved: sessions::ActiveModel = second.into();
        moved.access_token = ActiveValue::Set(first.access_token.clone());
        moved.update(&ctx.db).await.expect("update");
        let outcome = sessions::Model::authenticate(&ctx.db, &client(&ctx), &token)
            .await
            .expect("authenticate");
        assert!(outcome.is_none());
    })
    .await;
}

fn cookie() -> HeaderName {
    HeaderName::from_static("cookie")
}

fn header(name: &'static str, value: &str) -> (HeaderName, HeaderValue) {
    (
        HeaderName::from_static(name),
        HeaderValue::from_str(value).expect("header"),
    )
}

/// The app booted with `settings` changed by `edit`, as a server.
async fn boot_with(
    edit: impl FnOnce(&mut serde_json::Value),
) -> loco_rs::Result<(TestServer, AppContext)> {
    let mut config = App::load_config(&Environment::Test)
        .await
        .expect("test config");
    edit(config.settings.as_mut().expect("settings block"));
    let boot = App::boot(StartMode::ServerOnly, &Environment::Test, config).await?;
    let router = boot.router.expect("router");
    let server = TestServer::new(router.into_make_service_with_connect_info::<SocketAddr>())
        .expect("test server");
    Ok((server, boot.app_context))
}

#[tokio::test]
#[serial]
async fn secure_cookies_are_host_bound_and_only_those_are_read() {
    let (server, ctx) = boot_with(|settings| {
        settings["secure_cookies"] = json!(true);
        settings["bungie"] = json!({ "api_key": "k", "client_id": "c", "client_secret": "s" });
    })
    .await
    .expect("boots");

    let login = server.get("/auth/bungie").await;
    assert_eq!(login.status_code(), 302);
    let set_cookie = login.header("set-cookie");
    let set_cookie = set_cookie.to_str().expect("ascii");
    assert!(
        set_cookie.starts_with("__Host-dfl_oauth_state="),
        "{set_cookie}"
    );
    assert!(
        set_cookie.contains("Secure") && set_cookie.contains("Path=/;"),
        "{set_cookie}"
    );
    assert!(
        set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Lax"),
        "{set_cookie}"
    );
    assert!(!set_cookie.contains("Domain"), "{set_cookie}");

    let (_, token) = open_session(&ctx).await;
    let saved = |name: &str| {
        server.get("/api/me/saved-codes").add_header(
            cookie(),
            HeaderValue::from_str(&format!("{name}={token}")).expect("cookie"),
        )
    };
    assert_eq!(saved("__Host-dfl_session").await.status_code(), 200);
    // What a sibling subdomain could plant is not a session.
    assert_eq!(saved("dfl_session").await.status_code(), 401);

    let logout = server
        .post("/auth/logout")
        .add_header(
            cookie(),
            HeaderValue::from_str(&format!("__Host-dfl_session={token}")).expect("cookie"),
        )
        .await;
    assert_eq!(logout.status_code(), 204);
    assert!(
        logout
            .header("set-cookie")
            .to_str()
            .expect("ascii")
            .starts_with("__Host-dfl_session=;")
    );
    assert!(rows(&ctx).await.is_empty(), "logout ended the session");
}

#[tokio::test]
#[serial]
async fn plain_cookies_are_read_when_cookies_are_not_secure() {
    request::<App, _, _>(|request, ctx| async move {
        let (_, token) = open_session(&ctx).await;
        let saved = |name: &str| {
            request.get("/api/me/saved-codes").add_header(
                cookie(),
                HeaderValue::from_str(&format!("{name}={token}")).expect("cookie"),
            )
        };
        assert_eq!(saved("dfl_session").await.status_code(), 200);
        assert_eq!(saved("__Host-dfl_session").await.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_request_that_changes_data_must_be_same_origin() {
    request::<App, _, _>(|request, ctx| async move {
        let (_, token) = open_session(&ctx).await;
        let session = HeaderValue::from_str(&format!("dfl_session={token}")).expect("cookie");
        // An unknown outfit: the handler answers 404 when the request gets there.
        let put = |extra: Option<(HeaderName, HeaderValue)>| {
            let mut put = request
                .put("/api/me/saved/AAAAAAAA")
                .add_header(cookie(), session.clone());
            if let Some((name, value)) = extra {
                put = put.add_header(name, value);
            }
            async move { put.await.status_code().as_u16() }
        };

        // Another site, a sibling subdomain, a sandboxed page.
        for origin in [
            "https://evil.test",
            "https://sub.dfl.test",
            "http://dfl.test",
            "null",
        ] {
            assert_eq!(put(Some(header("origin", origin))).await, 403, "{origin}");
        }
        // Without `Origin`, the browser's own word.
        for site in ["cross-site", "same-site"] {
            assert_eq!(
                put(Some(header("sec-fetch-site", site))).await,
                403,
                "{site}"
            );
        }
        // `Origin` wins over `Sec-Fetch-Site`.
        let both = request
            .put("/api/me/saved/AAAAAAAA")
            .add_header(cookie(), session.clone())
            .add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_static("https://evil.test"),
            )
            .add_header(
                HeaderName::from_static("sec-fetch-site"),
                HeaderValue::from_static("same-origin"),
            )
            .await;
        assert_eq!(both.status_code(), 403);

        // The site itself, and callers that are no browser.
        assert_eq!(put(Some(header("origin", SITE))).await, 404);
        assert_eq!(put(Some(header("origin", "HTTPS://DFL.TEST"))).await, 404);
        assert_eq!(
            put(Some(header("sec-fetch-site", "same-origin"))).await,
            404
        );
        assert_eq!(put(Some(header("sec-fetch-site", "none"))).await, 404);
        assert_eq!(put(None).await, 404);

        // Reads are not the concern, whoever asks.
        let read = request
            .get("/api/me/saved-codes")
            .add_header(cookie(), session.clone())
            .add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_static("https://evil.test"),
            )
            .await;
        assert_eq!(read.status_code(), 200);

        let refused = request
            .post("/api/outfits")
            .add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_static("https://evil.test"),
            )
            .json(&json!({}))
            .await;
        assert_eq!(refused.status_code(), 403);
        assert_eq!(
            refused.json::<serde_json::Value>()["error"],
            "cross_origin_request"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_server_does_not_start_without_a_valid_token_key() {
    for key in [
        json!(""),
        json!("c2hvcnQ="),
        json!("not base64!"),
        json!(null),
    ] {
        let outcome = boot_with(|settings| settings["token_key"] = key.clone()).await;
        assert!(outcome.is_err(), "booted with {key}");
    }
    boot_with(|_| {}).await.expect("the test key boots");
}
