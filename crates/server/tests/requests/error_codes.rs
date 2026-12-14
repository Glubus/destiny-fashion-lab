//! Every error code the server sends, with the request that makes it send
//! it: the status, the `error` code and, where the body has one, a
//! description. `conflict` has no request (a share code that cannot be drawn
//! is chance); its body is pinned by a unit test of `ApiError`.

use axum_test::TestResponse;
use dfl_types::error::{ErrorBody, ErrorCode};
use sea_orm::ConnectionTrait as _;
use serde_json::json;
use serial_test::serial;

use super::{
    bungie::{sign_in, site},
    cdn,
    rpc::{nameless_body, outfit_body},
    saved::{create_as, sign_in as account},
};
use std::sync::atomic::Ordering;

/// What a request must answer: status, code, and whether a description comes
/// with it (a refused JSON body has none: the rejection says it all).
struct Refusal {
    label: &'static str,
    status: u16,
    code: ErrorCode,
    described: bool,
}

impl Refusal {
    const fn new(label: &'static str, status: u16, code: ErrorCode) -> Self {
        Self {
            label,
            status,
            code,
            described: true,
        }
    }

    const fn bare(self) -> Self {
        Self {
            described: false,
            ..self
        }
    }

    fn check(&self, response: &TestResponse) {
        let Self {
            label,
            status,
            code,
            described,
        } = self;
        assert_eq!(
            response.status_code().as_u16(),
            *status,
            "{label}: {}",
            response.text()
        );
        let body: ErrorBody = response.json();
        assert_eq!(body.error, *code, "{label}: {}", response.text());
        // A refused JSON body may carry another 4xx with `Bad Request`.
        if *code != ErrorCode::BadRequest {
            assert_eq!(code.status(), *status, "{label}: the status of the code");
        }
        if *described {
            assert!(
                body.description.is_some_and(|text| !text.is_empty()),
                "{label}: {}",
                response.text()
            );
        }
    }
}

#[tokio::test]
#[serial]
async fn the_codes_of_the_api() {
    let site = site(true).await;
    crate::fixtures::seed_catalog(&site.ctx.db).await;
    let server = &site.server;
    let outfit = outfit_body("Frost");

    // Signed out.
    Refusal::new("saved, signed out", 401, ErrorCode::Unauthorized)
        .check(&server.get("/api/me/saved").await);
    Refusal::new("save, signed out", 401, ErrorCode::Unauthorized)
        .check(&server.post("/api/outfits").json(&outfit).await);

    // What the body of a request may be.
    let other = account(&site.ctx, "4611686019", "Other#2").await;
    let theirs = create_as(server, &other, &outfit).await;
    sign_in(&site).await;
    Refusal::new("delete, not the author", 403, ErrorCode::Forbidden)
        .check(&server.delete(&format!("/api/outfits/{theirs}")).await);
    Refusal::new("outfit, unknown", 404, ErrorCode::NotFound)
        .check(&server.get("/api/outfits/nothere1").await);
    Refusal::new("save, no name", 422, ErrorCode::InvalidOutfit)
        .check(&server.post("/api/outfits").json(&nameless_body()).await);
    // A body that is JSON of another shape: serde says so.
    Refusal::new("save, wrong shape", 400, ErrorCode::BadRequest).check(
        &server
            .post("/api/outfits")
            .json(&json!({ "name": 5, "payload": [] }))
            .await,
    );
    // Not JSON at all, and JSON sent as something else.
    Refusal::new("save, not JSON", 400, ErrorCode::BadRequest)
        .bare()
        .check(
            &server
                .post("/api/outfits")
                .content_type("application/json")
                .bytes("{not json".into())
                .await,
        );
    Refusal::new("save, not sent as JSON", 415, ErrorCode::BadRequest)
        .bare()
        .check(
            &server
                .post("/api/outfits")
                .content_type("text/plain")
                .bytes("{}".into())
                .await,
        );

    // Bungie withholds the inventory: the owned filter cannot answer.
    site.fake.inventory_scope.store(false, Ordering::SeqCst);
    server.get("/api/me/owned?refresh=1").await;
    Refusal::new("owned, no scope", 409, ErrorCode::OwnedUnavailable)
        .check(&server.get("/api/catalog?kind=armor&owned=true").await);

    // Bungie fails while the session is renewed.
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    sign_in(&site).await;
    site.fake.refresh_status.store(500, Ordering::SeqCst);
    Refusal::new("me, Bungie down", 502, ErrorCode::BungieUnavailable)
        .check(&server.get("/api/me").await);
    site.fake.refresh_status.store(0, Ordering::SeqCst);

    // A fault of ours: the table is gone.
    site.ctx
        .db
        .execute_unprepared("DROP TABLE outfits")
        .await
        .expect("drop");
    let broken = server.get("/api/outfits").await;
    Refusal::new("gallery, no table", 500, ErrorCode::InternalServerError).check(&broken);
    // What went wrong stays in the logs.
    assert!(
        !broken.text().contains("outfits"),
        "the body names the table: {}",
        broken.text()
    );
}

#[tokio::test]
#[serial]
async fn a_server_without_bungie_credentials() {
    let site = site(false).await;
    Refusal::new("loadouts", 503, ErrorCode::SignInUnavailable)
        .check(&site.server.get("/api/me/loadouts").await);
}

#[tokio::test]
#[serial]
async fn the_codes_of_the_cdn() {
    let gear = cdn::gear;
    let small = gear("size5a.js");
    let big = gear("size100000a.js");
    let bundle = |files: &[&String]| {
        let files: Vec<&str> = files.iter().map(|file| file.as_str()).collect();
        format!("/cdn/bundle?files={}", files.join(","))
    };

    // The test config allows 6 files and 262 144 bytes in a bundle.
    let site = cdn::site(cdn::cache_dir(), json!({})).await;
    Refusal::new("bundle, too many files", 400, ErrorCode::BadRequest)
        .check(&site.server.get(&bundle(&[&small; 7])).await);
    Refusal::new("bundle, too many bytes", 413, ErrorCode::BundleTooLarge)
        .check(&site.server.get(&bundle(&[&big, &big, &big])).await);

    // A download past the size cap; one that does not finish.
    let site = cdn::site(
        cdn::cache_dir(),
        json!({ "max_file_bytes": 1000, "request_timeout_seconds": 1 }),
    )
    .await;
    Refusal::new("file, past the size cap", 502, ErrorCode::CdnUnavailable)
        .check(&site.server.get(&format!("/cdn/{big}")).await);
    Refusal::new("file, Bungie hangs", 502, ErrorCode::CdnUnavailable)
        .check(&site.server.get(&format!("/cdn/{}", gear("hang1.js"))).await);

    // A cache with no room left.
    let site = cdn::site(cdn::cache_dir(), json!({ "max_total_bytes": 10 })).await;
    site.server
        .get(&format!("/cdn/{}", gear("size10a.js")))
        .await
        .assert_status_ok();
    Refusal::new("file, cache full", 503, ErrorCode::CdnCacheFull).check(
        &site
            .server
            .get(&format!("/cdn/{}", gear("size5b.js")))
            .await,
    );
}

/// What the app logged: level and message of each event.
#[derive(Clone, Default)]
struct Logged(std::sync::Arc<std::sync::Mutex<Vec<(tracing::Level, String)>>>);

impl Logged {
    fn lines(&self) -> Vec<(tracing::Level, String)> {
        self.0.lock().expect("log").clone()
    }

    fn at(&self, level: tracing::Level) -> Vec<String> {
        let lines = self.lines();
        lines
            .into_iter()
            .filter(|(seen, _)| *seen == level)
            .map(|(_, message)| message)
            .collect()
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Logged {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        // Ours only: hyper and sea-orm write their own.
        if event.metadata().target().starts_with("server") {
            self.0
                .lock()
                .expect("log")
                .push((*event.metadata().level(), message.0));
        }
    }
}

/// A refusal is a debug line and nothing at `error`; a fault of ours is one
/// error line; the access log says `info` for both.
#[tokio::test]
#[serial]
async fn a_refusal_logs_below_error_and_a_fault_logs_once() {
    use tracing::Level;
    use tracing_subscriber::layer::SubscriberExt as _;

    let site = site(true).await;
    let logged = Logged::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(logged.clone()));

    let missing = site.server.get("/api/outfits/nothere1").await;
    assert_eq!(missing.status_code(), 404);
    assert!(logged.at(Level::ERROR).is_empty(), "{:?}", logged.lines());
    assert!(logged.at(Level::WARN).is_empty(), "{:?}", logged.lines());
    assert_eq!(logged.at(Level::DEBUG), ["request refused"]);
    assert_eq!(logged.at(Level::INFO), ["request"]);

    let before = logged.lines().len();
    site.ctx
        .db
        .execute_unprepared("DROP TABLE outfits")
        .await
        .expect("drop");
    let broken = site.server.get("/api/outfits").await;
    assert_eq!(broken.status_code(), 500);
    let lines = logged.lines().split_off(before);
    let errors: Vec<_> = lines
        .iter()
        .filter(|(level, _)| *level == Level::ERROR)
        .collect();
    assert_eq!(errors.len(), 1, "{lines:?}");
    assert_eq!(errors[0].1, "request failed");
    assert!(
        lines
            .iter()
            .any(|(level, message)| *level == Level::INFO && message == "request"),
        "{lines:?}"
    );
}
